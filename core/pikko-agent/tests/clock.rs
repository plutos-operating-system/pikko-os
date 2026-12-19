//! Alarms and timers through the assistant, with a pretend ringer and a pretend model.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use async_trait::async_trait;
use pikko_agent::clock::{
    AlarmState, Clock, Reading, Ring, Ringer, RingerError, Sentence, Snoozed, State, TimerState,
};
use pikko_agent::ipc::{
    AiPref, ClockKind, ClockRow, JobSchedule, JobSpec, Request, Response, Scope, Tier, Where,
};
use pikko_agent::lock::LockWatch;
use pikko_agent::model::{ChatClient, ModelChooser, ModelError, Msg, Reply, SpendTracker};
use pikko_agent::secrets::MemoryStore;
use pikko_agent::service::Service;
use pikko_agent::tool::{ToolCall, ToolError};
use pikko_agent::tools::media::{self, MediaCmd, MediaControl};
use pikko_agent::undo::FallbackUndo;
use pikko_agent::{Executor, Policy, Registry};
use serde_json::{Value, json};
use uuid::Uuid;

const NOT_WORKING: &str = "Alarms aren't working right now.";
const NOT_UNDERSTOOD: &str =
    "I didn't get that. Try “Wake me at 8 tomorrow” or “10 minutes for rice”.";
const UNLOCK: &str = "I can do that after you unlock.";
const NOTHING_RINGS: &str = "Nothing is ringing right now.";
/// What the pretend model says. A request that gets this answer went on to it.
const MODEL: &str = "(model)";

// ------------------------------------------------------------ pretending

#[derive(Default)]
struct Desk {
    last: u32,
    alarms: Vec<AlarmState>,
    timers: Vec<TimerState>,
    names: HashMap<u32, String>,
    /// With the number of the alarm or timer.
    rings: Vec<(Ring, u32)>,
    snoozed: Vec<Snoozed>,
    /// Every change somebody wanted.
    did: Vec<String>,
}

/// A ringer that understands a few sentences.
#[derive(Default)]
struct PretendRinger {
    desk: Mutex<Desk>,
    gone: AtomicBool,
    /// It makes the next change and is gone before it can say so.
    dies: AtomicBool,
    /// It is gone after the next change.
    leaves: AtomicBool,
    /// How long it takes to set something.
    slow_ms: AtomicU64,
    /// How long it takes to answer a question.
    answers_ms: AtomicU64,
}

enum Means {
    Alarm(u8, &'static str),
    /// In minutes.
    Timer(u32),
}

fn means(said: &str) -> Option<(Means, &'static str)> {
    use Means::{Alarm, Timer};
    Some(match said.to_lowercase().as_str() {
        "wake me at 7" => (Alarm(7, "Tomorrow"), ""),
        "wake me at 7 on saturday" => (Alarm(7, "Saturday"), ""),
        "wake me at 8" => (Alarm(8, "Tomorrow"), ""),
        "wake me at 7 every weekday for dr rao" => (Alarm(7, "Weekdays"), "Dr Rao"),
        "set a timer for 10 minutes" => (Timer(10), ""),
        "set a timer for 5 minutes" => (Timer(5), ""),
        "set a timer for 10 minutes for dr rao" => (Timer(10), "Dr Rao"),
        _ => return None,
    })
}

impl PretendRinger {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap()
    }

    async fn slowly(&self) {
        let slow = self.answers_ms.load(SeqCst);
        if slow > 0 {
            tokio::time::sleep(Duration::from_millis(slow)).await;
        }
    }

    fn here(&self) -> Result<MutexGuard<'_, Desk>, RingerError> {
        if self.gone.load(SeqCst) {
            return Err(RingerError::NotThere);
        }
        Ok(self.desk())
    }

    fn change<T>(&self, what: String, f: impl FnOnce(&mut Desk) -> T) -> Result<T, RingerError> {
        let mut desk = self.here()?;
        desk.did.push(what);
        let done = f(&mut desk);
        if self.dies.swap(false, SeqCst) {
            self.gone.store(true, SeqCst);
            return Err(RingerError::Lost);
        }
        if self.leaves.swap(false, SeqCst) {
            self.gone.store(true, SeqCst);
        }
        Ok(done)
    }

    fn did(&self) -> Vec<String> {
        self.desk().did.clone()
    }

    /// The numbers of what is on.
    fn on(&self) -> Vec<u32> {
        let desk = self.desk();
        let alarms = desk.alarms.iter().filter(|a| a.on).map(|a| a.id);
        alarms.chain(desk.timers.iter().map(|t| t.id)).collect()
    }

    /// The alarm or timer rings now.
    fn ring(&self, id: u32) {
        let mut desk = self.desk();
        let ring = desk.rings.len() as u32 + 100;
        // As the ringer says it: an alarm's ring has the alarm's number.
        let alarm = desk.alarms.iter().find(|a| a.id == id).map(|a| {
            json!({ "id": ring, "kind": "alarm", "time": a.time, "label": "Alarm", "alarm": id })
        });
        let timer = desk.timers.iter().find(|t| t.id == id).map(|t| {
            json!({ "id": ring, "kind": "timer", "time": "15:20", "label": t.label, "alarm": null })
        });
        let said = alarm.or(timer).expect("no such one");
        let ring: Ring = serde_json::from_value(said).expect("a ring");
        desk.rings.push((ring, id));
    }
}

#[async_trait]
impl Ringer for PretendRinger {
    async fn read(&self, said: &str) -> Result<Reading, RingerError> {
        self.slowly().await;
        drop(self.here()?);
        let (means, _) =
            means(said).ok_or_else(|| RingerError::NotUnderstood(NOT_UNDERSTOOD.into()))?;
        let (alarm, title, when) = match means {
            Means::Alarm(hour, when) => (true, format!("{hour}:00"), when.to_owned()),
            Means::Timer(minutes) => (false, format!("{minutes} minute timer"), String::new()),
        };
        Ok(Reading { alarm, title, when })
    }

