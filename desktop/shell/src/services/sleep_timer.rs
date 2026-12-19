//! "Sleep after" (Settings, Power & battery): puts the computer to sleep
//! after a stretch without input, by `pikko_syscore::schedule::sleep_after`.
//!
//! One generic idle watch ([`WlCommand::IdleWatch`], id [`WATCH_ID`]) is
//! registered with the compositor for the mains or the battery minutes
//! (GSettings `org.pikkoos.power` `sleep-ac-minutes` / `sleep-battery-minutes`),
//! and registered again when either setting or UPower's `OnBattery` changes.
//! 0 minutes registers nothing. It runs beside the lock and screen-off timer
//! in `services::idle`, which it leaves alone.
//!
//! When the watch fires (`Idled`) and nothing inhibits, logind's
//! `Suspend(true)` is called once; the lock-before-sleep in `lockmgr` locks
//! as for any sleep. What stops it: a Wayland idle inhibitor (the
//! compositor never fires the watch), presenting, an
//! `org.freedesktop.ScreenSaver` cookie and a logind `idle` inhibitor in block
//! mode ([`idle::inhibited`], [`idle::logind_idle_blocked`]), and an alarm or a
//! timer that could not ring from a sleeping computer (`pikko_ringer::client::keep_awake`:
//! plugged in, any that is on; on battery, one within the hour). While one
//! blocks and the user stays idle, it is looked at again every [`RETRY`].
//! No answer about the alarms counts as one that blocks, [`UNANSWERED`] times.
//! Input (`Resumed`) cancels all of it.
//!
//! Test hook: `PIKKO_SLEEP_TEST_S=<seconds>` stands in for the minutes (a
//! setting of 0 still means never).
//!
//! Everything runs on the main loop; no borrow of the state is held over an
//! await.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use pikko_ringer::client;
use pikko_syscore::schedule::sleep_after;

use crate::services::{idle, logind, upower};
use crate::wl::WlCommand;

const SCHEMA: &str = "org.pikkoos.power";
const AC_KEY: &str = "sleep-ac-minutes";
const BATTERY_KEY: &str = "sleep-battery-minutes";
/// This module's idle watch id on the Wayland worker.
pub const WATCH_ID: u32 = 1;
/// How often an inhibitor is looked at again while the user stays idle.
const RETRY: Duration = Duration::from_secs(30);
/// How often in a row the ringer may leave the question about the alarms unanswered before the
/// computer sleeps without it. It may be slow, or on its way back: systemd starts it again within
/// a minute.
const UNANSWERED: u32 = 3;

struct Driver {
    send: Rc<dyn Fn(WlCommand)>,
    on_battery: bool,
    ac_minutes: u32,
    battery_minutes: u32,
    /// The timeout registered now (`None`: nothing registered).
    registered: Option<Option<Duration>>,
    /// The watch fired and input hasn't come back.
    idle: bool,
    /// Suspend was asked for since the watch last fired.
    suspended: bool,
    /// Counts idle spells and registrations; a stale retry stops.
    generation: u64,
}

thread_local! {
    static DRIVER: RefCell<Option<Driver>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Driver) -> R) -> Option<R> {
    DRIVER.with_borrow_mut(|d| d.as_mut().map(f))
}

fn settings() -> Option<gio::Settings> {
    let source = gio::SettingsSchemaSource::default()?;
    let schema = source.lookup(SCHEMA, true)?;
    (schema.has_key(AC_KEY) && schema.has_key(BATTERY_KEY)).then(|| gio::Settings::new(SCHEMA))
}

fn minutes(s: &gio::Settings, key: &str) -> u32 {
    u32::try_from(s.int(key)).unwrap_or(0)
}

