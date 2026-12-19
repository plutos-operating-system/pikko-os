//! The ringer, for as long as a request may wait for it.
//!
//! One request waits [`WAITS_AT_MOST`](super::memory::WAITS_AT_MOST) in all: for its turn and for
//! every answer. A slow ringer can't hold every fixed phrase for long, one after the other.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::time::{Instant, timeout};

use super::memory;
use super::{Reading, Ring, Ringer, RingerError, Snoozed, State};

/// Waits for `answer` while the running request still may. A question that gets no answer in
/// time is as if there were no ringer; a `change` may have happened. Outside of a request there is
/// only the ringer's own limit.
pub(super) async fn waits<T>(
    change: bool,
    answer: impl Future<Output = Result<T, RingerError>>,
) -> Result<T, RingerError> {
    let Some(left) = memory::time_left() else {
        return answer.await;
    };
    if left.is_zero() {
        return Err(RingerError::NotThere);
    }
    let start = Instant::now();
    let answer = timeout(left, answer).await;
    memory::waited(start.elapsed());
    match answer {
        Ok(answer) => answer,
        Err(_) if change => Err(RingerError::Lost),
        Err(_) => Err(RingerError::NotThere),
    }
}

/// The ringer, as long as the request may wait for it.
pub(super) struct Patient(pub Arc<dyn Ringer>);

#[async_trait]
impl Ringer for Patient {
    async fn read(&self, said: &str) -> Result<Reading, RingerError> {
        waits(false, self.0.read(said)).await
    }
    async fn say(&self, said: &str) -> Result<u32, RingerError> {
        waits(true, self.0.say(said)).await
    }
    async fn state(&self) -> Result<State, RingerError> {
        waits(false, self.0.state()).await
    }
    async fn names(&self) -> Result<HashMap<u32, String>, RingerError> {
        waits(false, self.0.names()).await
    }
    async fn ringing(&self) -> Result<Vec<Ring>, RingerError> {
        waits(false, self.0.ringing()).await
    }
    async fn snoozed(&self) -> Result<Vec<Snoozed>, RingerError> {
        waits(false, self.0.snoozed()).await
    }
    async fn stop(&self, ring: u32) -> Result<(), RingerError> {
        waits(true, self.0.stop(ring)).await
    }
    async fn snooze(&self, ring: u32) -> Result<(), RingerError> {
        waits(true, self.0.snooze(ring)).await
    }
    async fn stop_snooze(&self, alarm: u32) -> Result<(), RingerError> {
        waits(true, self.0.stop_snooze(alarm)).await
    }
    async fn switch_off(&self, alarm: u32) -> Result<(), RingerError> {
        waits(true, self.0.switch_off(alarm)).await
    }
    async fn stop_timer(&self, timer: u32) -> Result<(), RingerError> {
        waits(true, self.0.stop_timer(timer)).await
    }
}
