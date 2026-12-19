//! The lock manager (design 9.1.5): the shell's side of locking. The lock
//! screen is `pikko-lock` (its own process, the user unit
//! `pikko-lock.service`); the shell never draws it, never follows it and
//! never unlocks anything.
//!
//! [`request_lock`] is the one way in. Triggers: Super+L (`Shell1.Lock`),
//! the menu bar's and the command bar's **Lock**, logind's `Lock` signal
//! for this session, `org.freedesktop.ScreenSaver.Lock`, the idle policy
//! and the sleep gate. It reads the session's `LockedHint` and the unit's
//! state, then (`pikko_signin_core::lockview::on_request`):
//!
//! - hint false: `SetLockedHint(true)` through `pikko_login`, on exactly
//!   this session's path (`$XDG_SESSION_ID`, never `session/self`), then
//!   `StartUnit("pikko-lock.service", "replace")`. The hint goes first, so
//!   computer control's guard (SP2) stops its own session as soon as it
//!   sees `locked`; this code never calls computer control;
//! - hint true and the unit not running: `ResetFailedUnit`, then
//!   `StartUnit`;
//! - otherwise nothing.
//!
//! The shell never clears the hint: `pikko-lock` does, after a real
//! unlock. When the shell starts it reconciles the same way
//! (`lockview::reconcile`): a session left locked gets its lock screen
//! started again, and a lock screen that covers the session
//! (`org.pikkoos.Lock1.Covered`) with no hint gets the hint.
//!
//! `Covered` is followed from the lock's own bus name only (the owner is
//! looked up for every change); when the lock leaves the bus, `Covered` is
//! false again. Whoever needs it (the sleep gate, `ScreenSaver.GetActive`)
//! subscribes with [`subscribe_covered`].
//!
//! Only whole requests are serialised: one runs at a time, and requests
//! that arrive meanwhile run once more afterwards.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use futures_util::StreamExt;
use gtk4::{gio, glib};
use pikko_login::session;
use pikko_signin_core::lockview::{LockCmd, LockView, on_request, reconcile};
use zbus::Variant;
use zbus::message::Type as MessageType;
use zbus::{Connection, MatchRule, MessageStream};

use crate::services::systemd::{self, LOCK_UNIT};

const LOCK_NAME: &str = "org.pikkoos.Lock1";
const LOCK_PATH: &str = "/org/pikkoos/Lock1";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Someone asked for a lock.
    Request,
    /// The shell started (or the lock screen now covers the session).
    Reconcile,
}