/// Starts the sleep timer. `send` hands commands to the Wayland worker.
/// Call once, after the worker is running.
pub fn start(send: impl Fn(WlCommand) + 'static) {
    let s = settings();
    let (ac_minutes, battery_minutes) = match s.as_ref() {
        Some(s) => (minutes(s, AC_KEY), minutes(s, BATTERY_KEY)),
        // The schema's defaults.
        None => (30, 10),
    };
    let mut driver = Driver {
        send: Rc::new(send),
        on_battery: false,
        ac_minutes,
        battery_minutes,
        registered: None,
        idle: false,
        suspended: false,
        generation: 0,
    };
    driver.register();
    DRIVER.with_borrow_mut(|d| *d = Some(driver));

    if let Some(s) = s {
        s.connect_changed(None, |s, key| {
            if key == AC_KEY || key == BATTERY_KEY {
                let (ac, battery) = (minutes(s, AC_KEY), minutes(s, BATTERY_KEY));
                with(|d| {
                    d.ac_minutes = ac;
                    d.battery_minutes = battery;
                    d.register();
                });
            }
        });
        // Kept alive by its signal handler's own reference.
        std::mem::forget(s);
    }
    glib::MainContext::default().spawn_local(upower::watch_on_battery(|b| {
        with(|d| {
            d.on_battery = b;
            d.register();
        })
        .is_some()
    }));
}

/// The watch fired: no input for the sleep time.
pub fn on_idled(id: u32) {
    if id != WATCH_ID {
        return;
    }
    let Some(generation) = with(|d| {
        d.idle = true;
        d.suspended = false;
        d.generation += 1;
        d.generation
    }) else {
        return;
    };
    glib::MainContext::default().spawn_local(async move {
        let mut unanswered = 0;
        loop {
            let on_battery = with(|d| d.on_battery).unwrap_or(false);
            let blocked = idle::inhibited()
                || idle::logind_idle_blocked().await
                || stays_awake(client::keep_awake(on_battery).await, &mut unanswered);
            let go = with(|d| {
                if d.generation != generation || !d.idle || d.suspended {
                    return None;
                }
                if blocked {
                    return Some(false);
                }
                d.suspended = true;
                Some(true)
            })
            .flatten();
            match go {
                Some(true) => {
                    // The lock before sleep follows from logind's
                    // PrepareForSleep, as for any sleep.
                    let _ = logind::suspend().await;
                    break;
                }
                Some(false) => glib::timeout_future(RETRY).await,
                None => break,
            }
        }
    });
}

/// What the ringer's answer about the alarms means; `unanswered` counts those that didn't come.
fn stays_awake(said: Option<bool>, unanswered: &mut u32) -> bool {
    *unanswered = if said.is_some() { 0 } else { *unanswered + 1 };
    said.unwrap_or(*unanswered <= UNANSWERED)
}

/// Input came back: nothing is pending any more.
pub fn on_resumed(id: u32) {
    if id != WATCH_ID {
        return;
    }
    with(|d| {
        d.idle = false;
        d.suspended = false;
        d.generation += 1;
    });
}

impl Driver {
    /// The idle time for the power source now (`None`: never).
    fn timeout(&self) -> Option<Duration> {
        let t = sleep_after(self.on_battery, self.ac_minutes, self.battery_minutes);
        #[cfg(feature = "test-hooks")]
        if t.is_some()
            && let Ok(v) = std::env::var("PIKKO_SLEEP_TEST_S")
            && let Ok(secs) = v.trim().parse::<u64>()
        {
            return Some(Duration::from_secs(secs));
        }
        t
    }

    /// Registers the watch for the timeout, when it isn't the one
    /// registered. The compositor's watch is new, so idleness is reported
    /// anew and anything pending is dropped.
    fn register(&mut self) {
        let timeout = self.timeout();
        if self.registered == Some(timeout) {
            return;
        }
        self.registered = Some(timeout);
        self.idle = false;
        self.suspended = false;
        self.generation += 1;
        let timeout_ms = timeout.map_or(0, |t| u32::try_from(t.as_millis()).unwrap_or(u32::MAX));
        (self.send)(WlCommand::IdleWatch {
            id: WATCH_ID,
            timeout_ms,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ringer_that_does_not_answer_is_asked_again() {
        let mut unanswered = 0;
        let mut told = |said| stays_awake(said, &mut unanswered);
        assert!(told(Some(true)));
        assert!(!told(Some(false)));
        for n in 1..=UNANSWERED {
            assert!(told(None), "{n} without an answer");
        }
        assert!(!told(None), "it is gone");
        assert!(told(Some(true)));
        assert!(told(None), "counted anew");
    }
}
