# Clock, the assistant: implementation plan (part 3 of 3)

**Goal:** "Set a timer for 10 minutes", "wake me at 7", "stop the alarm", "snooze", "what alarms do I have" and "cancel it" on the home screen, without a network and without a model.

**Architecture:** agentd looks at each request after its other fixed phrases. A small, strict gate decides whether the sentence is for Clock at all. A sentence that sets something goes to `pikko-ringer`, the one place that knows those phrases; one it doesn't understand goes on as it does today. Everything that changes something is a `clock.*` tool, so the permissions, the history and "Asks first" hold for it too. The answer to a client that can draw it is rows; everybody else gets words, without names.

**Tech stack:** Rust 2024 (tokio, zbus, regex, serde), GTK4 for the shell, Preact + TypeScript for the home screen.

**Spec:** [2026-12-17-clock-design.md](../design/2026-12-17-clock-design.md), "The assistant", approved. Parts 1 and 2: [ringer](2026-12-17-clock-ringer.md), [window](2026-12-17-clock-window.md).

## Global constraints

Those of the other two plans hold here too. And for this part:

- A name of an alarm or a timer is read only to show it at this computer, unlocked, or to find the one a person named. It never reaches a model, a log, the history, an event, a phone or the lock screen.
- The assistant switches off and stops. It never deletes.
- `clock.*` tools are not in `INVOCABLE` (apps and other agents can't call them) and are in no standing job's scope. A phone reaches them by asking, like any request.
- `core` also builds on the Mac, where there is no ringer: without one everything is as today.
- New answers only go to clients that say they can show them (`accept`), and what is left out of JSON stays left out for older ones.

## Review focus

1. A sentence that is for something else is swallowed: "make a timer app", "play jazz for 10 minutes", "my alarm at 7 didn't ring". (Task 2)
2. "Stop" while music plays and nothing rings. It stays what it is today. (Task 3)
3. "Cancel it" after something else was asked, from another device, or on the lock screen about an alarm that was set before. It must never switch off the wrong one. (Task 3)
4. The ringer is missing, slow, or restarts between the question and the answer. Nothing is set twice, and "I can't tell" is said when it can't be known. (Tasks 3 and 4)
5. A name in what is sent to the model, in the history, in an event or on the lock screen. (Tasks 3 and 5)
6. "Turn off" on an old row, after the alarm was changed or its number was given to another one. (Task 6)

---

### Task 1: The ringer says what it would do

**Files:** Modify `desktop/ringer/src/service.rs`, `desktop/apps-core/src/clock/{keeper,phrases,words}.rs`. Create `core/pikko-agent/tests/data/ringer/{state,ringing,snoozed,reading}.json`.

**Interfaces, produces:** on the bus
- `Read(s) -> s`, a `Reading { alarm, title, when }` as JSON, for example `{"alarm":true,"title":"7:00","when":"Weekdays"}`: what `Say` would do, without doing it and without the name. The same errors as `Say`.
- `Snoozed() -> s` and `StopSnooze(u)`: "stop the alarm" while it is snoozed. Switching a repeating alarm off would silence its next days too.
- The sentences also know "for" before a day and "to" before a length: "set an alarm for Monday at 6", "set the timer to 5 minutes".

- [ ] **Step 1: Failing tests.** Each kind of sentence is read and nothing is set by it; a name isn't in it; the errors of `Say`. What the ringer says is the same JSON as in the four files, which the assistant's tests read too, so the two sides can't drift apart.
- [ ] **Step 2:** Write it. **Step 3:** Commit "The ringer can say what a sentence means without doing it".

### Task 2: Which sentences are for Clock

**Files:** Create `core/pikko-agent/src/clock/{mod,gate}.rs`, `core/pikko-agent/tests/data/clock_sentences.json`.

**Interfaces, produces:** `gate::asked(text) -> Option<Asked>`; `enum Asked { Set, Stop, StopIt, CancelIt, End { what, off }, Named { what, which }, Snooze { usual }, List(Option<ClockKind>) }`.

- Setting: it begins with "wake me", "set an alarm", "start a timer" and the like, with "remind me to", "in" or "at", or with the thing itself ("10 minute timer"), and what stands behind "alarm" or "timer" belongs to it. A length or a time alone isn't enough here, as it is in Clock.
- The rest are whole sentences: "stop the alarm", "snooze", "cancel it", "what alarms do I have".

- [ ] **Step 1: Failing tests** from one table of sentences, read by three tests: the gate here, `clock::phrases` (what is handed over to be set is understood) and the home page (what it must not turn into a job card).
- [ ] **Step 2:** Write it. **Step 3:** Commit "The assistant knows which sentences are for Clock".

### Task 3: Doing it

**Files:** Create `core/pikko-agent/src/clock/{bus,memory,which}.rs`, `core/pikko-agent/src/tools/clock.rs`, `core/pikko-agent/tests/clock.rs`. Modify `service.rs`, `executor.rs`, `tool.rs`, `tier.rs`, `lock.rs`, `asker.rs`, `tests/invoke.rs`, `core/agentd/src/main.rs`.

**Interfaces, produces:** tools `clock.set {sentence}`, `clock.stop {}` and `clock.cancel {what, which}` for the model; `clock.snooze`, `clock.turn_off` and `clock.list` only for the fixed phrases (`Tool::for_model`). `Tool::own_undo`: a change that is taken back in its own place needs no restore point, so "Asks first" can ask and then do it. `Service::with_clock(Arc<Clock>)`. Hidden in debug builds: `agentd --fake-system --ringer`.

- "It" (`memory.rs`) is what the request before this one set, from the same asker, at most 10 minutes ago; on the lock screen only what was set there. Requests that a screen makes by itself don't count as "before this one". Fixed phrases run one after the other, so "cancel it" waits for a slow "set".
- Which one is meant (`which.rs`) is found by time, length, day or name, and never guessed: with several the answer is "Which one?" and their rows. One that rings or is snoozed is only stopped.
- The ringer's words are passed on. Missing: "Alarms aren't working right now." An answer that got lost after `Say`: "I can't tell whether that was set. Open Clock to see."
- [ ] **Step 1: Failing tests** with a pretend ringer: every sentence above, on this computer, from a phone and while locked; missing, slow, and lost in the middle; two at once; a tainted request and safe mode ask first; exactly what the model is sent while alarms have names, and that no name is in the history, the events or the words for a phone.
- [ ] **Step 2:** Write it. **Step 3:** Commit "The assistant sets alarms and timers, and takes them back".

### Task 4: Rows in the answer

**Files:** Modify `core/pikko-ipc/src/lib.rs`, its `tests/compat.rs`, `core/pikko-cli`, `core/pikko-link`, `desktop/app-host/src/{agentcard.rs,apps/files/mod.rs}`, `desktop/shell-core/src/dock.rs`.

**Interfaces, produces:** `Response::ClockRows { message, rows: Vec<ClockRow>, place }`, `ClockRow { id, kind, title, when, on, name }`; `accept: ["clock_rows"]` and the feature `clock_rows`.

- [ ] **Step 1: Failing tests** of the JSON, also without a name. **Step 2:** Write it. **Step 3:** Commit "An answer can be rows of alarms and timers".

### Task 5: The lock screen

**Files:** Modify `desktop/ui/src/surfaces/lock/index.tsx`, its test and pictures, `desktop/docker/session-tests/t_lock_ask.sh`.

- [ ] **Step 1:** The new line; setting a timer with a name while locked shows no name. **Step 2:** Commit "The lock screen says that it takes alarms and timers".

### Task 6: The home screen

**Files:** Modify `desktop/bridge/src/{call,event,home,lib}.rs`, `desktop/ui/src/gen/`, `desktop/shell/src/{assistant.rs,host/home.rs,services/apps.rs}`, `desktop/shell-core/src/control.rs`, `desktop/ui/src/surfaces/home/{model.ts,index.tsx,home.css}`, `desktop/ui/tests/{home,a11y}.spec.ts`.

**Interfaces, produces:** event `home_clock {message, rows, place}`; call `home_clock_act {id, kind, title, act}` with `act` "change" or "turn_off". "Change" starts `pikko-app clock --alarm <id>`; the shell adds the number and nothing else.

- [ ] **Step 1: Failing tests:** the row with the time, the days and the sentence; both buttons by mouse and keyboard; "Turned off" afterwards; the ringer's words when it is gone; "wake me every weekday at 7" is an alarm and "every weekday at 7 sort my downloads" is still a job; names with markup stay text; no axe finding; 200 % text.
- [ ] **Step 2:** Write it. **Step 3:** Commit "Alarms and timers are rows on the home screen".

### Task 7: The real thing

**Files:** Create `desktop/docker/session-tests/t_ask_clock.sh`.

- [ ] **Step 1:** In the real desktop with the real ringer and agentd: ask for a short timer on the home screen, see its row, see it ring, say "stop"; "wake me at 7", then "cancel it"; "Turn off" on a row; locked: set one, no list.
- [ ] **Step 2:** On the PC at the final commit: formatting, clippy, the tests of every crate that was touched, the page tests, and the desktop tests that share this code.
