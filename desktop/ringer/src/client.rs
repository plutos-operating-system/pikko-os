//! For the programs that show what the ringer keeps and pass on what a person does: the desktop
//! and the lock screen (what rings), and Clock (everything).
//!
//! The ringer may be slow, gone or about to start again. Nothing here waits for it longer than
//! [`ANSWER_WITHIN`], and without it nothing rings. A change is the exception: the ringer writes it
//! down before it answers, and a disk can be slow.

use std::pin::pin;
use std::thread;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender, bounded};
use futures_util::stream::{self, StreamExt};
use pikko_apps_core::clock::keeper::AlarmEdit;
use pikko_apps_core::clock::phrases::Half;
use pikko_apps_core::clock::words;
use pikko_bridge::{Call, RingAnswer, RingKind, RingingView};
use serde::de::DeserializeOwned;
use zbus::{DBusError, connection, fdo};

use crate::service::{SnoozedAlarm, State};

const ANSWER_WITHIN: Duration = Duration::from_secs(2);
const CHANGE_WITHIN: Duration = Duration::from_secs(20);
/// What a page says when the ringer didn't take its answer.
const NOT_TAKEN: &str = "That didn't work. Try again.";
/// What Clock says when there is no ringer, or none that makes a change.
pub const NO_ANSWER: &str = "Alarms aren't working right now.";
/// What a row says whose alarm was changed after it was drawn.
const CHANGED: &str = "That one was changed. Choose “Change” to see it.";
/// What a row says when the ringer took a change and didn't say in time whether it made it.
const LOST: &str = "I can't tell whether that worked. Open Clock to see.";
/// How soon the bus is tried again after it went away, and the longest wait between tries.
const SOON: Duration = Duration::from_millis(500);
const LATE: Duration = Duration::from_secs(30);
/// How often a ringer that is there but doesn't answer is asked, before it counts as gone.
const TRIES: u32 = 5;

#[zbus::proxy(
    interface = "org.pikkoos.Ringer1",
    default_service = "org.pikkoos.Ringer1",
    default_path = "/org/pikkoos/Ringer1"
)]
pub trait Ringer {
    fn state(&self) -> zbus::Result<String>;
    fn say(&self, said: &str) -> zbus::Result<u32>;
    fn say_in(&self, said: &str, half: &str) -> zbus::Result<u32>;
    fn set_alarm(&self, edit: &str) -> zbus::Result<u32>;
    fn switch_alarm(&self, id: u32, on: bool) -> zbus::Result<()>;
    fn delete_alarm(&self, id: u32) -> zbus::Result<()>;
    fn start_timer(&self, seconds: u32, name: &str) -> zbus::Result<u32>;
    fn pause_timer(&self, id: u32) -> zbus::Result<()>;
    fn resume_timer(&self, id: u32) -> zbus::Result<()>;
    fn stop_timer(&self, id: u32) -> zbus::Result<()>;
    fn put_back(&self, id: u32) -> zbus::Result<()>;
    fn hear(&self) -> zbus::Result<()>;
    fn name(&self, ring: u32) -> zbus::Result<String>;
    fn answer(&self, ring: u32, how: &str) -> zbus::Result<()>;
    fn dismiss(&self, missed: &[u32]) -> zbus::Result<()>;
    fn keep_awake(&self, on_battery: bool) -> zbus::Result<bool>;
    fn set_machine(&self, h12: bool, battery_sleeps: bool, lid_sleeps: bool) -> zbus::Result<()>;
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}

async fn ringer(within: Duration) -> zbus::Result<RingerProxy<'static>> {
    let conn = connection::Builder::session()
        .method_timeout(within)
        .build()
        .await?;
    RingerProxy::new(&conn).await
}

/// Passes on what a page answered: Stop, Snooze, Add a minute or OK. The error is in words for
/// that page; `who` is for the log.
pub async fn take(who: &str, call: Call) -> Result<(), &'static str> {
    let taken = match call {
        Call::RingerAnswer { id, answer: how } => answer(id, how).await,
        Call::RingerDismiss { ids } => dismiss(&ids).await,
        _ => return Err(NOT_TAKEN),
    };
    taken.map_err(|e| {
        eprintln!("{who}: the ringer didn't take an answer: {e}");
        NOT_TAKEN
    })
}

