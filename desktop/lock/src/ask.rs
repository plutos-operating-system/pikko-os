//! Ask without unlocking: the words typed on the lock page go to agentd, which
//! decides what a locked screen may do (a few music controls, setting and
//! stopping alarms and timers, nothing in the cloud, no approval cards). The
//! lock only passes the words and shows one of three cards back
//! ([`crate::cards::lock_card`]).

use std::path::PathBuf;

use pikko_bridge::LockCard;
use pikko_shell_core::agent::AgentClient;

use crate::cards::lock_card;

/// The longest ask, in characters.
pub const MAX_CHARS: usize = 500;

/// The ask as it will be sent: trimmed, and `None` when empty or too long.
pub fn prepare(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > MAX_CHARS {
        return None;
    }
    Some(t.to_owned())
}

/// Runs one ask on its own thread (the lock's main loop is GLib's, agentd's
/// client needs a Tokio runtime). Sends `Working` when work starts, then
/// exactly one `Done` or `Refused`, and drops `tx`. `tx` must be unbounded.
pub fn spawn(socket: PathBuf, text: String, tx: async_channel::Sender<LockCard>) {
    std::thread::spawn(move || {
        let refuse = |message: &str| LockCard::Refused {
            message: message.to_owned(),
        };
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt,
            Err(_) => {
                let _ = tx.try_send(refuse("Plutos can't answer right now."));
                return;
            }
        };
        let client = AgentClient::new(socket);
        let working = tx.clone();
        let card = rt.block_on(async {
            match client
                .ask(&text, |_| {
                    let _ = working.try_send(LockCard::Working);
                })
                .await
            {
                Ok(r) => lock_card(r),
                Err(down) => refuse(&down.to_string()),
            }
        });
        let _ = tx.try_send(card);
    });
}
