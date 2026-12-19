//! Who is asking: the name of the phone (or other remote client) a request
//! came from, so History can say "from Pixel 8".
//!
//! It is carried with the running request (a task-local), not in every
//! function's arguments, and only `Service` sets it, for an
//! `OnBehalf` request. It is a label for the person to read. It is never
//! used to decide what is allowed. Whether there is another device at all
//! ([`is_remote`]) does decide what an answer may show.

use std::future::Future;

/// The longest name kept.
pub const MAX_NAME_CHARS: usize = 40;

tokio::task_local! {
    static ASKER: Option<String>;
    /// The phone's own id, when its link says it.
    static REMOTE: Option<String>;
}

/// Makes a name safe to show: control characters and direction marks go,
/// spaces are trimmed, and it is cut to 40 characters. `None` if nothing
/// readable is left.
pub fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw
        .chars()
        .filter(|c| !c.is_control() && !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Runs `fut` as a request from `name`.
pub async fn scope<F: Future>(name: Option<String>, fut: F) -> F::Output {
    ASKER.scope(name, fut).await
}

/// The asker of the request being served, if it came from a remote client.
pub fn current() -> Option<String> {
    ASKER.try_with(|a| a.clone()).ok().flatten()
}

/// Runs `fut` as a request from another device, called `name`. `phone` is its own id at the link,
/// which an older link doesn't send.
pub async fn remote<F: Future>(name: Option<String>, phone: Option<String>, fut: F) -> F::Output {
    REMOTE.scope(phone, scope(name, fut)).await
}

/// Whether the request being served came from another device, even one without a readable name.
/// Such an answer leaves this computer.
pub fn is_remote() -> bool {
    REMOTE.try_with(|_| ()).is_ok()
}

/// The id of the phone that asks, which stays when the phone is given another name. `None` here,
/// and from an older link.
pub fn phone() -> Option<String> {
    REMOTE.try_with(Clone::clone).ok().flatten()
}
