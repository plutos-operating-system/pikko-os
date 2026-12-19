//! `pikko-ringer` on the session bus; its activation file starts it.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::time::timeout;
use zbus::zvariant::DynamicType;
use zbus::{Connection, DBusError, Message};

use super::{Reading, Ring, Ringer, RingerError, Snoozed, State};

/// The name on the bus, and of the interface.
const NAME: &str = "org.pikkoos.Ringer1";
const PATH: &str = "/org/pikkoos/Ringer1";
/// For a question. The ringer may have to be started for it.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// For a change: it is on the disk before the answer comes.
const DONE_WITHIN: Duration = Duration::from_secs(8);

/// The ringer on the session bus. One connection serves every question; one that broke is made
/// again for the next.
#[derive(Default)]
pub struct SessionRinger {
    bus: Mutex<Option<Connection>>,
}

/// The names in what `State` says.
#[derive(Deserialize)]
struct Names {
    alarms: Vec<Name>,
    timers: Vec<Name>,
}

#[derive(Deserialize)]
struct Name {
    id: u32,
    name: String,
}

impl Names {
    fn by_number(self) -> HashMap<u32, String> {
        let all = self.alarms.into_iter().chain(self.timers);
        all.filter(|n| !n.name.is_empty())
            .map(|n| (n.id, n.name))
            .collect()
    }
}

#[derive(Deserialize)]
struct Ringing {
    rings: Vec<Ring>,
}

#[async_trait]
impl Ringer for SessionRinger {
    async fn read(&self, said: &str) -> Result<Reading, RingerError> {
        self.ask("Read", &(said,)).await
    }
    async fn say(&self, said: &str) -> Result<u32, RingerError> {
        // Never twice: the first one may have been set.
        let reply = self.change("Say", &(said,)).await?;
        reply.body().deserialize().map_err(|_| RingerError::Lost)
    }
    async fn state(&self) -> Result<State, RingerError> {
        self.ask("State", &()).await
    }
    async fn names(&self) -> Result<HashMap<u32, String>, RingerError> {
        self.ask("State", &()).await.map(Names::by_number)
    }
    async fn ringing(&self) -> Result<Vec<Ring>, RingerError> {
        self.ask("Ringing", &()).await.map(|r: Ringing| r.rings)
    }
    async fn snoozed(&self) -> Result<Vec<Snoozed>, RingerError> {
        self.ask("Snoozed", &()).await
    }
    async fn stop(&self, ring: u32) -> Result<(), RingerError> {
        self.change("Answer", &(ring, "stop")).await.map(|_| ())
    }
    async fn snooze(&self, ring: u32) -> Result<(), RingerError> {
        self.change("Answer", &(ring, "snooze")).await.map(|_| ())
    }
    async fn stop_snooze(&self, alarm: u32) -> Result<(), RingerError> {
        self.change("StopSnooze", &(alarm,)).await.map(|_| ())
    }
    async fn switch_off(&self, alarm: u32) -> Result<(), RingerError> {
        self.change("SwitchAlarm", &(alarm, false))
            .await
            .map(|_| ())
    }
    async fn stop_timer(&self, timer: u32) -> Result<(), RingerError> {
        self.change("StopTimer", &(timer,)).await.map(|_| ())
    }
}

impl SessionRinger {
    /// A question, answered in JSON. Without an answer nothing has happened.
    async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        args: &(impl Serialize + DynamicType + Sync),
    ) -> Result<T, RingerError> {
        let reply = self
            .call(method, args, ANSWER_WITHIN)
            .await
            .map_err(|e| match e {
                RingerError::Lost => RingerError::NotThere,
                e => e,
            })?;
        let said: Option<String> = reply.body().deserialize().ok();
        said.and_then(|said| serde_json::from_str(&said).ok())
            .ok_or(RingerError::NotThere)
    }

    async fn change(
        &self,
        method: &str,
        args: &(impl Serialize + DynamicType + Sync),
    ) -> Result<Message, RingerError> {
        self.call(method, args, DONE_WITHIN).await
    }

    async fn call(
        &self,
        method: &str,
        args: &(impl Serialize + DynamicType + Sync),
        within: Duration,
    ) -> Result<Message, RingerError> {
        // Without a bus nobody was asked.
        let conn = self.connection(within).await.ok_or(RingerError::NotThere)?;
        let reply = conn.call_method(Some(NAME), PATH, Some(NAME), method, args);
        match timeout(within, reply).await {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(e)) => match answer_error(&e) {
                Some(refused) => Err(refused),
                None => {
                    // No answer came: the connection may have broken, and the next one is new.
                    *self.bus.lock().await = None;
                    Err(RingerError::Lost)
                }
            },
            // Slow, which says nothing about the connection.
            Err(_) => Err(RingerError::Lost),
        }
    }

    /// The connection, made when there is none.
    async fn connection(&self, within: Duration) -> Option<Connection> {
        let mut bus = self.bus.lock().await;
        if bus.is_none() {
            *bus = timeout(within, Connection::session()).await.ok()?.ok();
        }
        bus.clone()
    }
}

/// What an error that came as the answer means; `None` when no answer came. zbus gives an error
/// that the D-Bus specification names (`InvalidArgs`, `Failed`, `ServiceUnknown`, …) as an
/// `fdo::Error`, with empty words when it had none, and any other as it came.
fn answer_error(e: &zbus::Error) -> Option<RingerError> {
    match e {
        zbus::Error::MethodError(name, words, _) => Some(refusal(name.as_str(), words.clone())),
        zbus::Error::FDO(e) => {
            let words = e.description().filter(|words| !words.is_empty());
            Some(refusal(e.name().as_str(), words.map(str::to_owned)))
        }
        _ => None,
    }
}