thread_local! {
    static COVERED: Cell<bool> = const { Cell::new(false) };
    static SUBSCRIBERS: RefCell<Vec<async_channel::Sender<bool>>> = const { RefCell::new(Vec::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
}

/// Locks the screen (see the module notes). Returns at once; main loop only.
pub fn request_lock() {
    run(Mode::Request);
}

/// Whether the lock screen covers the session now.
pub fn covered() -> bool {
    COVERED.get()
}

/// The current `Covered`, and every change after it. Main loop only.
pub fn subscribe_covered() -> (bool, async_channel::Receiver<bool>) {
    let (tx, rx) = async_channel::unbounded();
    SUBSCRIBERS.with_borrow_mut(|s| s.push(tx));
    (COVERED.get(), rx)
}

/// Reconciles with logind and systemd now, then follows `Covered`.
/// Call once, at start.
pub fn start() {
    glib::MainContext::default().spawn_local(async {
        if let Some(c) = read_covered().await {
            COVERED.set(c);
        }
        run(Mode::Reconcile);
        follow_covered().await;
    });
}

fn run(mode: Mode) {
    if BUSY.replace(true) {
        // Whatever the running one decided, ask again afterwards.
        AGAIN.set(true);
        return;
    }
    glib::MainContext::default().spawn_local(async move {
        let mut mode = mode;
        loop {
            AGAIN.set(false);
            apply(mode).await;
            if !AGAIN.get() {
                break;
            }
            mode = Mode::Request;
        }
        BUSY.set(false);
    });
}

/// Whether the kernel command line is the live session's ("Try Pikko" from the USB stick).
pub fn is_live(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|w| w == "boot=casper")
}

/// Whether the boot menu's "Install Plutos OS" entry started this session (`pikko.install=1`
/// next to `boot=casper`): the installer opens full screen straight away.
pub fn wants_installer(cmdline: &str) -> bool {
    is_live(cmdline) && cmdline.split_whitespace().any(|w| w == "pikko.install=1")
}

/// Whether this session may be locked at all. A lock screen only makes sense when there is a
/// password to type: never in the live session ("Try Pikko", `boot=casper`, whose user has an
/// empty password), never for an account with no password (`passwd -S` says `NP`). When either
/// can't be read, it locks: the safe side.
pub fn lock_allowed(cmdline: &str, passwd_status: Option<&str>) -> bool {
    if is_live(cmdline) {
        return false;
    }
    !matches!(
        passwd_status.and_then(|s| s.split_whitespace().nth(1)),
        Some("NP")
    )
}

/// [`lock_allowed`] for this session.
pub async fn may_lock() -> bool {
    gio::spawn_blocking(|| {
        let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
        // `passwd -S` with no name reports the caller's own account (passwd is setuid).
        let status = std::process::Command::new("passwd")
            .arg("-S")
            .env("LC_ALL", "C")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        lock_allowed(&cmdline, status.as_deref())
    })
    .await
    .unwrap_or(true)
}

async fn apply(mode: Mode) {
    if !may_lock().await {
        eprintln!(
            "pikko-shell: not locking: this session has no password (live session or none set)"
        );
        return;
    }
    // The hint and the session, when logind answers. Without them the
    // screen is still covered: the unit starts anyway.
    let logind = match Connection::system().await {
        Ok(conn) => match session::own_session(&conn).await {
            Ok(sref) => Some((conn, sref)),
            Err(e) => {
                eprintln!("pikko-shell: no session to lock: {e}");
                None
            }
        },
        Err(e) => {
            eprintln!("pikko-shell: no system bus to lock with: {e}");
            None
        }
    };
    let hint = match &logind {
        Some((conn, sref)) => session::locked_hint(conn, sref).await.unwrap_or(false),
        None => false,
    };
    let view = LockView {
        hint,
        unit_active: systemd::unit_active(LOCK_UNIT).await,
        covered: COVERED.get(),
    };
    let cmds = match mode {
        Mode::Request => on_request(&view),
        Mode::Reconcile => reconcile(&view),
    };
    for cmd in cmds {
        match cmd {
            // The shell never clears the hint (the policy never asks it to).
            LockCmd::SetHint(false) => {}
            LockCmd::SetHint(true) => {
                if let Some((conn, sref)) = &logind
                    && let Err(e) = session::set_locked_hint(conn, sref, true).await
                {
                    // The screen still locks; agentd may not know.
                    eprintln!("pikko-shell: LockedHint not set: {e}");
                }
            }
            LockCmd::StartUnit => start_lock_unit().await,
            LockCmd::ResetFailedThenStartUnit => {
                if let Err(e) = systemd::reset_failed_unit(LOCK_UNIT).await {
                    eprintln!("pikko-shell: {e}");
                }
                start_lock_unit().await;
            }
        }
    }
}

async fn start_lock_unit() {
    if let Err(e) = systemd::start_unit(LOCK_UNIT).await {
        eprintln!("pikko-shell: the lock screen didn't start: {e}");
    }
}

fn set_covered(covered: bool) {
    if COVERED.replace(covered) == covered {
        return;
    }
    SUBSCRIBERS.with_borrow_mut(|subs| subs.retain(|tx| tx.try_send(covered).is_ok()));
    // A lock screen the shell didn't start: the session counts as locked.
    if covered {
        run(Mode::Reconcile);
    }
}

/// `Covered` as the lock's bus name says now (`None`: nobody owns it, or
/// no answer).
async fn read_covered() -> Option<bool> {
    let conn = Connection::session().await.ok()?;
    read_covered_on(&conn).await
}

async fn read_covered_on(conn: &Connection) -> Option<bool> {
    let reply = conn
        .call_method(
            Some(LOCK_NAME),
            LOCK_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(LOCK_NAME, "Covered"),
        )
        .await
        .ok()?;
    let value: zbus::OwnedVariant = reply.body().deserialize().ok()?;
    bool::try_from(value).ok()
}

/// The unique name that owns the lock's bus name.
async fn lock_owner(conn: &Connection) -> Option<String> {
    let reply = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetNameOwner",
            &(LOCK_NAME,),
        )
        .await
        .ok()?;
    reply.body().deserialize().ok()
}