    async fn say(&self, said: &str) -> Result<u32, RingerError> {
        let slow = self.slow_ms.load(SeqCst);
        if slow > 0 {
            tokio::time::sleep(Duration::from_millis(slow)).await;
        }
        let reading = self.read(said).await?;
        let (means, name) = means(said).expect("it was read");
        self.change(format!("say {said}"), |desk| {
            desk.last += 1;
            let id = desk.last;
            match means {
                Means::Alarm(hour, _) => desk.alarms.push(AlarmState {
                    id,
                    hour,
                    minute: 0,
                    time: reading.title,
                    when: reading.when,
                    on: true,
                }),
                Means::Timer(minutes) => desk.timers.push(TimerState {
                    id,
                    label: reading.title,
                    when: "Ready at 15:20".into(),
                    length_s: minutes * 60,
                }),
            }
            if !name.is_empty() {
                desk.names.insert(id, name.to_owned());
            }
            id
        })
    }

    async fn state(&self) -> Result<State, RingerError> {
        self.slowly().await;
        let desk = self.here()?;
        let text = if desk.alarms.iter().any(|a| a.on) {
            "Next alarm in 9 hours."
        } else {
            "No alarm is on."
        };
        Ok(State {
            sentence: Sentence {
                text: text.into(),
                warn: false,
            },
            alarms: desk.alarms.clone(),
            timers: desk.timers.clone(),
        })
    }

    async fn names(&self) -> Result<HashMap<u32, String>, RingerError> {
        Ok(self.here()?.names.clone())
    }

    async fn ringing(&self) -> Result<Vec<Ring>, RingerError> {
        self.slowly().await;
        Ok(self.here()?.rings.iter().map(|(r, _)| r.clone()).collect())
    }

    async fn snoozed(&self) -> Result<Vec<Snoozed>, RingerError> {
        self.slowly().await;
        Ok(self.here()?.snoozed.clone())
    }

    async fn stop(&self, ring: u32) -> Result<(), RingerError> {
        self.change(format!("stop {ring}"), |desk| {
            let over: Vec<u32> = desk.rings.iter().map(|(_, id)| *id).collect();
            desk.rings.retain(|(r, _)| r.id != ring);
            let rings: Vec<u32> = desk.rings.iter().map(|(_, id)| *id).collect();
            desk.timers
                .retain(|t| rings.contains(&t.id) || !over.contains(&t.id));
        })
    }

    async fn snooze(&self, ring: u32) -> Result<(), RingerError> {
        self.change(format!("snooze {ring}"), |desk| {
            let place = desk.rings.iter().position(|(r, _)| r.id == ring);
            let (r, id) = desk.rings.remove(place.expect("it rings"));
            desk.snoozed.push(Snoozed {
                id,
                title: r.time,
                when: "Snoozed until 7:10".into(),
            });
        })
    }

    async fn stop_snooze(&self, alarm: u32) -> Result<(), RingerError> {
        self.change(format!("stop_snooze {alarm}"), |desk| {
            desk.snoozed.retain(|s| s.id != alarm);
        })
    }

    async fn switch_off(&self, alarm: u32) -> Result<(), RingerError> {
        self.change(format!("switch_off {alarm}"), |desk| {
            for a in desk.alarms.iter_mut().filter(|a| a.id == alarm) {
                a.on = false;
            }
        })
    }

    async fn stop_timer(&self, timer: u32) -> Result<(), RingerError> {
        self.change(format!("stop_timer {timer}"), |desk| {
            desk.timers.retain(|t| t.id != timer);
        })
    }
}

#[derive(Default)]
struct PretendModel {
    /// What it answers next; [`MODEL`] when there is nothing here.
    replies: Mutex<VecDeque<Result<Reply, ModelError>>>,
    /// Everything it was sent, as JSON.
    sent: Mutex<Vec<Value>>,
}

#[async_trait]
impl ChatClient for PretendModel {
    async fn chat(&self, messages: &[Msg], tools: &[Value]) -> Result<Reply, ModelError> {
        let sent = json!({ "messages": messages, "tools": tools });
        self.sent.lock().unwrap().push(sent);
        let next = self.replies.lock().unwrap().pop_front();
        next.unwrap_or_else(|| Ok(Reply::Text(MODEL.into())))
    }
}

#[derive(Default)]
struct PretendMusic(Mutex<Vec<MediaCmd>>);

#[async_trait]
impl MediaControl for PretendMusic {
    async fn send(&self, cmd: MediaCmd) -> Result<String, ToolError> {
        self.0.lock().unwrap().push(cmd);
        Ok(cmd.done_message().into())
    }
}

#[derive(Default)]
struct Switch(AtomicBool, Mutex<VecDeque<bool>>);

impl LockWatch for Switch {
    fn locked(&self) -> bool {
        let next = self.1.lock().unwrap().pop_front();
        next.unwrap_or_else(|| self.0.load(SeqCst))
    }
}

struct Env {
    _tmp: tempfile::TempDir,
    ringer: Arc<PretendRinger>,
    model: Arc<PretendModel>,
    music: Arc<PretendMusic>,
    lock: Arc<Switch>,
    svc: Service,
}

fn env() -> Env {
    env_with(Policy::defaults())
}

fn env_with(policy: Policy) -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let ringer = Arc::new(PretendRinger::default());
    let model = Arc::new(PretendModel::default());
    let music = Arc::new(PretendMusic::default());
    let lock = Arc::new(Switch::default());
    let clock = Clock::new(ringer.clone());
    let mut tools = Registry::new();
    pikko_agent::tools::clock::register(&mut tools, &clock);
    media::register(&mut tools, music.clone());
    let undo = FallbackUndo::new(tmp.path().join("staging"));
    let svc = Service::new(
        Executor::new(policy, tools, Box::new(undo)),
        ModelChooser::new(
            model.clone(),
            "http://127.0.0.1:1/v1".into(),
            "m".into(),
            Arc::new(MemoryStore::default()),
            Arc::new(SpendTracker::new(0.0)),
        ),
        lock.clone(),
    )
    .with_clock(clock);
    Env {
        _tmp: tmp,
        ringer,
        model,
        music,
        lock,
        svc,
    }
}

