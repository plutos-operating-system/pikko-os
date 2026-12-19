//! Alarms and timers, for the assistant. `pikko-ringer` keeps and rings them; this asks it.
//!
//! The name a person gave an alarm is read for two things only: to show it at this computer, and to
//! find the alarm somebody names. It is in no words, no summary and no event from here, so it can't
//! get to a model, the history, a phone or the lock screen.

#[cfg(target_os = "linux")]
mod bus;
pub mod gate;
mod memory;
mod patient;
mod which;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, MutexGuard};

#[cfg(target_os = "linux")]
pub use bus::SessionRinger;
pub use memory::in_a_request;

use crate::ipc::{ClockKind, ClockRow};
use crate::tool::ToolCall;
use gate::Asked;
use memory::Memory;

const NOTHING_RINGS: &str = "Nothing is ringing right now.";
const NO_ALARM: &str = "No alarm is on.";
const NO_TIMER: &str = "No timer is running.";
const NOT_THERE: &str = "That one isn't there any more.";
const ONLY_TEN: &str = "Snooze is always 10 minutes. Say “snooze” for that.";
const NOT_A_TIMER: &str = "That's a timer, so it can't be snoozed. Say “stop” to end it.";
const WHICH_ONE: &str = "Which one?";
const IS_SET: &str = "That's set. Open Clock to see it.";
const SET_OR_NOT: &str = "I can't tell whether that was set. Open Clock to see.";

/// The most rows in one answer. Clock shows them all.
const MAX_ROWS: usize = 12;

// ------------------------------------------------------------- the ringer

/// Why the ringer didn't do it, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RingerError {
    /// There is none, or it doesn't answer. Nothing was changed.
    #[error("Alarms aren't working right now.")]
    NotThere,
    /// It was told to change something, and didn't say whether it did.
    #[error("I can't tell whether that worked. Open Clock to see.")]
    Lost,
    /// The sentence isn't about an alarm or a timer. The ringer's words.
    #[error("{0}")]
    NotUnderstood(String),
    /// It won't. The ringer's words.
    #[error("{0}")]
    Refused(String),
}

/// What the assistant needs of `org.pikkoos.Ringer1`.
#[async_trait]
pub trait Ringer: Send + Sync {
    /// What a sentence would set. Nothing is set by this.
    async fn read(&self, said: &str) -> Result<Reading, RingerError>;
    /// Sets what a sentence asks for; its number.
    async fn say(&self, said: &str) -> Result<u32, RingerError>;
    async fn state(&self) -> Result<State, RingerError>;
    /// The names people gave, by number.
    async fn names(&self) -> Result<HashMap<u32, String>, RingerError>;
    async fn ringing(&self) -> Result<Vec<Ring>, RingerError>;
    async fn snoozed(&self) -> Result<Vec<Snoozed>, RingerError>;
    /// Stop, for a ring.
    async fn stop(&self, ring: u32) -> Result<(), RingerError>;
    async fn snooze(&self, ring: u32) -> Result<(), RingerError>;
    /// Stop, for an alarm that is snoozed.
    async fn stop_snooze(&self, alarm: u32) -> Result<(), RingerError>;
    async fn switch_off(&self, alarm: u32) -> Result<(), RingerError>;
    async fn stop_timer(&self, timer: u32) -> Result<(), RingerError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Reading {
    /// Else a timer.
    pub alarm: bool,
    /// "7:00", or "10 minute timer".
    pub title: String,
    /// "Weekdays"; empty for a timer.
    pub when: String,
}

/// What is set. The ringer also says the names; they are left out here, see [`Ringer::names`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct State {
    pub sentence: Sentence,
    pub alarms: Vec<AlarmState>,
    pub timers: Vec<TimerState>,
}

