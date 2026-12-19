//! The ringer (`pikko-ringer`, desktop/ringer) keeps the alarms and timers. This brings what it
//! says to the main loop, and tells it what its sentences depend on ("Keep the lid open."). The
//! card on the screen is `host::ring`'s.

use gtk4::glib;
use pikko_bridge::RingingView;
use pikko_ringer::client::{self, Told};

/// What the ringer is told about this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Machine {
    /// Times as "3:20 PM".
    pub h12: bool,
    /// It runs on battery and goes to sleep by itself after a while.
    pub battery_sleeps: bool,
    /// Closing the lid puts it to sleep.
    pub lid_sleeps: bool,
}

/// What rings, from now on, for as long as somebody receives it.
pub fn follow() -> async_channel::Receiver<Told<RingingView>> {
    let (tx, rx) = async_channel::unbounded();
    client::follow("pikko-shell", move |told| tx.send_blocking(told).is_ok());
    rx
}

/// Tells the ringer what is sent here: one after the other, so the newest is what it knows last.
pub fn teller() -> async_channel::Sender<Machine> {
    let (tx, rx) = async_channel::unbounded::<Machine>();
    glib::MainContext::default().spawn_local(async move {
        while let Ok(mut m) = rx.recv().await {
            while let Ok(newer) = rx.try_recv() {
                m = newer;
            }
            // Told again when the ringer is back, if it was gone.
            if let Err(e) = client::set_machine(m.h12, m.battery_sleeps, m.lid_sleeps).await {
                eprintln!("pikko-shell: the ringer wasn't told about this computer: {e}");
            }
        }
    });
    tx
}