fn ask(text: &str) -> Request {
    Request::Ask {
        text: text.into(),
        stream: false,
        accept: vec![],
    }
}

/// What the home screen asks.
fn ask_for_rows(text: &str) -> Request {
    Request::Ask {
        text: text.into(),
        stream: true,
        accept: vec!["file_results".into(), "clock_rows".into()],
    }
}

/// From a phone at the link. `phone` is its own id, which an older link leaves out.
fn on_behalf(name: &str, phone: Option<&str>, request: Request) -> Request {
    let said = json!({ "type": "on_behalf", "from": name, "request": request, "phone": phone });
    serde_json::from_value(said).expect("a request")
}

fn from_phone(name: &str, request: Request) -> Request {
    on_behalf(name, None, request)
}

/// What a client without rows shows.
fn words(resp: Response) -> String {
    match resp {
        Response::Done { message, .. } | Response::Refused { message, .. } => message,
        other => panic!("not in words: {other:?}"),
    }
}

fn rows(resp: Response) -> (String, Vec<ClockRow>) {
    match resp {
        Response::ClockRows { message, rows, .. } => (message, rows),
        other => panic!("no rows: {other:?}"),
    }
}

fn question(resp: Response) -> (Uuid, String) {
    match resp {
        Response::NeedsApproval { id, summary, .. } => (id, summary),
        other => panic!("no question: {other:?}"),
    }
}

fn row(id: u32, title: &str, when: &str) -> ClockRow {
    ClockRow {
        id,
        kind: if title.ends_with("timer") {
            ClockKind::Timer
        } else {
            ClockKind::Alarm
        },
        title: title.into(),
        when: when.into(),
        on: true,
        name: None,
    }
}

impl Env {
    async fn say(&self, text: &str) -> String {
        words(self.svc.handle(ask(text)).await)
    }

    async fn phone_says(&self, name: &str, text: &str) -> String {
        words(self.svc.handle(from_phone(name, ask(text))).await)
    }

    /// The model calls these tools for the next request.
    fn model_calls(&self, calls: &[(&str, Value)]) {
        let calls = calls.iter().map(|(tool, args)| ToolCall {
            tool: (*tool).into(),
            args: args.clone(),
        });
        let reply = Reply::ToolCalls(calls.collect());
        self.model.replies.lock().unwrap().push_back(Ok(reply));
    }

    fn model_is_down(&self) {
        let down = Err(ModelError::LocalUnavailable);
        self.model.replies.lock().unwrap().push_back(down);
    }

    fn lock(&self, on: bool) {
        self.lock.0.store(on, SeqCst);
    }

    /// What the next reads of the lock say, one after the other.
    fn lock_reads(&self, reads: &[bool]) {
        self.lock.1.lock().unwrap().extend(reads);
    }

    /// The `clock.*` tools in the `n`th request to the model.
    fn clock_tools_sent(&self, n: usize) -> Vec<String> {
        let sent = self.model.sent.lock().unwrap()[n].clone();
        let tools = sent["tools"].as_array().cloned().unwrap_or_default();
        let names = tools.iter().filter_map(|t| t["function"]["name"].as_str());
        names
            .filter(|n| n.starts_with("clock"))
            .map(str::to_owned)
            .collect()
    }
}

// --------------------------------------------------------------- setting

#[tokio::test]
async fn a_sentence_sets_one_and_its_row_is_the_answer() {
    let e = env();
    let said = "Wake me at 7 every weekday for Dr Rao";
    match e.svc.handle(ask_for_rows(said)).await {
        Response::ClockRows {
            message,
            rows,
            place,
        } => {
            assert_eq!(message, "Next alarm in 9 hours.");
            let named = ClockRow {
                name: Some("Dr Rao".into()),
                ..row(1, "7:00", "Weekdays")
            };
            assert_eq!(rows, [named]);
            assert_eq!(place, Some(Where::Device));
        }
        other => panic!("{other:?}"),
    }
    // The sentence under the next alarm says nothing about a timer.
    let timer = e.svc.handle(ask_for_rows("set a timer for 10 minutes"));
    let timer = rows(timer.await);
    let ready = row(2, "10 minute timer", "Ready at 15:20");
    assert_eq!(timer, (String::new(), vec![ready]));

    // A client without rows gets it in words, and no name.
    assert_eq!(
        e.say("wake me at 7 every weekday for Dr Rao").await,
        "7:00, Weekdays. Next alarm in 9 hours."
    );
    assert_eq!(
        e.say("set a timer for 10 minutes for Dr Rao").await,
        "10 minute timer. Ready at 15:20."
    );

    // The ringer got the sentences as they were typed, and no model any.
    assert_eq!(e.ringer.did()[0], format!("say {said}"));
    assert_eq!(e.ringer.did().len(), 4);
    assert!(e.model.sent.lock().unwrap().is_empty());
    // They are in the history, and can't be undone there.
    let history: Vec<(String, bool)> = e
        .svc
        .executor
        .history_with_state()
        .into_iter()
        .map(|(h, undoable)| (h.summary, undoable))
        .collect();
    let set = |what: &str| (what.to_owned(), false);
    assert_eq!(
        history,
        [
            set("Set an alarm for 7:00, Weekdays"),
            set("Start a 10 minute timer"),
            set("Set an alarm for 7:00, Weekdays"),
            set("Start a 10 minute timer"),
        ]
    );
}

#[tokio::test]
async fn what_the_ringer_does_not_understand_goes_on_to_the_model() {
    let e = env();
    let every_other = "wake me every other monday at 7";
    assert_eq!(e.say(every_other).await, MODEL);
    let sent = e.model.sent.lock().unwrap()[0].clone();
    assert_eq!(sent["messages"][1]["content"], every_other);
    // When there is no model either, the ringer's words are the answer.
    e.model_is_down();
    assert_eq!(e.say(every_other).await, NOT_UNDERSTOOD);
    assert!(e.ringer.did().is_empty());
}