/// "Next alarm in 9 hours 12 minutes."
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Sentence {
    pub text: String,
    /// The computer may be asleep when it is time, for an alarm or a timer.
    pub warn: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AlarmState {
    pub id: u32,
    pub hour: u8,
    pub minute: u8,
    /// "7:00", or "7:00 AM".
    pub time: String,
    /// "Weekdays", or "Snoozed until 7:10".
    pub when: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TimerState {
    pub id: u32,
    /// "10 minute timer".
    pub label: String,
    /// "Ready at 15:20", or "Paused".
    pub when: String,
    pub length_s: u32,
}

/// Something that rings now.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ring {
    /// Its own number, not the one of the alarm.
    pub id: u32,
    pub kind: ClockKind,
    /// An alarm's own time.
    pub time: String,
    /// "Alarm", or "10 minute timer".
    pub label: String,
    /// The number of the alarm that rings. Two alarms can have the same time.
    #[serde(default)]
    pub alarm: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Snoozed {
    pub id: u32,
    pub title: String,
    /// "Snoozed until 7:10".
    pub when: String,
}

impl State {
    /// Alarms by the time of the day, then timers. Without names.
    fn rows(&self) -> impl Iterator<Item = ClockRow> {
        let alarms = self.alarms.iter().map(|a| ClockRow {
            id: a.id,
            kind: ClockKind::Alarm,
            title: a.time.clone(),
            when: a.when.clone(),
            on: a.on,
            name: None,
        });
        alarms.chain(self.timers.iter().map(|t| ClockRow {
            id: t.id,
            kind: ClockKind::Timer,
            title: t.label.clone(),
            when: t.when.clone(),
            on: true,
            name: None,
        }))
    }
}

impl Ring {
    fn title(&self) -> &str {
        match self.kind {
            ClockKind::Alarm => &self.time,
            ClockKind::Timer => &self.label,
        }
    }
}

// --------------------------------------------------------------- answers

/// One alarm or timer, as a person saw it. With its title, because numbers begin again when the
/// ringer had to set its file aside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct One {
    pub kind: ClockKind,
    pub id: u32,
    pub title: String,
}

impl One {
    pub fn of(row: &ClockRow) -> One {
        One {
            kind: row.kind,
            id: row.id,
            title: row.title.clone(),
        }
    }

    /// "the 7:00 alarm", "the 10 minute timer".
    pub fn called(&self) -> String {
        called(self.kind, &self.title)
    }
}

/// What `clock.turn_off` is given. `stop_only`: an alarm that neither rings nor is snoozed is left
/// as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOff {
    #[serde(flatten)]
    pub one: One,
    #[serde(default, skip_serializing_if = "is_false")]
    pub stop_only: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn called(kind: ClockKind, title: &str) -> String {
    match kind {
        ClockKind::Alarm => format!("the {title} alarm"),
        ClockKind::Timer => format!("the {title}"),
    }
}

/// "the 7:00 alarm and the 10 minute timer".
fn all_called(noises: &[Noise]) -> String {
    let all: Vec<String> = noises.iter().map(Noise::called).collect();
    match all.as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}

/// What "stop" is about.
enum Noise {
    Ring(Ring),
    /// It will ring again.
    Snoozed(Snoozed),
}

impl Noise {
    fn called(&self) -> String {
        match self {
            Noise::Ring(r) => called(r.kind, r.title()),
            Noise::Snoozed(a) => called(ClockKind::Alarm, &a.title),
        }
    }
}

/// What a `clock.*` tool answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// Without names.
    pub rows: Vec<ClockRow>,
    /// What to say with the rows, or without any.
    pub say: String,
}

impl Answer {
    fn only(say: impl Into<String>) -> Answer {
        Answer {
            rows: Vec::new(),
            say: say.into(),
        }
    }

    /// The answer in a tool's result. `None` when it had no rows.
    pub fn of(result: Option<&Value>) -> Option<Answer> {
        Answer::deserialize(result?).ok()
    }