/// Stop, Snooze or Add a minute. To stop one that has stopped already is no error.
async fn answer(ring: u32, answer: RingAnswer) -> zbus::Result<()> {
    let how = match answer {
        RingAnswer::Stop => "stop",
        RingAnswer::Snooze => "snooze",
        RingAnswer::AddMinute => "add_minute",
    };
    ringer(CHANGE_WITHIN).await?.answer(ring, how).await
}

/// OK on the quiet card, for the ones it showed.
async fn dismiss(missed: &[u32]) -> zbus::Result<()> {
    ringer(CHANGE_WITHIN).await?.dismiss(missed).await
}

/// The name of what rings, empty if it has none; `None` without an answer. Not for the lock screen.
pub async fn name(ring: u32) -> Option<String> {
    ringer(ANSWER_WITHIN).await.ok()?.name(ring).await.ok()
}

/// Whether the computer should stay awake; `None` without an answer.
pub async fn keep_awake(on_battery: bool) -> Option<bool> {
    let ringer = ringer(ANSWER_WITHIN).await.ok()?;
    ringer.keep_awake(on_battery).await.ok()
}

pub async fn set_machine(h12: bool, battery_sleeps: bool, lid_sleeps: bool) -> zbus::Result<()> {
    ringer(CHANGE_WITHIN)
        .await?
        .set_machine(h12, battery_sleeps, lid_sleeps)
        .await
}

/// A change that was asked for in Clock. The error is in words for the person: the ringer's own
/// when it refused, else that there is none.
async fn change<T>(
    what: impl AsyncFnOnce(RingerProxy<'static>) -> zbus::Result<T>,
) -> Result<T, String> {
    let done = match ringer(CHANGE_WITHIN).await {
        Ok(ringer) => what(ringer).await,
        Err(e) => Err(e),
    };
    done.map_err(words_of)
}

/// The ringer's own words when it refused, else that there is no ringer that makes a change. It
/// refuses with `Failed` or `InvalidArgs`, which zbus gives back as its `fdo` errors.
fn words_of(e: zbus::Error) -> String {
    if let zbus::Error::FDO(refused) = &e
        && let fdo::Error::Failed(words) | fdo::Error::InvalidArgs(words) = refused.as_ref()
    {
        return words.clone();
    }
    eprintln!("the ringer didn't make a change: {e}");
    NO_ANSWER.to_owned()
}

/// Does what a typed sentence asks for; the id of the new alarm or timer.
pub async fn say(said: &str) -> Result<u32, String> {
    change(async |r| r.say(said).await).await
}

/// The same, with the half of the day the person chose when they were asked "Morning or evening?"
/// or about noon.
pub async fn say_in(said: &str, half: Half) -> Result<u32, String> {
    let half = match half {
        Half::Am => "am",
        Half::Pm => "pm",
    };
    change(async |r| r.say_in(said, half).await).await
}

/// Makes an alarm, or changes one; its id.
pub async fn set_alarm(edit: &AlarmEdit) -> Result<u32, String> {
    let edit = serde_json::to_string(edit).map_err(|e| e.to_string())?;
    change(async |r| r.set_alarm(&edit).await).await
}

pub async fn switch_alarm(id: u32, on: bool) -> Result<(), String> {
    change(async |r| r.switch_alarm(id, on).await).await
}

pub async fn delete_alarm(id: u32) -> Result<(), String> {
    change(async |r| r.delete_alarm(id).await).await
}

/// Starts a timer; its id.
pub async fn start_timer(seconds: u32, name: &str) -> Result<u32, String> {
    change(async |r| r.start_timer(seconds, name).await).await
}

pub async fn pause_timer(id: u32) -> Result<(), String> {
    change(async |r| r.pause_timer(id).await).await
}

pub async fn resume_timer(id: u32) -> Result<(), String> {
    change(async |r| r.resume_timer(id).await).await
}

pub async fn stop_timer(id: u32) -> Result<(), String> {
    change(async |r| r.stop_timer(id).await).await
}

/// What has become of the alarm or timer that a row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Same,
    /// Its number is another one's now, or it has another time.
    Changed,
    Gone,
}

