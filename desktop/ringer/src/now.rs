//! What time it is, as the rules in `pikko_apps_core::clock` ask for it. The ringer looks at it, and
//! so does Clock's window, which counts on from what the ringer said.

use std::fs;

use chrono::Utc;
use pikko_apps_core::clock::Now;
use rustix::time::{ClockId, clock_gettime};
use uuid::Uuid;

/// Goes on while the computer sleeps. (Elsewhere than on Linux only tests run.)
#[cfg(target_os = "linux")]
const SINCE_START: ClockId = ClockId::Boottime;
#[cfg(not(target_os = "linux"))]
const SINCE_START: ClockId = ClockId::Monotonic;

/// Which start of the computer this is. Where the system doesn't say, it is a new one for each
/// program, and what was kept goes by the clock on the wall.
pub fn this_boot() -> Uuid {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .ok()
        .and_then(|id| id.trim().parse().ok())
        .unwrap_or_else(Uuid::new_v4)
}

pub fn now(boot: Uuid) -> Now {
    let up = clock_gettime(SINCE_START);
    Now {
        wall: Utc::now(),
        boot,
        up_ms: up.tv_sec as u64 * 1000 + up.tv_nsec as u64 / 1_000_000,
    }
}
