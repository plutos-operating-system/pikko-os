//! What closing the lid does, and Battery saver (Settings, Power & battery).
//!
//! **Lid.** logind puts the computer to sleep when the lid closes. Pikko
//! holds logind's `handle-lid-switch` inhibitor (`Inhibit(...,"block")`, an
//! fd kept open) exactly while [`Policy::inhibit`] says so: the setting
//! `org.pikkoos.power lid-close-action` is `nothing`, or it is `sleep` but the
//! laptop is on power with another screen connected (design 9.2.12: closing
//! the lid with a monitor and power keeps working). The fd is dropped, and so
//! the inhibitor released, the moment that stops being true or the shell ends.
//!
//! **Battery saver.** With `battery-saver-auto` on, power-profiles-daemon is
//! switched to `power-saver` when the battery is at 20% or less and the
//! laptop is on battery, and put back to what it was once the laptop is
//! plugged in (or the setting is turned off). A profile the person chose
//! themselves meanwhile is left alone.
//!
//! **Asleep when an alarm is due?** [`Lid::lid_sleeps`] and
//! [`Lid::battery_sleeps`] say what would put this computer to sleep as
//! things are now, for the Clock app's sentences (told by `host::ring`).
//!
//! Nothing here reads outside text: every value is a boolean, a number or one
//! of a closed list, and every D-Bus call has fixed arguments.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures_util::StreamExt;
use gtk4::gio::{self, prelude::*};
use gtk4::glib;
use zbus::OwnedFd;
use zbus::proxy::CacheProperties;
use zbus::{Connection, Proxy};

use super::status::{self, Follow, changes, system_bus_loop};

pub const SCHEMA: &str = "org.pikkoos.power";
const LID_KEY: &str = "lid-close-action";
const SAVER_KEY: &str = "battery-saver-auto";
/// "Sleep after" on battery (`services::sleep_timer` does it); 0 is never.
const SLEEP_KEY: &str = "sleep-battery-minutes";

/// The inhibitor logind is given (what, who, why, mode).
pub const INHIBIT: (&str, &str, &str, &str) = (
    "handle-lid-switch",
    "Pikko",
    "Lid action is set to do nothing",
    "block",
);

/// Battery saver comes on at this percent or less.
pub const SAVER_AT_PERCENT: u8 = 20;
const POWER_SAVER: &str = "power-saver";

const UPOWER: &str = "org.freedesktop.UPower";
const LOGIND: &str = "org.freedesktop.login1";
const PPD: &str = "org.freedesktop.UPower.PowerProfiles";
const PPD_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

/// What closing the lid does, by the setting (`lid-close-action`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidAction {
    Sleep,
    Nothing,
}

impl LidAction {
    /// Anything but `nothing` is the safe default, sleep.
    pub fn from_setting(s: &str) -> LidAction {
        if s == "nothing" {
            LidAction::Nothing
        } else {
            LidAction::Sleep
        }
    }
}

pub struct Policy;

impl Policy {
    /// Whether Pikko holds the lid inhibitor now: the action is to do
    /// nothing, or it is sleep but the laptop is on power with an external
    /// screen connected.
    pub fn inhibit(lid_action: LidAction, on_ac: bool, external_head: bool) -> bool {
        lid_action == LidAction::Nothing || (on_ac && external_head)
    }
}

/// Battery saver's decisions, apart from the bus: it remembers the profile
/// it replaced, so it can put it back.
#[derive(Debug, Default)]
pub struct BatterySaver {
    restore: Option<String>,
}

impl BatterySaver {
    /// The profile to switch to now, if any. `percent` is `None` without a
    /// battery; `active` is the profile in use.
    pub fn step(
        &mut self,
        enabled: bool,
        percent: Option<u8>,
        on_battery: bool,
        active: &str,
    ) -> Option<String> {
        if let Some(previous) = self.restore.clone() {
            if active != POWER_SAVER {
                // The person (or another program) changed it: not ours any more.
                self.restore = None;
                return None;
            }
            if !on_battery || !enabled || percent.is_none() {
                self.restore = None;
                return Some(previous);
            }
            return None;
        }
        let low = percent.is_some_and(|p| p <= SAVER_AT_PERCENT);
        if enabled && on_battery && low && active != POWER_SAVER {
            self.restore = Some(active.to_owned());
            return Some(POWER_SAVER.to_owned());
        }
        None
    }