/// What has become of the one a row shows as `title` ("7:00", "10 minute timer"). A row can be
/// old: numbers begin again when the ringer had to set its file aside, and times change in Clock.
pub async fn look(kind: RingKind, id: u32, title: &str) -> Result<Row, String> {
    let ringer = ringer(CHANGE_WITHIN).await.map_err(no_answer)?;
    let state: State = question(&ringer, "State").await?;
    Ok(row_now(&state, kind, id, title))
}

/// "Turn off" on a row, as the assistant does it: an alarm that rings or is snoozed is only
/// stopped, so its next days still count, and one that waits for its time is switched off. A timer
/// is stopped. The answer is "off", "stopped", or "gone" when there is no such one any more.
pub async fn turn_off(kind: RingKind, id: u32, title: &str) -> Result<&'static str, String> {
    let ringer = ringer(CHANGE_WITHIN).await.map_err(no_answer)?;
    let state: State = question(&ringer, "State").await?;
    match row_now(&state, kind, id, title) {
        Row::Gone => return Ok("gone"),
        Row::Changed => return Err(CHANGED.to_owned()),
        Row::Same => {}
    }
    if kind == RingKind::Timer {
        ringer.stop_timer(id).await.map_err(sent)?;
        return Ok("stopped");
    }
    // By its number: another alarm can ring at the same time.
    let rings: RingingView = question(&ringer, "Ringing").await?;
    if let Some(ring) = rings.rings.iter().find(|r| r.alarm == Some(id)) {
        ringer.answer(ring.id, "stop").await.map_err(sent)?;
        return Ok("stopped");
    }
    let snoozed: Vec<SnoozedAlarm> = question(&ringer, "Snoozed").await?;
    if snoozed.iter().any(|a| a.id == id) {
        let stopped: zbus::Result<()> = ringer.inner().call("StopSnooze", &(id,)).await;
        stopped.map_err(sent)?;
        return Ok("stopped");
    }
    ringer.switch_alarm(id, false).await.map_err(sent)?;
    Ok("off")
}

/// What has become of the one a row shows. An alarm is known by its time, whichever way the clock
/// shows times now: "7:00", or "7:00 AM".
fn row_now(state: &State, kind: RingKind, id: u32, title: &str) -> Row {
    let same = match kind {
        RingKind::Alarm => match state.alarms.iter().find(|a| a.id == id) {
            Some(a) => [false, true]
                .into_iter()
                .any(|h12| words::time(a.hour, a.minute, h12) == title),
            None => return Row::Gone,
        },
        RingKind::Timer => match state.timers.iter().find(|t| t.id == id) {
            Some(t) => t.label == title,
            None => return Row::Gone,
        },
    };
    if same { Row::Same } else { Row::Changed }
}

/// A question, answered in JSON. Without an answer nothing has changed.
async fn question<T: DeserializeOwned>(
    ringer: &RingerProxy<'_>,
    method: &str,
) -> Result<T, String> {
    let said: String = ringer.inner().call(method, &()).await.map_err(no_answer)?;
    serde_json::from_str(&said).map_err(|e| {
        eprintln!("the ringer's answer to {method} can't be read: {e}");
        NO_ANSWER.to_owned()
    })
}

fn no_answer(e: zbus::Error) -> String {
    eprintln!("the ringer didn't answer: {e}");
    NO_ANSWER.to_owned()
}

