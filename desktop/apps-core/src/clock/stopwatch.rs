//! The stopwatch. It keeps when it was started and not how far it has come, so it goes on while
//! its window is closed and while the computer sleeps or is off.

use serde::{Deserialize, Serialize};

use super::{Moment, Now};

pub const MAX_LAPS: usize = 99;
/// What is said to one lap more.
pub const TOO_MANY_LAPS: &str = "That's 99 laps, the most Clock can keep.";
/// It shows no more than this. A page's numbers are exact up to 2^53.
const LONGEST_MS: u64 = 1 << 52;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stopwatch {
    /// When it was started last; `None` while it stands still.
    since: Option<Moment>,
    /// What it had counted by then.
    before_ms: u64,
    /// How long each finished lap took, the first one first.
    laps: Vec<u64>,
}

impl Stopwatch {
    pub fn runs(&self) -> bool {
        self.since.is_some()
    }

    /// How long each finished lap took, the first one first. The lap that is under way has the
    /// rest of [`Stopwatch::elapsed_ms`].
    pub fn laps(&self) -> &[u64] {
        &self.laps
    }

    fn in_laps(&self) -> u64 {
        self.laps
            .iter()
            .fold(0_u64, |all, lap| all.saturating_add(*lap))
    }

    /// All that it has counted. Setting the clock changes nothing. After a restart only the clock
    /// on the wall is left to go by; when that is behind, the stopwatch waits for it.
    pub fn elapsed_ms(&self, now: &Now) -> u64 {
        let run = self.since.map_or(0, |since| {
            u64::try_from(since.left_ms(now).saturating_neg()).unwrap_or(0)
        });
        self.before_ms
            .saturating_add(run)
            .max(self.in_laps())
            .min(LONGEST_MS)
    }

    pub fn start(&mut self, now: &Now) {
        if !self.runs() {
            self.since = Some(Moment::after(now, 0));
        }
    }

    pub fn stop(&mut self, now: &Now) {
        if self.runs() {
            self.before_ms = self.elapsed_ms(now);
            self.since = None;
        }
    }