/// Follows `Covered` for good, connecting again after a failure.
async fn follow_covered() {
    loop {
        if follow_covered_once().await.is_none() {
            // Nothing left to trust: not covered until it says so again.
            set_covered(false);
        }
        glib::timeout_future(Duration::from_secs(2)).await;
    }
}

async fn follow_covered_once() -> Option<()> {
    let conn = Connection::session().await.ok()?;
    let props = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .path(LOCK_PATH)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .arg(0, LOCK_NAME)
        .build()
        .ok()?;
    let owner = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, LOCK_NAME)
        .build()
        .ok()?;
    let props = MessageStream::for_match_rule(props, &conn, None)
        .await
        .ok()?;
    let owner = MessageStream::for_match_rule(owner, &conn, None)
        .await
        .ok()?;
    set_covered(read_covered_on(&conn).await.unwrap_or(false));

    enum News {
        Props(zbus::Message),
        Owner,
    }
    let news = futures_util::stream::select(
        props.filter_map(|m| async move { m.ok().map(News::Props) }),
        owner.map(|_| News::Owner),
    );
    futures_util::pin_mut!(news);
    while let Some(n) = news.next().await {
        match n {
            News::Owner => {
                // Gone: the screen isn't covered by it any more. Back (or
                // another one): ask it.
                set_covered(read_covered_on(&conn).await.unwrap_or(false));
            }
            News::Props(msg) => {
                // Only the lock's own bus name counts.
                let sender = msg.header().sender().map(|s| s.to_string());
                if sender.is_none() || sender != lock_owner(&conn).await {
                    continue;
                }
                let body = msg.body();
                let Ok((_, changed, _)) =
                    body.deserialize::<(String, HashMap<String, Variant<'_>>, Vec<String>)>()
                else {
                    continue;
                };
                if let Some(Variant::Bool(covered)) = changed.get("Covered") {
                    set_covered(*covered);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{lock_allowed, wants_installer};

    #[test]
    fn only_the_install_entry_opens_the_installer() {
        assert!(wants_installer("boot=casper quiet pikko.install=1 ---"));
        assert!(!wants_installer("boot=casper quiet ---"));
        assert!(!wants_installer("root=UUID=x rw pikko.install=1"));
        assert!(!wants_installer("boot=casper pikko.install=10"));
    }

    #[test]
    fn the_live_session_never_locks() {
        let live = "BOOT_IMAGE=/casper/vmlinuz boot=casper quiet splash ---";
        assert!(!lock_allowed(live, Some("pikko P 12/06/2026 0 99999 7 -1")));
        assert!(!lock_allowed(live, None));
    }

    #[test]
    fn an_account_without_a_password_never_locks() {
        let installed = "BOOT_IMAGE=/roots/@/vmlinuz root=UUID=x rootflags=subvol=@ rw";
        assert!(!lock_allowed(
            installed,
            Some("asha NP 12/06/2026 0 99999 7 -1")
        ));
    }

    #[test]
    fn an_account_with_a_password_locks_and_unknown_locks() {
        let installed = "BOOT_IMAGE=/roots/@/vmlinuz root=UUID=x rootflags=subvol=@ rw";
        assert!(lock_allowed(
            installed,
            Some("asha P 12/06/2026 0 99999 7 -1")
        ));
        assert!(lock_allowed(
            installed,
            Some("asha L 12/06/2026 0 99999 7 -1")
        ));
        assert!(lock_allowed(installed, None), "can't tell: lock");
        assert!(
            lock_allowed("root=/dev/sda2 noboot=casperx", Some("")),
            "only the exact word counts"
        );
    }
}
