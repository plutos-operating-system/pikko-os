use pikko_signin_core::idle::*;
use std::time::{Duration, Instant};

fn s(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn screen_off_after_5_min_on_battery() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::OnBattery(true), t);
    assert_eq!(m.screen_off_timeout(), Some(s(300)));
    m.step(IdleInput::OnBattery(false), t);
    assert_eq!(m.screen_off_timeout(), Some(s(600)));
}

#[test]
fn lock_one_minute_after_screen_off() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    assert_eq!(
        m.step(IdleInput::ScreenIdle, t),
        vec![IdleAction::ScreenOff]
    );
    assert_eq!(m.step(IdleInput::Tick, t + s(59)), vec![]);
    assert_eq!(m.step(IdleInput::Tick, t + s(60)), vec![IdleAction::Lock]);
}

#[test]
fn resume_within_the_minute_cancels_lock() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(
        m.step(IdleInput::Resumed, t + s(10)),
        vec![IdleAction::ScreenOn]
    );
    assert_eq!(m.step(IdleInput::Tick, t + s(120)), vec![]);
}

#[test]
fn inhibited_never_screen_off() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::Inhibited(true), t);
    assert_eq!(m.step(IdleInput::ScreenIdle, t), vec![]);
    assert_eq!(m.step(IdleInput::Tick, t + s(600)), vec![]);
}

#[test]
fn already_locked_does_not_lock_again() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::Locked(true), t);
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(m.step(IdleInput::Tick, t + s(120)), vec![]);
}

#[test]
fn zero_means_never() {
    let p = IdlePolicy {
        screen_off_battery: Duration::ZERO,
        screen_off_power: Duration::ZERO,
        lock_after_off: Duration::ZERO,
    };
    let mut m = IdleMachine::new(p);
    let t = Instant::now();
    assert_eq!(m.screen_off_timeout(), None);
    assert_eq!(m.step(IdleInput::ScreenIdle, t), vec![]);
    assert_eq!(m.step(IdleInput::Tick, t + s(10_000)), vec![]);

    let p = IdlePolicy {
        lock_after_off: Duration::ZERO,
        ..IdlePolicy::default()
    };
    let mut m = IdleMachine::new(p);
    assert_eq!(
        m.step(IdleInput::ScreenIdle, t),
        vec![IdleAction::ScreenOff]
    );
    assert_eq!(m.step(IdleInput::Tick, t + s(10_000)), vec![]);
}

#[test]
fn lock_fires_once() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(m.step(IdleInput::Tick, t + s(60)), vec![IdleAction::Lock]);
    assert_eq!(m.step(IdleInput::Tick, t + s(61)), vec![]);
    assert_eq!(m.step(IdleInput::Tick, t + s(500)), vec![]);
}

// When something rings, the screens come on. It never keeps the computer open longer than it
// would have been: the lock that goes with dark screens covers them first.

fn never_locks() -> IdlePolicy {
    IdlePolicy {
        lock_after_off: Duration::ZERO,
        ..IdlePolicy::default()
    }
}

#[test]
fn a_ring_with_the_screens_on_changes_nothing() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    assert_eq!(m.step(IdleInput::Ring, t), vec![]);
    assert_eq!(
        m.step(IdleInput::ScreenIdle, t + s(1)),
        vec![IdleAction::ScreenOff]
    );
    assert_eq!(m.step(IdleInput::Tick, t + s(61)), vec![IdleAction::Lock]);
}

#[test]
fn a_ring_locks_first_when_a_lock_was_due() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(
        m.step(IdleInput::Ring, t + s(10)),
        vec![IdleAction::CoverFirst]
    );
    // That was the lock: no other one comes.
    assert_eq!(m.step(IdleInput::Tick, t + s(120)), vec![]);
    assert_eq!(
        m.step(IdleInput::Covered, t + s(121)),
        vec![IdleAction::ScreenOn]
    );
}

#[test]
fn a_ring_waits_for_a_lock_that_was_only_just_asked_for() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(m.step(IdleInput::Tick, t + s(60)), vec![IdleAction::Lock]);
    assert_eq!(
        m.step(IdleInput::Ring, t + s(60)),
        vec![IdleAction::CoverFirst]
    );
}

#[test]
fn a_ring_on_a_locked_computer_shows_the_lock() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    m.step(IdleInput::Tick, t + s(60));
    m.step(IdleInput::Locked(true), t + s(61));
    assert_eq!(
        m.step(IdleInput::Ring, t + s(600)),
        vec![IdleAction::CoverFirst]
    );
    assert_eq!(
        m.step(IdleInput::Covered, t + s(600)),
        vec![IdleAction::ScreenOn]
    );
    // The screens go off again as ever, and there is nothing left to lock.
    assert_eq!(
        m.step(IdleInput::ScreenIdle, t + s(1200)),
        vec![IdleAction::ScreenOff]
    );
    assert_eq!(m.step(IdleInput::Tick, t + s(1300)), vec![]);
}

#[test]
fn a_ring_does_not_lock_a_computer_that_never_locks() {
    let mut m = IdleMachine::new(never_locks());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    assert_eq!(
        m.step(IdleInput::Ring, t + s(600)),
        vec![IdleAction::ScreenOn]
    );
}

#[test]
fn a_ring_waits_for_a_lock_made_by_hand_where_nothing_locks_by_itself() {
    let mut m = IdleMachine::new(never_locks());
    let t = Instant::now();
    m.step(IdleInput::Locked(true), t);
    m.step(IdleInput::ScreenIdle, t + s(1));
    assert_eq!(
        m.step(IdleInput::Ring, t + s(600)),
        vec![IdleAction::CoverFirst]
    );
}

#[test]
fn a_key_turns_the_screens_on_while_a_ring_waits_for_the_lock() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    m.step(IdleInput::Ring, t + s(10));
    assert_eq!(
        m.step(IdleInput::Resumed, t + s(11)),
        vec![IdleAction::ScreenOn]
    );
    // The lock that comes after it finds them on, and off again as ever.
    assert_eq!(m.step(IdleInput::Covered, t + s(12)), vec![]);
    m.step(IdleInput::ScreenIdle, t + s(700));
    assert_eq!(m.step(IdleInput::Covered, t + s(701)), vec![]);
}

#[test]
fn a_second_ring_asks_for_the_lock_again() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    for n in [10, 20] {
        assert_eq!(
            m.step(IdleInput::Ring, t + s(n)),
            vec![IdleAction::CoverFirst]
        );
    }
    assert_eq!(
        m.step(IdleInput::Covered, t + s(21)),
        vec![IdleAction::ScreenOn]
    );
    assert_eq!(m.step(IdleInput::Covered, t + s(22)), vec![]);
}

#[test]
fn a_lock_without_a_ring_leaves_the_screens_dark() {
    let mut m = IdleMachine::new(IdlePolicy::default());
    let t = Instant::now();
    m.step(IdleInput::ScreenIdle, t);
    m.step(IdleInput::Tick, t + s(60));
    assert_eq!(m.step(IdleInput::Covered, t + s(61)), vec![]);
}