/// The name and the words of an error that came as the answer; `None` when no answer came. zbus
/// gives one that the D-Bus specification names (`Failed`, `InvalidArgs`, `NoReply`, …) as an
/// `fdo::Error`, with empty words when it had none, and any other as it came.
fn answered(e: &zbus::Error) -> Option<(String, Option<String>)> {
    match e {
        zbus::Error::MethodError(name, words, _) => Some((name.to_string(), words.clone())),
        zbus::Error::FDO(e) => {
            let words = e.description().filter(|words| !words.is_empty());
            Some((e.name().to_string(), words.map(str::to_owned)))
        }
        _ => None,
    }
}

/// The words for a change that was sent: the ringer's own when it refused. When no answer came,
/// it may have happened.
fn sent(e: zbus::Error) -> String {
    let answer = answered(&e);
    if let Some((name, Some(words))) = &answer
        && matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.Failed" | "org.freedesktop.DBus.Error.InvalidArgs"
        )
    {
        return words.clone();
    }
    eprintln!("the ringer didn't make a change: {e}");
    match answer {
        Some((name, _)) => match name.as_str() {
            "org.freedesktop.DBus.Error.NoReply"
            | "org.freedesktop.DBus.Error.Disconnected"
            | "org.freedesktop.DBus.Error.Timeout"
            | "org.freedesktop.DBus.Error.TimedOut" => LOST.to_owned(),
            // There is none, it can't be started, or it is an older one: nothing happened.
            _ => NO_ANSWER.to_owned(),
        },
        // It was sent, and no answer came in time.
        None => LOST.to_owned(),
    }
}

/// Undo, for the alarm or timer that was deleted last.
pub async fn put_back(id: u32) -> Result<(), String> {
    change(async |r| r.put_back(id).await).await
}

/// Plays the chime once.
pub async fn hear() -> Result<(), String> {
    change(async |r| r.hear().await).await
}

/// What can be followed.
pub trait Said: DeserializeOwned {
    /// The ringer's method that says it, as JSON.
    const METHOD: &'static str;
}

/// What rings, without names.
impl Said for RingingView {
    const METHOD: &'static str = "Ringing";
}

/// Everything, for Clock.
impl Said for State {
    const METHOD: &'static str = "State";
}

/// What the ringer says, on a thread of its own: now and after each change, for as long as `tell`
/// returns true. When the ringer is gone nothing rings; while it is only slow, what it said last
/// stays. `who` is for the log.
///
/// Nobody else should ask the ringer for the same: there is one question at a time here, so an
/// older answer never comes after a newer one.
pub fn follow<T: Said>(
    who: &'static str,
    tell: impl Fn(Told<T>) -> bool + Send + 'static,
) -> Again {
    // One question answers everybody who asked before it.
    let (ask, asked) = bounded(1);
    let run = move || {
        let mut wait = SOON;
        loop {
            let began = Instant::now();
            match zbus::block_on(watch(&tell, asked.clone())) {
                Ok(()) => return,
                Err(e) => eprintln!("{who}: can't hear the ringer: {e}"),
            }
            if !tell(Told::Gone) {
                return;
            }
            if began.elapsed() > LATE {
                wait = SOON;
            }
            pause(wait, &asked);
            wait = (wait * 2).min(LATE);
        }
    };
    let thread = thread::Builder::new()
        .name("ringer-watch".to_owned())
        .spawn(run);
    Again {
        ask,
        thread: match thread {
            Ok(handle) => Some(handle.thread().clone()),
            Err(e) => {
                eprintln!("{who}: can't follow the ringer: {e}");
                None
            }
        },
    }
}

/// Waits before the bus is tried again, unless somebody asks in the meantime. The next try begins
/// with that question, so it is taken here.
fn pause(wait: Duration, asked: &Receiver<()>) {
    let until = Instant::now() + wait;
    while asked.try_recv().is_err()
        && let Some(left) = until.checked_duration_since(Instant::now())
    {
        thread::park_timeout(left);
    }
}

/// For who follows the ringer and wants to hear it again before something changes: its sentences
/// grow old by themselves ("Next alarm in 9 hours 12 minutes"). Dropping it ends nothing.
pub struct Again {
    ask: Sender<()>,
    thread: Option<thread::Thread>,
}