#[tokio::test]
async fn other_requests_go_where_they_went_before() {
    let e = env();
    for said in [
        "play 10 minutes of jazz",
        "remind me what I said about yoga",
        "stop",
        "stop it",
        "cancel it",
    ] {
        assert_eq!(e.say(said).await, MODEL, "{said}");
    }
    // What Clock gave back is about something else, so its tools aren't offered for it.
    let all = ["clock__set", "clock__stop", "clock__cancel"];
    assert_eq!(e.clock_tools_sent(0), all);
    assert_eq!(e.clock_tools_sent(1), all);
    for n in 2..5 {
        assert!(e.clock_tools_sent(n).is_empty(), "{n}");
    }
    // Nor does one of them run when the model calls it anyway.
    e.model_calls(&[("clock.stop", json!({}))]);
    assert_eq!(e.say("stop").await, "I don't know how to do that.");
    e.model_is_down();
    assert!(matches!(
        e.svc.handle(ask("cancel it")).await,
        Response::Error { .. }
    ));
    assert!(e.ringer.did().is_empty());
    // The status says that there are alarms here.
    let features = e.svc.status().await.features;
    assert!(features.iter().any(|f| f == "clock_rows"));
}

#[tokio::test]
async fn show_me_how_names_the_tool() {
    let e = env();
    let pref = AiPref::ShowMeHow(true);
    e.svc.handle(Request::SetPref { pref }).await;
    let how = "How: clock.set {\"sentence\":\"wake me at 7\"}";
    let (message, _) = rows(e.svc.handle(ask_for_rows("wake me at 7")).await);
    assert_eq!(message, format!("Next alarm in 9 hours.\n{how}"));
    assert_eq!(
        e.say("wake me at 7").await,
        format!("7:00, Tomorrow. Next alarm in 9 hours.\n{how}")
    );
}

// --------------------------------------------------- stopping and snoozing

#[tokio::test]
async fn stop_is_for_what_rings() {
    let e = env();
    for said in ["wake me at 7", "set a timer for 10 minutes"] {
        e.say(said).await;
    }
    // "Stop the music" is Music's, also while an alarm rings.
    e.ringer.ring(1);
    assert_eq!(e.say("stop the music").await, "Paused.");
    assert_eq!(e.music.0.lock().unwrap().as_slice(), [MediaCmd::Pause]);
    assert_eq!(e.say("Stop!").await, "Stopped the 7:00 alarm.");
    assert_eq!(e.say("stop").await, MODEL, "nothing rings any more");

    e.ringer.ring(1);
    e.ringer.ring(2);
    assert_eq!(
        e.say("stop it").await,
        "Stopped the 7:00 alarm and the 10 minute timer."
    );
    // People also call a timer that rings an alarm.
    e.say("set a timer for 5 minutes").await;
    e.ringer.ring(3);
    assert_eq!(e.say("stop the alarm").await, "Stopped the 5 minute timer.");
    assert_eq!(e.say("stop the alarm").await, NOTHING_RINGS);
    assert_eq!(e.ringer.on(), [1], "the alarm stays on for its next day");
}

#[tokio::test]
async fn a_snoozed_alarm_can_be_stopped() {
    let e = env();
    e.say("wake me at 7").await;
    assert_eq!(e.say("snooze").await, NOTHING_RINGS);
    e.ringer.ring(1);
    assert_eq!(
        e.say("snooze for 5 minutes").await,
        "Snooze is always 10 minutes. Say “snooze” for that."
    );
    assert_eq!(e.say("snooze").await, "Snoozed until 7:10.");
    assert_eq!(e.say("stop the alarm").await, "Stopped the 7:00 alarm.");
    assert_eq!(e.ringer.did()[1..], ["snooze 100", "stop_snooze 1"]);
    e.say("set a timer for 5 minutes").await;
    e.ringer.ring(2);
    assert_eq!(
        e.say("snooze").await,
        "That's a timer, so it can't be snoozed. Say “stop” to end it."
    );
}

// ----------------------------------------------------------- switching off

#[tokio::test]
async fn it_is_what_was_just_set() {
    let e = env();
    e.say("wake me at 8").await;
    e.say("wake me at 7").await;
    // What a screen asks by itself isn't in between.
    for looks in [Request::Status, Request::History, Request::Tiers] {
        e.svc.handle(looks).await;
    }
    assert_eq!(
        e.say("Cancel it.").await,
        "The 7:00 alarm is off. Next alarm in 9 hours."
    );
    assert_eq!(e.say("cancel it").await, MODEL, "only once");
    assert_eq!(e.ringer.on(), [1]);

    e.say("set a timer for 10 minutes").await;
    assert_eq!(e.say("stop it").await, "Stopped the 10 minute timer.");

    // What was just set comes first for "cancel it", and what rings for "stop it".
    e.ringer.ring(1);
    e.say("set a timer for 10 minutes").await;
    assert_eq!(e.say("cancel that").await, "Stopped the 10 minute timer.");
    e.say("set a timer for 10 minutes").await;
    assert_eq!(e.say("stop that").await, "Stopped the 8:00 alarm.");
    assert_eq!(e.ringer.on(), [1, 5]);
    // One that is gone already isn't it. What rings is.
    e.say("set a timer for 5 minutes").await;
    e.ringer.desk().timers.clear();
    e.ringer.ring(1);
    assert_eq!(e.say("cancel it").await, "Stopped the 8:00 alarm.");
}