    /// The switch didn't happen: forget it.
    pub fn failed(&mut self) {
        self.restore = None;
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
trait Mains {
    #[zbus(property)]
    fn on_battery(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn lid_is_present(&self) -> zbus::Result<bool>;
}

/// The installed settings, only when the keys exist (an older schema would
/// abort the process on an unknown key).
fn settings() -> Option<gio::Settings> {
    let source = gio::SettingsSchemaSource::default()?;
    let schema = source.lookup(SCHEMA, true)?;
    [LID_KEY, SAVER_KEY, SLEEP_KEY]
        .iter()
        .all(|k| schema.has_key(k))
        .then(|| gio::Settings::new(SCHEMA))
}

pub struct Lid {
    settings: Option<gio::Settings>,
    /// The open inhibitor; closing it releases it.
    fd: RefCell<Option<OwnedFd>>,
    on_ac: Cell<bool>,
    external: Cell<bool>,
    /// The computer has a lid.
    present: Cell<bool>,
    inhibit_working: Cell<bool>,
    inhibit_dirty: Cell<bool>,
    on_battery: Cell<bool>,
    percent: Cell<Option<u8>>,
    saver: RefCell<BatterySaver>,
    saver_working: Cell<bool>,
    saver_dirty: Cell<bool>,
    /// Runs when the answers of `lid_sleeps` and `battery_sleeps` may be
    /// others.
    on_change: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Lid {
    pub fn new() -> Rc<Lid> {
        Rc::new(Lid {
            settings: settings(),
            fd: RefCell::new(None),
            // Not known yet: treated as on battery, where the lid sleeps.
            on_ac: Cell::new(false),
            external: Cell::new(false),
            present: Cell::new(false),
            inhibit_working: Cell::new(false),
            inhibit_dirty: Cell::new(false),
            on_battery: Cell::new(false),
            percent: Cell::new(None),
            saver: RefCell::new(BatterySaver::default()),
            saver_working: Cell::new(false),
            saver_dirty: Cell::new(false),
            on_change: RefCell::new(None),
        })
    }

    /// Runs `f` whenever what puts this computer to sleep may have changed.
    pub fn on_change(&self, f: impl Fn() + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(f));
    }

    fn changed(&self) {
        let f = self.on_change.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// Whether closing the lid puts this computer to sleep now.
    pub fn lid_sleeps(&self) -> bool {
        self.present.get() && !Policy::inhibit(self.action(), self.on_ac.get(), self.external.get())
    }

    /// Whether it runs on its battery and goes to sleep by itself there.
    pub fn battery_sleeps(&self) -> bool {
        self.on_battery.get()
            && self.percent.get().is_some()
            && self.settings.as_ref().is_some_and(|s| s.int(SLEEP_KEY) > 0)
    }

    fn action(&self) -> LidAction {
        self.settings.as_ref().map_or(LidAction::Sleep, |s| {
            LidAction::from_setting(s.string(LID_KEY).as_str())
        })
    }

    fn saver_enabled(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.boolean(SAVER_KEY))
    }

    /// Follows the two settings and UPower. Without the schema nothing is
    /// held and nothing is switched.
    pub fn start(self: &Rc<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        let me = Rc::downgrade(self);
        settings.connect_changed(None, move |_, key| {
            let Some(me) = me.upgrade() else { return };
            match key {
                LID_KEY => me.refresh(),
                SAVER_KEY => me.saver_kick(),
                _ => {}
            }
            me.changed();
        });
        self.refresh();
        let me = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            system_bus_loop("power source", |conn| follow(conn, &me)).await;
        });
    }

    /// Another screen was plugged in or removed.
    pub fn set_external_head(self: &Rc<Self>, external: bool) {
        if self.external.replace(external) != external {
            self.refresh();
            self.changed();
        }
    }

    /// Looks again at whether the inhibitor should be held, one change at a
    /// time (a second ask while one is running is done after it).
    fn refresh(self: &Rc<Self>) {
        self.inhibit_dirty.set(true);
        if self.inhibit_working.replace(true) {
            return;
        }
        let me = self.clone();
        glib::MainContext::default().spawn_local(async move {
            while me.inhibit_dirty.replace(false) {
                let want = Policy::inhibit(me.action(), me.on_ac.get(), me.external.get());
                me.apply(want).await;
            }
            me.inhibit_working.set(false);
        });
    }

    async fn apply(&self, want: bool) {
        if !want {
            // Dropping the fd releases the inhibitor.
            self.fd.borrow_mut().take();
            return;
        }
        if self.fd.borrow().is_some() {
            return;
        }
        match take_inhibitor().await {
            Ok(fd) => *self.fd.borrow_mut() = Some(fd),
            Err(why) => eprintln!("pikko-shell: couldn't hold the lid inhibitor: {why}"),
        }
    }

    fn saver_kick(self: &Rc<Self>) {
        self.saver_dirty.set(true);
        if self.saver_working.replace(true) {
            return;
        }
        let me = self.clone();
        glib::MainContext::default().spawn_local(async move {
            while me.saver_dirty.replace(false) {
                me.run_saver().await;
            }
            me.saver_working.set(false);
        });
    }

    async fn run_saver(&self) {
        let Ok(conn) = Connection::system().await else {
            return;
        };
        let Ok(ppd) = profiles_proxy(&conn).await else {
            return;
        };
        // No daemon: nothing to switch.
        let Ok(active) = ppd.get_property::<String>("ActiveProfile").await else {
            return;
        };
        let next = self.saver.borrow_mut().step(
            self.saver_enabled(),
            self.percent.get(),
            self.on_battery.get(),
            &active,
        );
        let Some(next) = next else { return };
        if let Err(e) = ppd.set_property("ActiveProfile", next).await {
            eprintln!("pikko-shell: couldn't switch the power profile: {e}");
            self.saver.borrow_mut().failed();
        }
    }
}

async fn profiles_proxy(conn: &Connection) -> zbus::Result<Proxy<'static>> {
    zbus::proxy::Builder::new(conn)
        .destination(PPD)
        .path(PPD_PATH)
        .interface(PPD)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

/// logind's `Inhibit` for the lid switch: the fd that holds it.
async fn take_inhibitor() -> Result<OwnedFd, String> {
    let conn = Connection::system().await.map_err(|e| e.to_string())?;
    let (what, who, why, mode) = INHIBIT;
    let reply = conn
        .call_method(
            Some(LOGIND),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &(what, who, why, mode),
        )
        .await
        .map_err(|e| format!("Inhibit: {e}"))?;
    reply
        .body()
        .deserialize::<OwnedFd>()
        .map_err(|e| format!("Inhibit reply: {e}"))
}

/// Reads whether the laptop is on battery and the battery's percent, now and
/// whenever UPower says something changed.
async fn follow(conn: Connection, lid: &std::rc::Weak<Lid>) -> Follow {
    let Ok(mut changed) = changes(&conn, UPOWER).await else {
        return Follow::Ended { started: false };
    };
    let Ok(mains) = MainsProxy::builder(&conn)
        .cache_properties(CacheProperties::No)
        .build()
        .await
    else {
        return Follow::Ended { started: false };
    };
    loop {
        // Without UPower's answer the laptop counts as on battery.
        let on_battery = mains.on_battery().await.unwrap_or(true);
        let percent = status::battery(&conn).await.map(|b| b.percent);
        let present = mains.lid_is_present().await.unwrap_or(false);
        let Some(lid) = lid.upgrade() else {
            return Follow::Stop;
        };
        lid.on_battery.set(on_battery);
        lid.percent.set(percent);
        lid.present.set(present);
        if lid.on_ac.replace(!on_battery) == on_battery {
            lid.refresh();
        }
        lid.saver_kick();
        lid.changed();
        drop(lid);
        if changed.next().await.is_none() {
            return Follow::Ended { started: true };
        }
    }
}