impl Again {
    /// Returns at once; what the ringer says is told as ever. Like any question, it also starts a
    /// ringer that isn't running.
    pub fn ask(&self) {
        // When it is full, a question is on its way already.
        let _ = self.ask.try_send(());
        if let Some(thread) = &self.thread {
            thread.unpark();
        }
    }
}

/// What [`follow`] tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told<T> {
    /// The ringer has (again) begun to answer. It doesn't know about this computer yet
    /// ([`set_machine`]).
    Here,
    Says(T),
    Gone,
}

/// Why [`watch`] goes on.
enum News {
    /// There is something new to hear, or somebody wants to hear it again.
    Ask,
    /// The ringer left. Asking would start it again, which is the session's job.
    Left,
    /// The bus is gone, and nothing will be heard on it any more.
    NoBus,
}

/// Until nobody listens any more. An error when the bus goes away.
async fn watch<T: Said>(tell: &impl Fn(Told<T>) -> bool, asked: Receiver<()>) -> zbus::Result<()> {
    let ringer = ringer(ANSWER_WITHIN).await?;
    let changed = ringer.receive_changed().await?.map(|_| News::Ask);
    let owner = ringer.inner().receive_owner_changed().await?;
    let owner = owner.map(|o| if o.is_some() { News::Ask } else { News::Left });
    // It ends with the bus, whoever may still ask.
    let bus = stream::select(changed, owner).chain(stream::iter([News::NoBus]));
    let mut news = pin!(stream::select(bus, asked.map(|()| News::Ask)));
    let mut here = false;
    loop {
        let view = ask(&ringer).await?;
        if view.is_some() && !here && !tell(Told::Here) {
            return Ok(());
        }
        here = view.is_some();
        if !tell(view.map_or(Told::Gone, Told::Says)) {
            return Ok(());
        }
        loop {
            match news.next().await {
                Some(News::Ask) => break,
                Some(News::Left) => {
                    here = false;
                    if !tell(Told::Gone) {
                        return Ok(());
                    }
                }
                Some(News::NoBus) | None => {
                    return Err(zbus::Error::Failure("the bus is gone".to_owned()));
                }
            }
        }
    }
}