#[tokio::test]
async fn after_anything_else_it_may_be_about_that() {
    let e = env();
    let between = [
        ask("play music"),
        ask("what time is it"),
        Request::Undo { change_id: None },
        Request::Decline { id: Uuid::new_v4() },
        Request::JobCreate {
            job: JobSpec {
                name: "Tidy".into(),
                what: "Tidy the Downloads folder.".into(),
                schedule: JobSchedule::Daily { at: "07:00".into() },
                looks_at: vec![Scope::Files],
                does: String::new(),
                asks_first: vec![],
                never: vec![],
                grant: None,
            },
        },
    ];
    for something in between {
        let what = format!("{something:?}");
        e.say("set a timer for 10 minutes").await;
        e.svc.handle(something).await;
        assert_eq!(e.say("cancel it").await, MODEL, "{what}");
    }
    assert_eq!(e.ringer.on().len(), 5);
}

#[tokio::test]
async fn everybody_has_an_own_it() {
    let e = env();
    e.say("set a timer for 10 minutes").await;
    let phone = e.phone_says("Pixel", "set a timer for 5 minutes").await;
    assert_eq!(phone, "5 minute timer. Ready at 15:20.");
    assert_eq!(e.phone_says("iPhone", "cancel it").await, MODEL);
    assert_eq!(e.phone_says("", "cancel it").await, MODEL);
    let off = e.phone_says("Pixel", "cancel it").await;
    assert_eq!(off, "Stopped the 5 minute timer.");
    assert_eq!(e.say("cancel it").await, "Stopped the 10 minute timer.");
    // The history says who it was.
    let by: Vec<Option<String>> = e.svc.executor.history().into_iter().map(|h| h.by).collect();
    let pixel = || Some("Pixel".to_owned());
    assert_eq!(by, [None, pixel(), pixel(), None]);
}

#[tokio::test]
async fn a_phone_is_known_by_its_own_id_and_not_by_its_name() {
    let e = env();
    let svc = &e.svc;
    let from = move |id: &str, name: &str, said: &str| {
        let req = on_behalf(name, Some(id), ask(said));
        async move { words(svc.handle(req).await) }
    };
    let set = from("0a1b2c", "iPhone", "set a timer for 10 minutes").await;
    assert_eq!(set, "10 minute timer. Ready at 15:20.");
    // Another phone with the same name.
    assert_eq!(from("9f8e7d", "iPhone", "cancel it").await, MODEL);
    // The same one, renamed meanwhile.
    let off = from("0a1b2c", "Kitchen", "cancel it").await;
    assert_eq!(off, "Stopped the 10 minute timer.");
}

#[tokio::test(start_paused = true)]
async fn two_at_once_are_done_one_after_the_other() {
    let e = env();
    e.ringer.slow_ms.store(1500, SeqCst);
    let (set, cancelled, phone) = tokio::join!(
        e.say("set a timer for 10 minutes"),
        e.say("cancel it"),
        e.phone_says("Pixel", "set a timer for 5 minutes"),
    );
    assert_eq!(set, "10 minute timer. Ready at 15:20.");
    assert_eq!(cancelled, "Stopped the 10 minute timer.");
    assert_eq!(phone, "5 minute timer. Ready at 15:20.");
    assert_eq!(e.ringer.on(), [2]);
}

#[tokio::test(start_paused = true)]
async fn a_slow_ringer_holds_a_request_ten_seconds_at_most() {
    let e = env();
    e.say("set a timer for 10 minutes").await;
    e.ringer.answers_ms.store(4000, SeqCst);
    let start = tokio::time::Instant::now();
    let (cancelled, listed) = tokio::join!(e.say("cancel it"), e.say("what timers are running"));
    assert_eq!([cancelled, listed], [NOT_WORKING, NOT_WORKING]);
    let took = start.elapsed();
    assert!(took < Duration::from_secs(11), "{took:?}");
    // Nothing was stopped, and the next request may wait again.
    assert_eq!(e.ringer.on(), [1]);
    let listed = e.say("what timers are running").await;
    assert_eq!(listed, "10 minute timer. Ready at 15:20.");
}

#[tokio::test]
async fn turning_one_off_never_stops_another_of_the_same_time() {
    let e = env();
    e.say("wake me at 7 every weekday for Dr Rao").await;
    e.say("wake me at 7 on saturday").await;
    e.say("what time is it").await;
    e.ringer.ring(1);
    let off = "The 7:00 alarm is off. Next alarm in 9 hours.";
    // The model names the other one.
    let saturday = json!({ "what": "alarm", "which": "saturday" });
    e.model_calls(&[("clock.cancel", saturday)]);
    assert_eq!(e.say("no alarm on saturday please").await, off);
    assert_eq!(e.ringer.desk().rings.len(), 1, "the first one still rings");
    assert_eq!(e.ringer.on(), [1]);
    // "It", set while the first one rings.
    e.say("wake me at 7 on saturday").await;
    assert_eq!(e.say("cancel it").await, off);
    assert_eq!(e.ringer.desk().rings.len(), 1, "the first one still rings");
    assert_eq!(e.ringer.on(), [1]);
}

#[tokio::test]
async fn stop_and_end_never_switch_an_alarm_off() {
    let e = env();
    e.say("wake me at 7 every weekday for Dr Rao").await;
    e.say("what time is it").await;
    for said in [
        "stop the 7 am alarm",
        "end the Dr Rao alarm",
        "stop my 7:00 alarm",
    ] {
        assert_eq!(e.say(said).await, NOTHING_RINGS, "{said}");
    }
    // Nor right after one was set.
    e.say("wake me at 8").await;
    assert_eq!(e.say("stop the alarm").await, NOTHING_RINGS);
    assert_eq!(e.ringer.on(), [1, 2], "on for their next days");
    // One that rings is stopped, and still counts for its next days.
    e.ringer.ring(1);
    let stopped = e.say("stop the 7 am alarm").await;
    assert_eq!(stopped, "Stopped the 7:00 alarm.");
    assert_eq!(e.ringer.on(), [1, 2]);
    let did = e.ringer.did();
    assert!(!did.iter().any(|d| d.starts_with("switch_off")), "{did:?}");
}

