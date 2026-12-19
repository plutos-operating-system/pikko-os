use std::time::{Duration, Instant};

/// Timing policy. A zero duration means never.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdlePolicy {
    pub screen_off_battery: Duration,
    pub screen_off_power: Duration,
    pub lock_after_off: Duration,
}

impl Default for IdlePolicy {
    fn default() -> Self {
        Self {
            screen_off_battery: Duration::from_secs(300),
            screen_off_power: Duration::from_secs(600),
            lock_after_off: Duration::from_secs(60),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleInput {
    ScreenIdle,
    Resumed,
    Tick,
    Inhibited(bool),
    Locked(bool),
    OnBattery(bool),
    /// An alarm or a timer rings.
    Ring,
    /// The lock covers the screens, or there is nothing to lock ([`IdleAction::CoverFirst`]).
    Covered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleAction {
    ScreenOff,
    ScreenOn,
    Lock,
    /// Something rings behind dark screens that go with a lock: ask for the lock, and step with
    /// [`IdleInput::Covered`] as soon as it covers them.
    CoverFirst,
}

#[derive(Debug, Clone)]
pub struct IdleMachine {
    policy: IdlePolicy,
    on_battery: bool,
    inhibited: bool,
    locked: bool,
    screen_off: bool,
    /// Something rang: the dark screens come on once the lock covers them.
    on_when_covered: bool,
    lock_at: Option<Instant>,
}

impl IdleMachine {
    pub fn new(p: IdlePolicy) -> Self {
        Self {
            policy: p,
            on_battery: false,
            inhibited: false,
            locked: false,
            screen_off: false,
            on_when_covered: false,
            lock_at: None,
        }
    }

    /// What the shell registers with ext-idle-notify for the current power source.
    pub fn screen_off_timeout(&self) -> Option<Duration> {
        let d = if self.on_battery {
            self.policy.screen_off_battery
        } else {
            self.policy.screen_off_power
        };
        (!d.is_zero()).then_some(d)
    }

    pub fn step(&mut self, i: IdleInput, now: Instant) -> Vec<IdleAction> {
        match i {
            IdleInput::OnBattery(b) => self.on_battery = b,
            IdleInput::Inhibited(b) => self.inhibited = b,
            IdleInput::Locked(b) => {
                self.locked = b;
                if b {
                    self.lock_at = None;
                }
            }
            IdleInput::ScreenIdle => {
                if self.inhibited || self.screen_off || self.screen_off_timeout().is_none() {
                    return vec![];
                }
                self.screen_off = true;
                if !self.locked && !self.policy.lock_after_off.is_zero() {
                    self.lock_at = Some(now + self.policy.lock_after_off);
                }
                return vec![IdleAction::ScreenOff];
            }
            IdleInput::Resumed => {
                self.lock_at = None;
                return self.screens_on();
            }
            IdleInput::Ring => {
                // Dark screens mean that the lock is due, asked for or in place, unless the
                // policy never locks.
                if self.screen_off && (self.locked || !self.policy.lock_after_off.is_zero()) {
                    self.lock_at = None;
                    self.on_when_covered = true;
                    return vec![IdleAction::CoverFirst];
                }
                return self.screens_on();
            }
            IdleInput::Covered => {
                if self.on_when_covered {
                    return self.screens_on();
                }
            }
            IdleInput::Tick => {
                if let Some(at) = self.lock_at
                    && now >= at
                {
                    self.lock_at = None;
                    if !self.locked {
                        return vec![IdleAction::Lock];
                    }
                }
            }
        }
        vec![]
    }

    fn screens_on(&mut self) -> Vec<IdleAction> {
        self.on_when_covered = false;
        if std::mem::take(&mut self.screen_off) {
            vec![IdleAction::ScreenOn]
        } else {
            vec![]
        }
    }
}
