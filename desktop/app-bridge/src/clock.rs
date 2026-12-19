//! Clock's page: what it shows ([`ClockView`]), hears ([`ClockEvent`]) and gets back.
//!
//! The alarms and timers are the ringer's and come in its words, so Clock, the desktop and the
//! assistant always say the same. The stopwatch and the cities are the window's own. The page
//! keeps none of it: it shows the last view it got, and only counts on from it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The longest typed sentence, or beginning of a city's name, in characters.
pub const MAX_CLOCK_TEXT: usize = 200;
/// The longest name of an alarm or a timer, in characters.
pub const MAX_CLOCK_NAME: usize = 60;
/// The longest timer, in seconds.
pub const MAX_CLOCK_TIMER_S: u32 = 24 * 60 * 60;
/// Every day of the week, as bits.
pub const MAX_CLOCK_DAYS: u8 = 0b111_1111;

/// Everything Clock shows: the reply to `ClockState`, and the event `clock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockView {
    /// The time here: "21:48", or "9:48 PM".
    pub time: String,
    /// "Thursday 17 December".
    pub date: String,
    /// Times are shown with AM and PM.
    pub h12: bool,
    pub ringer: ClockRinger,
    /// The sentence under the time: "Next alarm in 9 hours 12 minutes. Keep the lid open." Empty
    /// until the ringer has answered.
    pub sentence: String,
    /// The sentence is a warning.
    pub warn: bool,
    /// By the time of the day. With a ringer that is gone, what it said last.
    pub alarms: Vec<ClockAlarm>,
    /// In the order they were started.
    pub timers: Vec<ClockTimer>,
    pub stopwatch: ClockWatch,
    /// In the order they were added.
    pub cities: Vec<ClockCity>,
}

/// Whether something can ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub enum ClockRinger {
    /// It was asked and hasn't answered yet.
    Asked,
    Here,
    /// It doesn't answer: alarms can be seen but not changed, and there is "Try again".
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockAlarm {
    /// No timer has the same one.
    pub id: u32,
    pub hour: u8,
    pub minute: u8,
    /// "7:00", or "7:00 AM".
    pub time: String,
    /// "Weekdays", "Tomorrow" or "Snoozed until 7:10".
    pub when: String,
    /// The days it repeats on: bit 0 is Monday, bit 6 is Sunday. None of them is once.
    pub days: u8,
    /// The day a one-time alarm is for, while that is still to come: "Tomorrow", "Friday 25
    /// December". A change of its time keeps it.
    pub date: Option<String>,
    /// The person's own text, or nothing.
    pub name: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockTimer {
    pub id: u32,
    /// The person's own text, or nothing.
    pub name: String,
    /// "10 minute timer".
    pub label: String,
    /// "Ready at 21:56", or "Paused".
    pub when: String,
    pub paused: bool,
    pub length_s: u32,
    /// What was left when this was sent. Nothing: it rings.
    pub left_ms: u32,
}

/// The stopwatch when this was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockWatch {
    pub runs: bool,
    #[ts(type = "number")]
    pub elapsed_ms: u64,
    /// How long each finished lap took, the first one first. The lap that runs has the rest.
    #[ts(type = "Array<number>")]
    pub laps: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockCity {
    pub id: u32,
    /// "London", with its country when it has a bigger namesake: "London, Canada".
    pub name: String,
    /// The time there.
    pub time: String,
    /// "Tomorrow, 5 hours 30 minutes ahead of you".
    pub apart: String,
}

/// A city to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockFound {
    pub id: u32,
    pub name: String,
    pub country: String,
}

/// The reply to `ClockFindCity`: at most six, the likeliest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockFoundReply {
    pub cities: Vec<ClockFound>,
}

/// Which half of the day an hour that could be either is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub enum ClockHalf {
    Am,
    Pm,
}

/// What Clock asks when a typed hour could be in either half of the day: the question, and the
/// two times to choose from as the person reads them ("7:00 AM", "7:00 PM").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockWhich {
    pub question: String,
    pub am: String,
    pub pm: String,
}

/// The reply to `ClockSay`: the alarm or timer it made, or the question to answer first, when
/// nothing was set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockSaidReply {
    pub id: Option<u32>,
    pub which: Option<ClockWhich>,
}

/// The reply to `ClockSetAlarm` and `ClockStartTimer`: the alarm or timer it made or
/// changed. The view with it comes as an event, before or after this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub struct ClockMadeReply {
    pub id: u32,
}

/// A button of the stopwatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub enum ClockPress {
    Start,
    Stop,
    Lap,
    Reset,
}

/// What the host tells Clock's page on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/gen/apps/")]
pub enum ClockEvent {
    /// After every change, whoever made it, and at each full minute.
    Clock(ClockView),
    /// `pikko-app clock --alarm <id>`, with the window open: show this alarm, ready to change.
    OpenAlarm { id: u32 },
}