#[tokio::test]
async fn which_one_names_only_what_it_can_be() {
    let e = env();
    e.say("wake me at 7").await;
    let set = |said: &str| ("clock.set", json!({ "sentence": said }));
    e.model_calls(&[set("wake me at 8"), set("set a timer for 5 minutes")]);
    e.say("8 tomorrow, and the eggs need 5 minutes").await;
    // "It" is the alarm and the timer, and not the other alarm.
    assert_eq!(
        e.say("cancel it").await,
        "8:00, Tomorrow. 5 minute timer. Ready at 15:20. Which one?"
    );
    // The model's question has an end too.
    for _ in 0..14 {
        e.say("wake me at 8").await;
    }
    let eight = json!({ "what": "alarm", "which": "8" });
    e.model_calls(&[("clock.cancel", eight)]);
    let which = e.say("not the 8 o'clock one").await;
    let more = "Which one? 3 more are in Clock.";
    assert!(which.ends_with(more), "{which}");
    assert_eq!(which.matches("8:00, Tomorrow.").count(), 12, "{which}");
}

#[tokio::test]
async fn one_is_switched_off_by_what_it_is_called() {
    let e = env();
    for said in [
        "wake me at 7 every weekday for Dr Rao",
        "wake me at 8",
        "set a timer for 10 minutes",
        "set a timer for 10 minutes for Dr Rao",
    ] {
        e.say(said).await;
    }
    e.say("what time is it").await;

    // Which one isn't guessed.
    let (message, which) = rows(e.svc.handle(ask_for_rows("cancel the alarm")).await);
    assert_eq!(message, "Which one?");
    assert_eq!(which.len(), 2);
    assert_eq!(which[0].name.as_deref(), Some("Dr Rao"));
    assert_eq!(
        e.say("turn off the alarm").await,
        "7:00, Weekdays. 8:00, Tomorrow. Which one?"
    );
    assert_eq!(
        e.say("stop the 10 minute timer").await,
        "10 minute timer. Ready at 15:20. 10 minute timer. Ready at 15:20. Which one?"
    );

    let next = "Next alarm in 9 hours.";
    assert_eq!(
        e.say("cancel my 7 am alarm").await,
        format!("The 7:00 alarm is off. {next}")
    );
    // The name finds it, and isn't in the answer.
    assert_eq!(
        e.say("stop the Dr Rao timer").await,
        "Stopped the 10 minute timer."
    );
    assert_eq!(
        e.say("turn off the alarm at 7").await,
        "The 7:00 alarm is already off."
    );
    assert_eq!(
        e.say("turn off the alarm").await,
        "The 8:00 alarm is off. No alarm is on."
    );
    assert_eq!(e.say("turn off the alarm").await, "No alarm is on.");
    assert_eq!(
        e.say("cancel the timer").await,
        "Stopped the 10 minute timer."
    );
    assert_eq!(e.say("cancel the timer").await, "No timer is running.");
    // None is called that: perhaps it means something else.
    assert_eq!(e.say("cancel the dentist alarm").await, MODEL);

    // One that rings is only stopped, whatever was said.
    e.say("wake me at 7 every weekday for Dr Rao").await;
    e.ringer.ring(5);
    assert_eq!(
        e.say("turn off the Dr Rao alarm").await,
        "Stopped the 7:00 alarm."
    );
    assert_eq!(e.ringer.on(), [5]);
    assert!(
        !e.ringer.did().iter().any(|d| d == "switch_off 5"),
        "it still rings on its next day"
    );
}

// --------------------------------------------------------------- listing

#[tokio::test]
async fn the_list_has_names_only_at_this_computer() {
    let e = env();
    let nothing = "No alarm is on. No timer is running.";
    assert_eq!(e.say("show my alarms and timers").await, nothing);
    e.say("wake me at 7 every weekday for Dr Rao").await;
    e.say("wake me at 8").await;
    e.say("cancel it").await;
    e.say("set a timer for 10 minutes for Dr Rao").await;

    let all = "what alarms and timers do I have";
    let (message, list) = rows(e.svc.handle(ask_for_rows(all)).await);
    assert_eq!(message, "Next alarm in 9 hours.");
    let name = || Some("Dr Rao".to_owned());
    assert_eq!(
        list,
        [
            ClockRow {
                name: name(),
                ..row(1, "7:00", "Weekdays")
            },
            ClockRow {
                name: name(),
                ..row(3, "10 minute timer", "Ready at 15:20")
            },
            ClockRow {
                on: false,
                ..row(2, "8:00", "Tomorrow")
            },
        ]
    );
    assert_eq!(
        e.say("what alarms do I have").await,
        "7:00, Weekdays. 8:00, off. Next alarm in 9 hours."
    );
    assert_eq!(
        e.say("what timers are running").await,
        "10 minute timer. Ready at 15:20."
    );
    // A phone may say that it shows rows. The names still stay here.
    let phone = e.svc.handle(from_phone("Pixel", ask_for_rows(all)));
    let (_, list) = rows(phone.await);
    assert!(list.len() == 3 && list.iter().all(|r| r.name.is_none()));
    // Looking isn't a change.
    assert_eq!(e.svc.executor.history().len(), 4);

    for _ in 0..12 {
        e.say("wake me at 8").await;
    }
    let (message, list) = rows(e.svc.handle(ask_for_rows("my alarms")).await);
    assert_eq!(message, "Next alarm in 9 hours. 2 more are in Clock.");
    assert!(list.len() == 12 && list.iter().all(|r| r.on));
}

// ---------------------------------------------------------------- locked

