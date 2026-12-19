//! Summer time by the computer's own clock (`chrono::Local`). It names the two moments of a repeated
//! minute the other way round than the zones in the other tests, and one minute too many. A file
//! of its own: the time zone belongs to the whole program.
#![cfg(unix)]

use std::thread;

use chrono::{Local, NaiveDate, TimeZone, Utc};
use pikko_apps_core::clock::instant;

#[test]
fn the_computers_own_zone_finds_the_first_one_too() {
    // As rules, so it works on a computer without a list of time zones.
    let london = "GMT0BST,M3.5.0/1,M10.5.0";
    let berlin = "CET-1CEST,M3.5.0,M10.5.0/3";
    // The zone, the local day and time, and the moment in UTC.
    for (zone, (month, day), (hour, minute), utc) in [
        // 25 October 2026: at 2:00 in London the clock goes back to 1:00.
        (london, (10, 25), (0, 59), (24, 23, 59)),
        (london, (10, 25), (1, 0), (25, 0, 0)),
        (london, (10, 25), (1, 30), (25, 0, 30)),
        (london, (10, 25), (1, 59), (25, 0, 59)),
        (london, (10, 25), (2, 0), (25, 2, 0)),
        (london, (10, 25), (2, 1), (25, 2, 1)),
        // At 3:00 in Berlin it goes back to 2:00.
        (berlin, (10, 25), (2, 0), (25, 0, 0)),
        (berlin, (10, 25), (2, 30), (25, 0, 30)),
        (berlin, (10, 25), (3, 0), (25, 2, 0)),
        (berlin, (10, 25), (7, 0), (25, 6, 0)),
        // 29 March 2026: at 1:00 in London it goes forward to 2:00.
        (london, (3, 29), (0, 59), (29, 0, 59)),
        (london, (3, 29), (1, 0), (29, 1, 0)),
        (london, (3, 29), (1, 30), (29, 1, 0)),
        (london, (3, 29), (2, 0), (29, 1, 0)),
        (london, (3, 29), (7, 0), (29, 6, 0)),
    ] {
        // SAFETY: this is the only test in this program, and no thread reads the environment now.
        unsafe { std::env::set_var("TZ", zone) };
        let date = NaiveDate::from_ymd_opt(2026, month, day).expect("a date");
        // A thread of its own, because each one remembers the zone for a second.
        let found = thread::spawn(move || instant(date, hour, minute, &Local))
            .join()
            .expect("no panic");
        let (d, h, m) = utc;
        assert_eq!(
            found,
            Some(Utc.with_ymd_and_hms(2026, month, d, h, m, 0).unwrap()),
            "{date} {hour}:{minute:02} with {zone}"
        );
    }
}