    /// All of it in words, for a client that can't show rows: "7:00, Weekdays. Next alarm in 9
    /// hours."
    pub fn words(&self) -> String {
        let rows = self.rows.iter().map(|r| match (r.kind, r.on) {
            (ClockKind::Alarm, true) => format!("{}, {}.", r.title, r.when),
            (ClockKind::Alarm, false) => format!("{}, off.", r.title),
            (ClockKind::Timer, _) => format!("{}. {}.", r.title, r.when),
        });
        let say = Some(self.say.clone()).filter(|s| !s.is_empty());
        rows.chain(say).collect::<Vec<_>>().join(" ")
    }
}

// ------------------------------------------------------------- the clock

/// What to do about a sentence.
pub enum Next<'a> {
    /// One of the `clock.*` tools. The guard goes when that is done: "cancel it" has to wait for
    /// the "set a timer" before it.
    Run(ToolCall, MutexGuard<'a, ()>),
    /// There is only something to say.
    Say(String),
    /// It is for somebody else after all. With the ringer's words, if it had any: what to say when
    /// nobody else understands it either.
    GoOn(Option<String>),
}

enum Step {
    Run(&'static str, Value),
    Say(&'static str),
    GoOn,
}

pub struct Clock {
    ringer: Arc<dyn Ringer>,
    memory: Memory,
    in_turn: Mutex<()>,
}

impl Clock {
    pub fn new(ringer: Arc<dyn Ringer>) -> Arc<Clock> {
        Arc::new(Clock {
            ringer: Arc::new(patient::Patient(ringer)),
            memory: Memory::default(),
            in_turn: Mutex::new(()),
        })
    }

    /// Runs what a person asks for, whatever it is. After it, "it" is what this one set.
    pub async fn request<F: Future>(&self, locked: bool, run: F) -> F::Output {
        self.memory.request(locked, run).await
    }

    /// What to do about `said`, which [`gate::asked`] took for Clock. While the screen is `locked`
    /// nothing is listed, and nothing that was set before is switched off.
    pub async fn next(&self, asked: Asked, said: &str, locked: bool) -> Next<'_> {
        // The one before waits for the ringer too, so this wait counts. Without the turn, all the
        // time is gone, and the ringer counts as not there.
        let turn = async { Ok::<_, RingerError>(self.in_turn.lock().await) };
        let in_turn = patient::waits(false, turn).await;
        match (self.step(asked, said, locked).await, in_turn) {
            (Ok(Step::Run(tool, args)), Ok(in_turn)) => {
                let tool = tool.to_owned();
                Next::Run(ToolCall { tool, args }, in_turn)
            }
            (Ok(Step::Run(..)), Err(e)) => Next::Say(e.to_string()),
            (Ok(Step::Say(words)), _) => Next::Say(words.to_owned()),
            (Ok(Step::GoOn), _) => Next::GoOn(None),
            (Err(RingerError::NotUnderstood(words)), _) => Next::GoOn(Some(words)),
            (Err(e), _) => Next::Say(e.to_string()),
        }
    }

    async fn step(&self, asked: Asked, said: &str, locked: bool) -> Result<Step, RingerError> {
        let stop = |what: Option<ClockKind>| match what {
            Some(what) => Step::Run("clock.stop", json!({ "what": what })),
            None => Step::Run("clock.stop", json!({})),
        };
        let off = |one: &One, stop_only: bool| {
            let args = TurnOff {
                one: one.clone(),
                stop_only,
            };
            Step::Run("clock.turn_off", json!(args))
        };
        // "Which one?", about exactly these.
        let these = |these: Vec<One>| Step::Run("clock.list", json!({ "these": these }));
        Ok(match asked {
            Asked::Set => {
                self.ringer.read(said).await?;
                Step::Run("clock.set", json!({ "sentence": said }))
            }
            Asked::Stop | Asked::StopIt | Asked::CancelIt => {
                // Without a ringer nothing rings, and this is about something else.
                let rings = !self.ringer.ringing().await.unwrap_or_default().is_empty();
                if rings && asked != Asked::CancelIt {
                    return Ok(stop(None));
                }
                let it = match asked {
                    Asked::Stop => Vec::new(),
                    _ => self.just_set().await?,
                };
                match it.as_slice() {
                    [] if rings => stop(None),
                    [] => Step::GoOn,
                    [one] => off(one, false),
                    [_, ..] => these(it),
                }
            }
            Asked::End {
                what,
                off: turn_off,
            } => {
                let rings = self.ringer.ringing().await?;
                // People also call a timer that rings an alarm.
                let rings_so = match what {
                    ClockKind::Alarm => {
                        !rings.is_empty() || !self.ringer.snoozed().await?.is_empty()
                    }
                    ClockKind::Timer => rings.iter().any(|r| r.kind == what),
                };
                if rings_so {
                    return Ok(stop(Some(what)));
                }
                // "Stop the alarm" is about one that rings, never about one that waits for its day.
                if what == ClockKind::Alarm && !turn_off {
                    return Ok(Step::Say(NOTHING_RINGS));
                }
                let mut on = self.just_set().await?;
                on.retain(|one| one.kind == what);
                if on.is_empty() && !locked {
                    let state = self.ringer.state().await?;
                    let all = state.rows().filter(|r| r.kind == what && r.on);
                    on = all.map(|r| One::of(&r)).collect();
                }
                match (on.as_slice(), what) {
                    ([one], _) => off(one, false),
                    ([_, ..], _) => these(on),
                    ([], _) if !rings.is_empty() => stop(None),
                    ([], _) if locked => Step::GoOn,
                    ([], ClockKind::Alarm) => Step::Say(NO_ALARM),
                    ([], ClockKind::Timer) => Step::Say(NO_TIMER),
                }
            }
            Asked::Named { .. } | Asked::List(_) if locked => Step::GoOn,
            Asked::Named {
                what,
                which: said,
                off: turn_off,
            } => {
                let mut found = self.find(what, &said).await?;
                if found.is_empty() {
                    // None is called that: perhaps it means something else.
                    return Ok(Step::GoOn);
                }
                // As for "stop the alarm": only one that rings or is snoozed.
                let stop_only = what == ClockKind::Alarm && !turn_off;
                if stop_only {
                    let noisy = self.noisy().await?;
                    found.retain(|r| noisy.contains(&r.id));
                }
                match found.as_slice() {
                    [] => Step::Say(NOTHING_RINGS),
                    [one] => off(&One::of(one), stop_only),
                    _ => these(found.iter().map(One::of).collect()),
                }
            }
            Asked::List(Some(what)) => Step::Run("clock.list", json!({ "what": what })),
            Asked::List(None) => Step::Run("clock.list", json!({})),
            Asked::Snooze { usual } => {
                let rings = self.ringer.ringing().await?;
                if rings.is_empty() {
                    Step::Say(NOTHING_RINGS)
                } else if !rings.iter().any(|r| r.kind == ClockKind::Alarm) {
                    Step::Say(NOT_A_TIMER)
                } else if usual {
                    Step::Run("clock.snooze", json!({}))
                } else {
                    Step::Say(ONLY_TEN)
                }
            }
        })
    }

    /// The numbers of the alarms that ring now or are snoozed.
    async fn noisy(&self) -> Result<Vec<u32>, RingerError> {
        let rings = self.ringer.ringing().await?;
        let mut noisy: Vec<u32> = rings.iter().filter_map(|r| r.alarm).collect();
        noisy.extend(self.ringer.snoozed().await?.iter().map(|s| s.id));
        Ok(noisy)
    }

    /// What the request before this one set, as far as it is still on.
    async fn just_set(&self) -> Result<Vec<One>, RingerError> {
        let mut it = self.memory.it();
        if !it.is_empty() {
            let state = self.ringer.state().await?;
            let on: Vec<One> = state.rows().filter(|r| r.on).map(|r| One::of(&r)).collect();
            it.retain(|one| on.contains(one));
        }
        Ok(it)
    }

    /// The alarms or timers that `which` can mean: a time, a length, a day or a name.
    pub async fn find(&self, what: ClockKind, which: &str) -> Result<Vec<ClockRow>, RingerError> {
        let state = self.ringer.state().await?;
        let names = self.ringer.names().await.unwrap_or_default();
        Ok(which::meant(&state, &names, what, which))
    }

    /// The same rows with the names people gave. Only for this computer, and not while it is
    /// locked.
    pub async fn named(&self, mut rows: Vec<ClockRow>) -> Vec<ClockRow> {
        let mut names = self.ringer.names().await.unwrap_or_default();
        for row in &mut rows {
            row.name = names.remove(&row.id);
        }
        rows
    }

    // ---------------------------------------------------------- the tools

    pub async fn read(&self, said: &str) -> Result<Reading, RingerError> {
        self.ringer.read(said).await
    }

    pub async fn set(&self, said: &str) -> Result<Answer, RingerError> {
        let id = match self.ringer.say(said).await {
            Err(RingerError::Lost) => return Err(RingerError::Refused(SET_OR_NOT.to_owned())),
            id => id?,
        };
        // It is set now, whatever happens to the question about it.
        let Ok(state) = self.ringer.state().await else {
            return Ok(Answer::only(IS_SET));
        };
        let Some(row) = state.rows().find(|r| r.id == id) else {
            return Ok(Answer::only(IS_SET));
        };
        self.memory.set(One::of(&row));
        let State { sentence, .. } = state;
        Ok(Answer {
            // It is about the next alarm, unless it warns.
            say: if row.kind == ClockKind::Alarm || sentence.warn {
                sentence.text
            } else {
                String::new()
            },
            rows: vec![row],
        })
    }

    /// What rings, the named kind before the other. When nothing does, what is snoozed.
    async fn noises(&self, what: Option<ClockKind>) -> Result<Vec<Noise>, RingerError> {
        let rings = self.ringer.ringing().await?;
        let (its_own, others): (Vec<Ring>, Vec<Ring>) = rings
            .into_iter()
            .partition(|r| what.is_none_or(|what| r.kind == what));
        let rings = if its_own.is_empty() { others } else { its_own };
        let mut noises: Vec<Noise> = rings.into_iter().map(Noise::Ring).collect();
        if noises.is_empty() && what != Some(ClockKind::Timer) {
            let snoozed = self.ringer.snoozed().await?;
            noises.extend(snoozed.into_iter().map(Noise::Snoozed));
        }
        if noises.is_empty() {
            return Err(RingerError::Refused(NOTHING_RINGS.to_owned()));
        }
        Ok(noises)
    }

    /// What [`stop`](Self::stop) would stop: "the 7:00 alarm".
    pub async fn stops(&self, what: Option<ClockKind>) -> Result<String, RingerError> {
        Ok(all_called(&self.noises(what).await?))
    }

    pub async fn stop(&self, what: Option<ClockKind>) -> Result<Answer, RingerError> {
        let noises = self.noises(what).await?;
        for noise in &noises {
            match noise {
                Noise::Ring(r) => self.ringer.stop(r.id).await?,
                Noise::Snoozed(a) => self.ringer.stop_snooze(a.id).await?,
            }
        }
        Ok(Answer::only(format!("Stopped {}.", all_called(&noises))))
    }

    pub async fn snooze(&self) -> Result<Answer, RingerError> {
        let mut alarms = self.ringer.ringing().await?;
        alarms.retain(|r| r.kind == ClockKind::Alarm);
        if alarms.is_empty() {
            return Err(RingerError::Refused(NOTHING_RINGS.to_owned()));
        }
        for a in &alarms {
            self.ringer.snooze(a.id).await?;
        }
        let snoozed = self.ringer.snoozed().await.unwrap_or_default();
        let until = snoozed
            .iter()
            .find(|s| alarms.iter().any(|a| a.alarm == Some(s.id)));
        let until = until.map_or("Snoozed for 10 minutes", |s| s.when.as_str());
        Ok(Answer::only(format!("{until}.")))
    }

    /// Switches an alarm off, or stops a timer. One that rings or is snoozed is only stopped: its
    /// next days still count. `stop_only`: an alarm that does neither is left as it is.
    pub async fn turn_off(&self, one: &One, stop_only: bool) -> Result<Answer, RingerError> {
        let state = self.ringer.state().await?;
        let on = state.rows().find(|r| One::of(r) == *one).map(|r| r.on);
        let stopped = Answer::only(format!("Stopped {}.", one.called()));
        match (on, one.kind) {
            (None, _) => return Err(RingerError::Refused(NOT_THERE.to_owned())),
            (Some(_), ClockKind::Timer) => {
                self.ringer.stop_timer(one.id).await?;
                return Ok(stopped);
            }
            (Some(_), ClockKind::Alarm) => {}
        }
        // By its number: another alarm can ring at the same time.
        let rings = self.ringer.ringing().await?;
        if let Some(ring) = rings.iter().find(|r| r.alarm == Some(one.id)) {
            self.ringer.stop(ring.id).await?;
            return Ok(stopped);
        }
        if self.ringer.snoozed().await?.iter().any(|a| a.id == one.id) {
            self.ringer.stop_snooze(one.id).await?;
            return Ok(stopped);
        }
        if stop_only {
            return Err(RingerError::Refused(NOTHING_RINGS.to_owned()));
        }
        if on == Some(false) {
            let say = format!("The {} alarm is already off.", one.title);
            return Err(RingerError::Refused(say));
        }
        self.ringer.switch_off(one.id).await?;
        let next = self.ringer.state().await.unwrap_or_default().sentence.text;
        let say = format!("The {} alarm is off. {next}", one.title);
        Ok(Answer::only(say.trim_end()))
    }

    /// The alarms and timers, or one kind. With `these`: only those, to ask which one is meant.
    pub async fn list(
        &self,
        what: Option<ClockKind>,
        these: Option<&[One]>,
    ) -> Result<Answer, RingerError> {
        let state = self.ringer.state().await?;
        if let Some(these) = these {
            let rows: Vec<ClockRow> = state
                .rows()
                .filter(|r| these.contains(&One::of(r)))
                .collect();
            if rows.is_empty() {
                return Err(RingerError::Refused(NOT_THERE.to_owned()));
            }
            return Ok(which_one(rows));
        }
        let mut rows: Vec<ClockRow> = state
            .rows()
            .filter(|r| what.is_none_or(|what| r.kind == what))
            .collect();
        let mut say = Vec::new();
        if what != Some(ClockKind::Timer) || state.sentence.warn {
            say.push(state.sentence.text);
        }
        if what != Some(ClockKind::Alarm) && state.timers.is_empty() {
            say.push(NO_TIMER.to_owned());
        }
        rows.sort_by_key(|r| !r.on);
        Ok(at_most(rows, say))
    }
}

/// "Which one?", with the ones that are meant.
pub fn which_one(rows: Vec<ClockRow>) -> Answer {
    at_most(rows, vec![WHICH_ONE.to_owned()])
}

/// At most [`MAX_ROWS`] rows, with what is said about them, and how many more there are.
fn at_most(mut rows: Vec<ClockRow>, mut say: Vec<String>) -> Answer {
    match rows.len().saturating_sub(MAX_ROWS) {
        0 => {}
        1 => say.push("1 more is in Clock.".to_owned()),
        n => say.push(format!("{n} more are in Clock.")),
    }
    rows.truncate(MAX_ROWS);
    let say = say.join(" ");
    Answer { rows, say }
}