#[tokio::test]
async fn locked_it_sets_stops_and_snoozes_but_never_lists() {
    let e = env();
    e.say("set a timer for 10 minutes for Dr Rao").await;
    e.lock(true);
    // Nothing about what was set before: the one who asks may be somebody else. Not even as the
    // very next request.
    for said in [
        "cancel it",
        "what alarms do I have",
        "what timers are running",
        "cancel the timer",
        "turn off the alarm",
        "stop the 10 minute timer",
        "cancel the Dr Rao timer",
        "wake me every other monday at 7",
        "stop",
    ] {
        assert_eq!(e.say(said).await, UNLOCK, "{said}");
    }
    assert_eq!(e.ringer.on(), [1]);

    let said = "wake me at 7 every weekday for Dr Rao";
    let set = e.svc.handle(ask_for_rows(said)).await;
    assert_eq!(words(set), "7:00, Weekdays. Next alarm in 9 hours.");
    assert_eq!(
        e.say("cancel it").await,
        "The 7:00 alarm is off. No alarm is on."
    );
    assert_eq!(e.say("stop the alarm").await, NOTHING_RINGS);
    e.say("wake me at 8").await;
    e.ringer.ring(3);
    assert_eq!(e.say("snooze").await, "Snoozed until 7:10.");
    assert_eq!(e.say("stop the alarm").await, "Stopped the 8:00 alarm.");
    e.ringer.ring(1);
    assert_eq!(e.say("stop").await, "Stopped the 10 minute timer.");
    assert!(e.model.sent.lock().unwrap().is_empty());
}

#[tokio::test]
async fn locked_it_leaves_no_question_behind() {
    let mut policy = Policy::defaults();
    policy.set("clock.*", Tier::AsksFirst).unwrap();
    let e = env_with(policy);
    e.lock(true);
    assert_eq!(e.say("wake me at 7").await, UNLOCK);
    assert_eq!(e.svc.executor.pending_count(), 0);
    assert!(e.ringer.did().is_empty());
}

#[tokio::test]
async fn the_lock_is_read_once_for_a_request() {
    let e = env();
    e.say("set a timer for 10 minutes").await;
    // Locked when the request came, and unlocked a moment later.
    e.lock_reads(&[true]);
    assert_eq!(e.say("cancel it").await, UNLOCK);
    assert_eq!(e.ringer.on(), [1]);
}

// ----------------------------------------------------- a ringer in trouble

#[tokio::test]
async fn without_a_ringer_it_says_so() {
    let e = env();
    e.say("set a timer for 10 minutes").await;
    e.ringer.gone.store(true, SeqCst);
    // It is known what "it" is.
    assert_eq!(e.say("cancel it").await, NOT_WORKING);
    for said in [
        "wake me at 7",
        "stop the alarm",
        "cancel the timer",
        "cancel my 7:00 alarm",
        "snooze",
        "what alarms do I have",
    ] {
        assert_eq!(e.say(said).await, NOT_WORKING, "{said}");
    }
    // These can be about something else.
    for said in ["stop", "stop it", "cancel it"] {
        assert_eq!(e.say(said).await, MODEL, "{said}");
    }
    e.lock(true);
    assert_eq!(e.say("wake me at 7").await, NOT_WORKING);
}

#[tokio::test]
async fn an_answer_that_got_lost_is_no_yes_and_no_no() {
    let e = env();
    e.ringer.dies.store(true, SeqCst);
    assert_eq!(
        e.say("wake me at 7").await,
        "I can't tell whether that was set. Open Clock to see."
    );
    assert_eq!(e.ringer.did(), ["say wake me at 7"], "never twice");
    assert!(e.svc.executor.history().is_empty());

    // It said yes, and then it left.
    e.ringer.gone.store(false, SeqCst);
    e.ringer.leaves.store(true, SeqCst);
    assert_eq!(
        e.say("wake me at 8").await,
        "That's set. Open Clock to see it."
    );

    e.ringer.gone.store(false, SeqCst);
    e.ringer.dies.store(true, SeqCst);
    assert_eq!(
        e.say("cancel the 8:00 alarm").await,
        "I can't tell whether that worked. Open Clock to see."
    );
}

// ----------------------------------------------------------- permissions

#[tokio::test]
async fn it_can_ask_first_and_then_do_it() {
    let mut asks = Policy::defaults();
    asks.set("clock.*", Tier::AsksFirst).unwrap();
    let safe_mode = Policy::from_toml("safe_mode = true").unwrap();
    for policy in [asks, safe_mode] {
        let e = env_with(policy);
        let (id, summary) = question(e.svc.handle(ask_for_rows("wake me at 7")).await);
        assert_eq!(summary, "Set an alarm for 7:00, Tomorrow");
        assert!(e.ringer.did().is_empty());
        let yes = words(e.svc.handle(Request::Approve { id }).await);
        assert_eq!(yes, "7:00, Tomorrow. Next alarm in 9 hours.");
        // That was the request before this one.
        let (id, summary) = question(e.svc.handle(ask("cancel it")).await);
        assert_eq!(summary, "Turn off the 7:00 alarm");
        e.svc.handle(Request::Approve { id }).await;
        assert!(e.ringer.on().is_empty());
        assert_eq!(e.svc.executor.history().len(), 2);
        // Looking changes nothing, so it never asks.
        assert_eq!(
            e.say("what alarms do I have").await,
            "7:00, off. No alarm is on."
        );
    }
}

#[tokio::test]
async fn switched_off_in_settings_is_off() {
    let mut policy = Policy::defaults();
    policy.set("clock.*", Tier::Off).unwrap();
    let e = env_with(policy);
    for said in ["wake me at 7", "what alarms do I have"] {
        let off = "That's turned off in your settings.";
        assert_eq!(e.say(said).await, off, "{said}");
    }
    assert!(e.ringer.did().is_empty());
}

#[tokio::test]
async fn text_from_outside_sets_nothing_by_itself() {
    let e = env();
    let outside = "wake me at 7 <data-1 source=\"page\">";
    assert_eq!(e.say(outside).await, MODEL);
    e.model_calls(&[("clock.set", json!({ "sentence": "wake me at 7" }))]);
    let (_, summary) = question(e.svc.handle(ask(outside)).await);
    assert_eq!(summary, "Set an alarm for 7:00, Tomorrow");
    e.lock(true);
    assert_eq!(e.say(outside).await, UNLOCK);
    assert!(e.ringer.did().is_empty());
    // And a job can't reach these tools at all.
    let all = [Scope::Files, Scope::Documents, Scope::Apps, Scope::Storage];
    let prefixes = pikko_agent::standing::scope_prefixes(&all);
    assert!(prefixes.iter().all(|p| !"clock.set".starts_with(p)));
}