    /// Ends the lap that is under way and begins the next one.
    pub fn lap(&mut self, now: &Now) -> Result<(), &'static str> {
        if !self.runs() {
            return Ok(());
        }
        if self.laps.len() >= MAX_LAPS {
            return Err(TOO_MANY_LAPS);
        }
        let lap = self.elapsed_ms(now).saturating_sub(self.in_laps());
        self.laps.push(lap);
        Ok(())
    }

    /// Back to nothing, whether it runs or not.
    pub fn reset(&mut self) {
        *self = Stopwatch::default();
    }

    /// Whether one that was kept can be right.
    pub fn is_sound(&self) -> bool {
        self.laps.len() <= MAX_LAPS && self.before_ms <= LONGEST_MS && self.in_laps() <= LONGEST_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, TimeDelta, TimeZone, Utc};
    use uuid::Uuid;

    const MINUTE: u64 = 60_000;

    /// A computer whose two clocks can be moved.
    struct Computer(Now);

    impl Computer {
        fn on() -> Computer {
            Computer(Now {
                wall: Utc.with_ymd_and_hms(2026, 12, 17, 16, 18, 0).unwrap(),
                boot: Uuid::from_u128(1),
                up_ms: 5000,
            })
        }

        /// Time goes by, in use or asleep.
        fn wait(&mut self, ms: u64) {
            self.0.wall += TimeDelta::milliseconds(ms as i64);
            self.0.up_ms += ms;
        }

        fn off_for(&mut self, ms: u64) {
            self.wait(ms);
            self.0.boot = Uuid::from_u128(self.0.boot.as_u128() + 1);
            self.0.up_ms = 800;
        }

        fn set_clock(&mut self, minutes: i64) {
            self.0.wall += TimeDelta::minutes(minutes);
        }
    }

    /// As it is after its window was closed and opened again.
    fn kept(s: &Stopwatch) -> Stopwatch {
        let text = serde_json::to_string(s).expect("JSON");
        serde_json::from_str(&text).expect("the same")
    }

    #[test]
    fn it_counts_stops_and_goes_on() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        assert_eq!((s.runs(), s.elapsed_ms(&c.0)), (false, 0));
        s.start(&c.0);
        c.wait(1234);
        assert_eq!((s.runs(), s.elapsed_ms(&c.0)), (true, 1234));
        // Start once more doesn't begin anew.
        s.start(&c.0);
        c.wait(766);
        s.stop(&c.0);
        c.wait(MINUTE);
        assert_eq!((s.runs(), s.elapsed_ms(&c.0)), (false, 2000));
        s.stop(&c.0);
        assert_eq!(s.elapsed_ms(&c.0), 2000, "stopped twice");
        s.start(&c.0);
        c.wait(500);
        assert_eq!(s.elapsed_ms(&c.0), 2500);
        s.reset();
        assert_eq!(s, Stopwatch::default(), "also while it runs");
    }

    #[test]
    fn it_goes_on_without_its_window_and_over_a_restart() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        s.start(&c.0);
        c.wait(10 * MINUTE);
        s.lap(&c.0).expect("a lap");
        let mut s = kept(&s);
        c.wait(5 * MINUTE);
        assert_eq!(s.elapsed_ms(&c.0), 15 * MINUTE);
        c.off_for(60 * MINUTE);
        assert_eq!(s.elapsed_ms(&c.0), 75 * MINUTE);
        c.wait(1);
        s.stop(&c.0);
        c.off_for(MINUTE);
        assert_eq!(kept(&s).elapsed_ms(&c.0), 75 * MINUTE + 1);
        assert_eq!(s.laps(), [10 * MINUTE]);
    }

    #[test]
    fn setting_the_clock_changes_nothing() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        s.start(&c.0);
        c.wait(MINUTE);
        for minutes in [-600, 1200, -5_000_000] {
            c.set_clock(minutes);
            assert_eq!(s.elapsed_ms(&c.0), MINUTE);
        }
    }

    #[test]
    fn a_clock_that_is_behind_after_a_restart_never_takes_it_back() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        s.start(&c.0);
        c.wait(10 * MINUTE);
        s.stop(&c.0);
        s.start(&c.0);
        c.wait(10 * MINUTE);
        s.lap(&c.0).expect("a lap");
        c.off_for(MINUTE);
        // A computer without a battery for its clock starts in 1970, until the internet tells it.
        let right = c.0.wall;
        c.0.wall = DateTime::UNIX_EPOCH;
        assert_eq!(s.elapsed_ms(&c.0), 20 * MINUTE, "what the laps add up to");
        let mut stopped = s.clone();
        stopped.lap(&c.0).expect("a lap");
        stopped.stop(&c.0);
        assert_eq!(stopped.laps(), [20 * MINUTE, 0]);
        assert_eq!(stopped.elapsed_ms(&c.0), 20 * MINUTE);
        c.0.wall = right;
        assert_eq!(s.elapsed_ms(&c.0), 21 * MINUTE, "and it is right again");
    }

    #[test]
    fn laps_add_up() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        s.lap(&c.0).expect("nothing to do");
        assert_eq!(s.laps(), [0; 0], "it stands still");
        s.start(&c.0);
        for ms in [61_000, 0, 59_123] {
            c.wait(ms);
            s.lap(&c.0).expect("a lap");
        }
        c.wait(7);
        assert_eq!(s.laps(), [61_000, 0, 59_123]);
        assert_eq!(s.elapsed_ms(&c.0) - s.laps().iter().sum::<u64>(), 7);
        // A stop in the middle of a lap isn't part of it.
        s.stop(&c.0);
        c.wait(MINUTE);
        s.start(&c.0);
        c.wait(3);
        s.lap(&c.0).expect("a lap");
        assert_eq!(s.laps(), [61_000, 0, 59_123, 10]);
    }

    #[test]
    fn ninety_nine_laps_at_most() {
        let (mut c, mut s) = (Computer::on(), Stopwatch::default());
        s.start(&c.0);
        for _ in 0..MAX_LAPS {
            c.wait(10);
            s.lap(&c.0).expect("a lap");
        }
        c.wait(10);
        assert_eq!(s.lap(&c.0), Err(TOO_MANY_LAPS));
        assert_eq!(s.laps().len(), MAX_LAPS);
        assert!(s.runs() && s.is_sound());
        assert_eq!(s.elapsed_ms(&c.0), 1000, "it still counts");
    }

    #[test]
    fn what_cant_be_right_isnt_sound() {
        let now = Computer::on().0;
        for text in [
            format!(r#"{{"since":null,"before_ms":{},"laps":[]}}"#, u64::MAX),
            format!(
                r#"{{"since":null,"before_ms":0,"laps":[{0},{0}]}}"#,
                u64::MAX
            ),
            format!(
                r#"{{"since":null,"before_ms":0,"laps":{:?}}}"#,
                [0; MAX_LAPS + 1]
            ),
        ] {
            let s: Stopwatch = serde_json::from_str(&text).expect("it parses");
            assert!(!s.is_sound(), "{text}");
            // Nor does it end the program.
            assert!(s.elapsed_ms(&now) <= LONGEST_MS);
        }
        // One that was started before there were clocks shows a big number, and an exact one.
        let old = r#"{"since":{"at":"-200000-01-01T00:00:00Z","boot":"00000000-0000-0000-0000-000000000009","up_ms":18446744073709551615},"before_ms":0,"laps":[]}"#;
        let s: Stopwatch = serde_json::from_str(old).expect("it parses");
        assert!(s.is_sound());
        assert_eq!(s.elapsed_ms(&now), LONGEST_MS);
    }
}