/// What an error that came as the answer means, by its name.
fn refusal(name: &str, words: Option<String>) -> RingerError {
    match (name.strip_prefix("org.freedesktop.DBus.Error."), words) {
        (Some("InvalidArgs"), Some(words)) => RingerError::NotUnderstood(words),
        (Some("Failed"), Some(words)) => RingerError::Refused(words),
        // It was asked, and then it went away or took too long.
        (Some("NoReply" | "Disconnected" | "Timeout" | "TimedOut"), _) => RingerError::Lost,
        // There is none, it can't be started, or it is an older one.
        _ => RingerError::NotThere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::ClockKind;

    const STATE: &str = include_str!("../../tests/data/ringer/state.json");

    /// The ringer's own tests keep these files as it writes them.
    #[test]
    fn what_the_ringer_says_is_read() {
        fn read<T: DeserializeOwned>(said: &str) -> T {
            serde_json::from_str(said).expect("as the ringer says it")
        }
        let state: State = read(STATE);
        assert_eq!((state.alarms[0].id, state.timers[0].id), (3, 6));
        let ringing: Ringing = read(include_str!("../../tests/data/ringer/ringing.json"));
        let kinds: Vec<ClockKind> = ringing.rings.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [ClockKind::Alarm, ClockKind::Timer]);
        let alarms: Vec<Option<u32>> = ringing.rings.iter().map(|r| r.alarm).collect();
        assert_eq!(alarms, [Some(3), None]);
        let snoozed: Vec<Snoozed> = read(include_str!("../../tests/data/ringer/snoozed.json"));
        assert_eq!(snoozed[0].when, "Snoozed until 7:10");
        let reading: Reading = read(include_str!("../../tests/data/ringer/reading.json"));
        assert!(reading.alarm && reading.when == "Weekdays");
    }

    #[test]
    fn names_are_read_by_number() {
        let names = serde_json::from_str::<Names>(STATE).expect("a state");
        let mut names: Vec<(u32, String)> = names.by_number().into_iter().collect();
        names.sort();
        assert_eq!(names, [(3, "Dr Ramanathan".into()), (6, "Biryani".into())]);
    }

    #[test]
    fn an_error_says_whether_something_may_have_changed() {
        let means = |name: &str| refusal(&format!("org.freedesktop.DBus.Error.{name}"), None);
        for gone in [
            "ServiceUnknown",
            "NameHasNoOwner",
            "Spawn.ChildExited",
            "UnknownMethod",
            "AccessDenied",
        ] {
            assert_eq!(means(gone), RingerError::NotThere, "{gone}");
        }
        for lost in ["NoReply", "Disconnected", "Timeout"] {
            assert_eq!(means(lost), RingerError::Lost, "{lost}");
        }
        let words = || Some("That time has already passed.".to_owned());
        assert_eq!(
            refusal("org.freedesktop.DBus.Error.Failed", words()),
            RingerError::Refused(words().unwrap())
        );
        assert_eq!(
            refusal("org.freedesktop.DBus.Error.InvalidArgs", words()),
            RingerError::NotUnderstood(words().unwrap())
        );
        assert_eq!(
            refusal("org.freedesktop.systemd1.NoSuchUnit", words()),
            RingerError::NotThere
        );
    }

    /// Errors as zbus gives them, from answers as the ringer sends them.
    #[test]
    fn an_error_is_read_as_zbus_gives_it() {
        let call = Message::method_call(PATH, "Read")
            .build(&("wake me every other monday at 7",))
            .expect("a call");
        let answer = |name: &str, words: &str| {
            let reply = Message::error(&call.header(), name)
                .build(&(words,))
                .expect("an answer");
            zbus::Error::from(reply)
        };
        let hint = "I didn't get that. Try “Wake me at 8 tomorrow”.";
        let not_clear = answer("org.freedesktop.DBus.Error.InvalidArgs", hint);
        assert!(matches!(not_clear, zbus::Error::FDO(_)), "{not_clear:?}");
        let means = |e: zbus::Error| answer_error(&e);
        assert_eq!(
            means(not_clear),
            Some(RingerError::NotUnderstood(hint.to_owned()))
        );
        let noon = "Noon or midnight?";
        assert_eq!(
            means(answer("org.freedesktop.DBus.Error.Failed", noon)),
            Some(RingerError::Refused(noon.to_owned()))
        );
        let gone = answer(
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "not activatable",
        );
        assert_eq!(means(gone), Some(RingerError::NotThere));
        let slow = answer("org.freedesktop.DBus.Error.NoReply", "no reply");
        assert_eq!(means(slow), Some(RingerError::Lost));
        // Without words it isn't the ringer's.
        let empty = answer("org.freedesktop.DBus.Error.InvalidArgs", "");
        assert_eq!(means(empty), Some(RingerError::NotThere));
        let other = answer("org.freedesktop.systemd1.NoSuchUnit", "no such unit");
        assert!(matches!(other, zbus::Error::MethodError(..)), "{other:?}");
        assert_eq!(means(other), Some(RingerError::NotThere));
        // No answer at all.
        let broken = std::io::Error::from(std::io::ErrorKind::BrokenPipe);
        assert_eq!(means(zbus::Error::InputOutput(broken.into())), None);
    }
}