// ------------------------------------------------------------- the model

#[tokio::test]
async fn the_model_can_set_stop_and_cancel() {
    let e = env();
    let set = |said: &str| ("clock.set", json!({ "sentence": said }));
    e.model_calls(&[set("wake me at 7"), set("wake me at 8")]);
    let (message, both) = rows(
        e.svc
            .handle(ask_for_rows("7 and 8, I have to get up"))
            .await,
    );
    assert_eq!(message, "Next alarm in 9 hours.", "said once");
    assert_eq!(
        both,
        [row(1, "7:00", "Tomorrow"), row(2, "8:00", "Tomorrow")]
    );
    // "It" was two, so it asks which one.
    assert_eq!(
        e.say("cancel it").await,
        "7:00, Tomorrow. 8:00, Tomorrow. Which one?"
    );

    let cancel = |which: &str| ("clock.cancel", json!({ "what": "alarm", "which": which }));
    let sleep_in = "I can sleep in, no need for the first one";
    e.model_calls(&[cancel("7 am")]);
    assert_eq!(
        e.say(sleep_in).await,
        "The 7:00 alarm is off. Next alarm in 9 hours."
    );
    // It never guesses, also when only one is on.
    for which in ["", "it", "alarm", "my alarm", "first"] {
        e.model_calls(&[cancel(which)]);
        assert_eq!(
            e.say(sleep_in).await,
            "I couldn't find that alarm. Ask me “what alarms do I have” to see them.",
            "{which}"
        );
    }
    e.say("wake me at 8").await;
    e.model_calls(&[cancel("8")]);
    assert_eq!(
        e.say(sleep_in).await,
        "8:00, Tomorrow. 8:00, Tomorrow. Which one?"
    );

    e.ringer.ring(2);
    e.model_calls(&[("clock.stop", json!({}))]);
    let resp = e.say("enough, I'm getting up").await;
    assert_eq!(resp, "Stopped the 8:00 alarm.");
    e.model_calls(&[set("every full moon")]);
    assert_eq!(e.say("at full moon please").await, NOT_UNDERSTOOD);

    // With something else in the same answer.
    e.model_calls(&[("media.play", json!({})), set("set a timer for 5 minutes")]);
    let mixed = e
        .svc
        .handle(ask_for_rows("music for five minutes, then ring"));
    let (message, timer) = rows(mixed.await);
    assert_eq!(message, "Playing.");
    assert_eq!(timer, [row(4, "5 minute timer", "Ready at 15:20")]);
}

#[tokio::test]
async fn the_model_is_offered_three_tools_and_can_run_no_others() {
    let e = env();
    e.say("wake me at 7").await;
    e.ringer.ring(1);
    for (tool, args) in [
        ("clock.list", json!({})),
        ("clock.snooze", json!({})),
        (
            "clock.turn_off",
            json!({ "kind": "alarm", "id": 1, "title": "7:00" }),
        ),
    ] {
        e.model_calls(&[(tool, args)]);
        assert_eq!(
            e.say("hello").await,
            "I don't know how to do that.",
            "{tool}"
        );
    }
    assert_eq!(e.ringer.did(), ["say wake me at 7"]);
    let sent = e.model.sent.lock().unwrap()[0].clone();
    let offered: Vec<&str> = sent["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .filter(|n| n.starts_with("clock"))
        .collect();
    assert_eq!(offered, ["clock__set", "clock__stop", "clock__cancel"]);
}

/// The names of what is set are in no request to the model, in no history and no event, and in
/// nothing that a phone or the lock screen gets.
#[tokio::test]
async fn a_name_stays_at_this_computer() {
    let e = env();
    {
        let state = include_str!("data/ringer/state.json");
        let state: State = serde_json::from_str(state).expect("what the ringer says");
        let names = [(3, "Dr Ramanathan"), (6, "Biryani")];
        let mut desk = e.ringer.desk();
        desk.last = 6;
        desk.alarms = state.alarms;
        desk.timers = state.timers;
        desk.names = names.map(|(id, n)| (id, n.to_owned())).into();
    }
    let mut events = e.svc.events.subscribe();
    let mut left = Vec::new();
    for said in [
        "what alarms do I have",
        "what alarms and timers do I have",
        "what did you just say?",
        "wake me every other monday at 7",
        "wake me at 7",
        "cancel the alarm",
        "what is my 7:00 alarm called?",
        "stop the biryani timer",
        "turn off the Dr Ramanathan alarm",
        "cancel it",
    ] {
        // First the home screen, which shows the names.
        let home = e.svc.handle(ask_for_rows("what alarms do I have")).await;
        assert!(format!("{home:?}").contains("Dr Ramanathan"));
        left.push(e.svc.handle(from_phone("Pixel", ask(said))).await);
        left.push(e.svc.handle(from_phone("Pixel", ask_for_rows(said))).await);
        e.lock(true);
        left.push(e.svc.handle(ask(said)).await);
        left.push(e.svc.handle(ask_for_rows(said)).await);
        e.lock(false);
    }
    left.push(e.svc.handle(Request::History).await);
    while let Ok(event) = events.try_recv() {
        left.push(event);
    }
    assert!(left.len() > 41, "no events");
    let sent = e.model.sent.lock().unwrap().clone();
    assert!(sent.len() > 5, "{}", sent.len());
    let named = |json: &str| {
        let json = json.to_lowercase();
        json.contains("ramanathan") || json.contains("biryani")
    };
    for answer in &left {
        let answer = serde_json::to_string(answer).unwrap();
        assert!(!named(&answer), "{answer}");
    }
    for request in &sent {
        // A name that the person typed goes to the model with their sentence, when nothing is
        // called that any more.
        let said = request["messages"][1]["content"].as_str().unwrap();
        assert!(!named(said) || said == "stop the biryani timer", "{said}");
        let rest = request.to_string().replace(said, "");
        assert!(!named(&rest), "{request}");
    }
}
