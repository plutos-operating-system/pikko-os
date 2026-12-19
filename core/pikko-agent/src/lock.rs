//! Whether the screen is locked. While it is, agentd itself refuses
//! everything except a few safe things (see [`LOCKED_SAFE_TOOLS`]), whoever
//! asks: no cloud, no approval cards, no undo.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use async_trait::async_trait;

/// The only tools a request may run while the screen is locked, and only
/// when a fixed pattern picks them (never the model).
pub const LOCKED_SAFE_TOOLS: [&str; 7] = [
    "media.play",
    "media.pause",
    "media.next",
    "clock.set",
    "clock.stop",
    "clock.snooze",
    // Only what was set while locked (see `clock::Clock::next`).
    "clock.turn_off",
];

/// The reply to everything else while the screen is locked.
pub const LOCKED_REFUSAL: &str = "I can do that after you unlock.";

/// Answers whether the screen is locked right now.
pub trait LockWatch: Send + Sync {
    fn locked(&self) -> bool;
}

/// A computer whose lock agentd can't see (the Mac).
pub struct NeverLocked;

impl LockWatch for NeverLocked {
    fn locked(&self) -> bool {
        false
    }
}

/// Locked while a file exists. The pretend system's lock screen.
pub struct FileLock(pub PathBuf);

impl FileLock {
    pub fn new(path: PathBuf) -> Self {
        FileLock(path)
    }
}

impl LockWatch for FileLock {
    fn locked(&self) -> bool {
        // Only a file that is clearly missing means unlocked.
        match std::fs::symlink_metadata(&self.0) {
            Ok(_) => true,
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        }
    }
}

/// Where logind's view of this user's display session comes from.
#[async_trait]
pub trait LogindSource: Send + Sync {
    /// The object path of this user's display session, read now. `Ok(None)`
    /// only when logind answers that there is none; anything that goes wrong
    /// on the way is an error.
    async fn display_session(&self) -> Result<Option<String>, String>;
    /// Starts watching that session's `LockedHint`.
    async fn watch(&self, session: &str) -> Result<Box<dyn LockedHintWatch>, String>;
}

/// The `LockedHint` of one session: its value now, then each change.
#[async_trait]
pub trait LockedHintWatch: Send {
    /// The next value. An error means it can't be read any more.
    async fn next(&mut self) -> Result<bool, String>;
}

/// The session lock as logind reports it (`LockedHint`), kept up to date in
/// the background. It fails closed: locked until the first read, and locked
/// on any doubt. Only logind's own answer that the user has no display
/// session means unlocked without a `LockedHint`.
pub struct LogindLock {
    locked: AtomicBool,
}

impl LockWatch for LogindLock {
    fn locked(&self) -> bool {
        self.locked.load(SeqCst)
    }
}

/// How long to wait before looking again, and how often the display session
/// is checked while it is watched.
#[cfg(target_os = "linux")]
const LOGIND_RETRY: Duration = Duration::from_secs(5);

/// At most one line about lock-reading trouble per this long.
const LOG_EVERY: Duration = Duration::from_secs(60);

/// Why a watch stopped.
enum WatchEnd {
    /// The hint couldn't be read: wait before trying again.
    Failed(String),
    /// The display session changed or went away: look it up again now.
    Moved,
}

impl LogindLock {
    /// Watches this user's display session on the system bus.
    #[cfg(target_os = "linux")]
    pub fn spawn() -> Arc<LogindLock> {
        Self::spawn_with(Arc::new(system::SystemLogind::default()), LOGIND_RETRY)
    }

    /// Watches `source` in the background. `retry` is both the wait before
    /// trying again after a failure and how often the display session is
    /// re-checked while watched. Call inside a Tokio runtime.
    pub fn spawn_with(source: Arc<dyn LogindSource>, retry: Duration) -> Arc<LogindLock> {
        let lock = Arc::new(LogindLock {
            locked: AtomicBool::new(true),
        });
        let watcher = lock.clone();
        tokio::spawn(async move { watcher.run(source.as_ref(), retry).await });
        lock
    }

    fn set(&self, locked: bool) {
        self.locked.store(locked, SeqCst);
    }

    async fn run(&self, source: &dyn LogindSource, retry: Duration) {
        let mut last_log: Option<tokio::time::Instant> = None;
        let mut fail = |_why: String| {
            // Locked first, then (rarely) say so. The reason may name D-Bus
            // objects but never anything the person typed.
            self.set(true);
            if last_log.is_none_or(|t| t.elapsed() >= LOG_EVERY) {
                last_log = Some(tokio::time::Instant::now());
                eprintln!(
                    "I couldn't read whether the screen is locked, so I'm treating it as locked."
                );
            }
        };
        loop {
            let session = match source.display_session().await {
                Ok(Some(session)) => session,
                Ok(None) => {
                    self.set(false);
                    tokio::time::sleep(retry).await;
                    continue;
                }
                Err(e) => {
                    fail(e);
                    tokio::time::sleep(retry).await;
                    continue;
                }
            };
            // Locked until this session's own hint has been read.
            self.set(true);
            let watch = match source.watch(&session).await {
                Ok(w) => w,
                Err(e) => {
                    fail(e);
                    tokio::time::sleep(retry).await;
                    continue;
                }
            };
            match self.watch_session(source, &session, watch, retry).await {
                WatchEnd::Failed(e) => {
                    fail(e);
                    tokio::time::sleep(retry).await;
                }
                WatchEnd::Moved => self.set(true),
            }
        }
    }