/// What it says now, or `None` when there is no ringer. The first call also starts one that isn't
/// running. On a computer that has just started or woken it may take its time, so one that is
/// there is asked again: the next change may be a long way off.
async fn ask<T: Said>(ringer: &RingerProxy<'_>) -> zbus::Result<Option<T>> {
    let (bus, name) = (ringer.inner().connection(), ringer.inner().destination());
    let mut tries = 0;
    loop {
        let said: zbus::Result<String> = ringer.inner().call(T::METHOD, &()).await;
        let e = match said {
            Ok(said) => return Ok(serde_json::from_str(&said).ok()),
            Err(e) => e,
        };
        let there = fdo::DBusProxy::new(bus).await?;
        if !there.name_has_owner(name.clone()).await? {
            return Ok(None);
        }
        tries += 1;
        if tries == TRIES {
            return Err(e);
        }
        // Nothing else runs on this thread.
        thread::sleep(SOON);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::message::Message;

    /// What comes back from the bus when the ringer refused, or answered with something else.
    fn reply(name: &str, words: &str) -> zbus::Error {
        let call = Message::method_call("/org/pikkoos/Ringer1", "PauseTimer")
            .build(&())
            .expect("a call");
        let reply = Message::error(&call.header(), name).build(&(words,));
        zbus::Error::from(reply.expect("a reply"))
    }

    #[test]
    fn a_refusal_is_said_in_the_ringers_own_words() {
        let gone = "That one isn't there any more.";
        let failed = reply("org.freedesktop.DBus.Error.Failed", gone);
        assert_eq!(words_of(failed), gone);
        let unclear = reply(
            "org.freedesktop.DBus.Error.InvalidArgs",
            "I didn't get that.",
        );
        assert_eq!(words_of(unclear), "I didn't get that.");
        // No ringer, one that doesn't answer, or an answer that isn't a refusal.
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.NoReply",
            "org.freedesktop.DBus.Error.UnknownMethod",
            "org.pikkoos.Ringer1.Error.Other",
        ] {
            assert_eq!(words_of(reply(name, "details")), NO_ANSWER, "{name}");
        }
        let no_bus = zbus::Error::InputOutput(std::io::Error::other("no bus").into());
        assert_eq!(words_of(no_bus), NO_ANSWER);
    }

    #[test]
    fn a_question_ends_the_wait_and_nothing_else_does() {
        let (ask, asked) = bounded(1);
        let again = Again {
            ask,
            thread: Some(thread::current()),
        };
        // A wake-up that is left over from something else isn't a question.
        thread::current().unpark();
        let began = Instant::now();
        pause(Duration::from_millis(50), &asked);
        assert!(began.elapsed() >= Duration::from_millis(50));
        // Asked before the wait began, twice: one answer is enough for both.
        again.ask();
        again.ask();
        pause(Duration::from_secs(60), &asked);
        assert!(
            asked.is_empty(),
            "or a bus that is gone would be tried without a pause"
        );
        // Asked while it waits.
        let asker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            again.ask();
        });
        pause(Duration::from_secs(60), &asked);
        asker.join().expect("it asked");
        assert!(began.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn a_row_is_known_by_its_number_its_kind_and_its_time() {
        let state = include_str!("../../../core/pikko-agent/tests/data/ringer/state.json");
        let state: State = serde_json::from_str(state).expect("a state");
        let now = |kind, id, title| row_now(&state, kind, id, title);
        assert_eq!(now(RingKind::Alarm, 3, "7:00"), Row::Same);
        // The clock was switched to 12 hours since.
        assert_eq!(now(RingKind::Alarm, 3, "7:00 AM"), Row::Same);
        assert_eq!(now(RingKind::Alarm, 5, "9:30 AM"), Row::Same);
        assert_eq!(now(RingKind::Alarm, 3, "7:00 PM"), Row::Changed);
        assert_eq!(now(RingKind::Alarm, 5, "7:00"), Row::Changed);
        assert_eq!(now(RingKind::Timer, 6, "10 minute timer"), Row::Same);
        assert_eq!(now(RingKind::Timer, 6, "5 minute timer"), Row::Changed);
        assert_eq!(now(RingKind::Timer, 3, "7:00"), Row::Gone);
        assert_eq!(now(RingKind::Alarm, 6, "10 minute timer"), Row::Gone);
        assert_eq!(now(RingKind::Alarm, 99, "7:00"), Row::Gone);
    }

    #[test]
    fn a_change_without_an_answer_may_have_happened() {
        let call = zbus::Message::method_call("/org/pikkoos/Ringer1", "SwitchAlarm")
            .build(&(3u32, false))
            .expect("a call");
        // An answer that is an error, as zbus gives it.
        let refused = |name: &str, words: &str| {
            let reply = zbus::Message::error(&call.header(), name)
                .build(&(words,))
                .expect("an answer");
            zbus::Error::from(reply)
        };
        let failed = refused("org.freedesktop.DBus.Error.Failed", "That time has passed.");
        assert!(matches!(failed, zbus::Error::FDO(_)), "{failed:?}");
        assert_eq!(sent(failed), "That time has passed.");
        let gone = refused(
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "not activatable",
        );
        assert_eq!(sent(gone), NO_ANSWER);
        let slow = refused("org.freedesktop.DBus.Error.NoReply", "no reply");
        assert_eq!(sent(slow), LOST);
        let empty = refused("org.freedesktop.DBus.Error.Failed", "");
        assert_eq!(sent(empty), NO_ANSWER);
        let other = refused("org.freedesktop.systemd1.NoSuchUnit", "no such unit");
        assert!(matches!(other, zbus::Error::MethodError(..)), "{other:?}");
        assert_eq!(sent(other), NO_ANSWER);
        let late = std::io::Error::from(std::io::ErrorKind::TimedOut);
        assert_eq!(sent(zbus::Error::InputOutput(late.into())), LOST);
    }
}