    /// Follows one session's hint, re-checking every `retry` that it is still
    /// the user's display session (logind never ends the hint's stream when
    /// a session goes away, so its last value would otherwise stick).
    async fn watch_session(
        &self,
        source: &dyn LogindSource,
        session: &str,
        mut watch: Box<dyn LockedHintWatch>,
        retry: Duration,
    ) -> WatchEnd {
        let mut recheck = tokio::time::interval(retry);
        recheck.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        recheck.tick().await;
        loop {
            // The pending read is kept across re-checks, so no change is lost.
            let read = {
                let mut next = std::pin::pin!(watch.next());
                loop {
                    tokio::select! {
                        read = &mut next => break read,
                        _ = recheck.tick() => match source.display_session().await {
                            Ok(Some(s)) if s == session => {}
                            Ok(_) => return WatchEnd::Moved,
                            Err(e) => return WatchEnd::Failed(e),
                        },
                    }
                }
            };
            match read {
                Ok(hint) => self.set(hint),
                Err(e) => return WatchEnd::Failed(e),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::future::poll_fn;
    use std::pin::Pin;

    use async_trait::async_trait;
    use zbus::export::futures_core::Stream;
    use zbus::proxy::{Builder, CacheProperties, PropertyStream};
    use zbus::{Connection, OwnedObjectPath, Proxy};

    use super::{LockedHintWatch, LogindSource};

    const LOGIN1: &str = "org.freedesktop.login1";

    /// The system bus connection is kept between reads and dropped after an
    /// error, so the next read connects afresh.
    #[derive(Default)]
    pub struct SystemLogind {
        conn: tokio::sync::Mutex<Option<Connection>>,
    }

    fn text(e: zbus::Error) -> String {
        e.to_string()
    }

    impl SystemLogind {
        async fn conn(&self) -> Result<Connection, String> {
            let mut held = self.conn.lock().await;
            if let Some(c) = held.as_ref() {
                return Ok(c.clone());
            }
            let c = Connection::system().await.map_err(text)?;
            *held = Some(c.clone());
            Ok(c)
        }

        async fn read_display(&self, conn: &Connection) -> Result<Option<String>, String> {
            let manager = Proxy::new(
                conn,
                LOGIN1,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
            )
            .await
            .map_err(text)?;
            // SAFETY: getuid has no preconditions and can't fail.
            let uid = unsafe { libc::getuid() };
            let user: OwnedObjectPath = manager.call("GetUser", &(uid,)).await.map_err(text)?;
            let user: Proxy<'static> = Builder::new(conn)
                .destination(LOGIN1)
                .path(user)
                .interface("org.freedesktop.login1.User")
                .cache_properties(CacheProperties::No)
                .build()
                .await
                .map_err(text)?;
            let (_, display): (String, OwnedObjectPath) =
                user.get_property("Display").await.map_err(text)?;
            Ok((display.as_str() != "/").then(|| display.as_str().to_string()))
        }
    }

    #[async_trait]
    impl LogindSource for SystemLogind {
        async fn display_session(&self) -> Result<Option<String>, String> {
            let conn = self.conn().await?;
            let read = self.read_display(&conn).await;
            if read.is_err() {
                *self.conn.lock().await = None;
            }
            read
        }

        async fn watch(&self, session: &str) -> Result<Box<dyn LockedHintWatch>, String> {
            let conn = self.conn().await?;
            // Cached up front: the change signal is listened to before the
            // first read, so no change is missed in between.
            let session: Proxy<'static> = Builder::new(&conn)
                .destination(LOGIN1)
                .path(session.to_string())
                .interface("org.freedesktop.login1.Session")
                .cache_properties(CacheProperties::Yes)
                .build()
                .await
                .map_err(text)?;
            let changes = Box::pin(session.receive_property_changed::<bool>("LockedHint").await);
            Ok(Box::new(SessionWatch {
                _session: session,
                changes,
            }))
        }
    }
    struct SessionWatch {
        _session: Proxy<'static>,
        changes: Pin<Box<PropertyStream<'static, bool>>>,
    }

    #[async_trait]
    impl LockedHintWatch for SessionWatch {
        async fn next(&mut self) -> Result<bool, String> {
            // The stream gives the current value first, then each change.
            let changed = poll_fn(|cx| self.changes.as_mut().poll_next(cx))
                .await
                .ok_or_else(|| "the session stopped reporting".to_string())?;
            changed.get().await.map_err(text)
        }
    }
}
