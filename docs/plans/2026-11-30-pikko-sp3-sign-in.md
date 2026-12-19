# Pikko sign-in and first impressions (sub-project 3) Implementation Plan

**Goal:** A person meets Pikko from the first pixel: a Pikko boot menu and boot splash (with the disk-password prompt), a greetd greeter, a lock screen that can answer a few safe asks, per-user first-run setup, Pikko's own polkit and keyring prompts, and switching users.

**Architecture:** `pikko-lock` and `pikko-greeter` are separate small Rust + GTK4 processes. Each shows a WebKitGTK page through the shared web host (extracted from SP1's shell) and takes every password in a native GTK field placed over the page. PAM, greetd, logind, polkit and gnome-keyring stay Ubuntu's. First-run, the polkit agent and the keyring prompter live inside `pikko-shell` and reuse its native prompt card. Pure logic (idle, lock reconciliation, user lists, first-run state) sits in a GTK-free crate that also tests on macOS. One small Linux crate, `pikko-login`, is the only reader of the logind session and of AccountsService; the lock, the greeter and the shell all use it.

**Tech Stack:**
- **Rust:** 1.93.1, edition 2024, and SP1's `gtk4` 0.11, `webkit6` 0.6, `gtk4-layer-shell` 0.9, `zbus` 6, `ts-rs` 12, `tokio` 1.54. New: `gtk4-session-lock` 0.5.0 (crates.io, 21 Nov 2026), `greetd_ipc` 0.10.3, `pam-client` 0.5.0, `secrecy` 0.10.3, `async-trait` 0.1, `chrono` 0.4, `zbus-polkit-agent` 0.5.0 (spike-gated, Task 5).
- **UI:** SP1's TypeScript + Preact + esbuild + Playwright pins. Nothing new.
- **Ubuntu 26.04 ("resolute") packages, checked on packages.ubuntu.com on 29 Nov 2026:**
  - Lock: `libgtk4-layer-shell0` 1.3.0 and `libgtk4-layer-shell-dev` 1.3.0 (universe). See "Lock-screen ruling" below.
  - Greeter: `greetd` 0.10.3-5 (universe; ships `/etc/pam.d/greetd`, `/etc/pam.d/greetd-greeter`, `/etc/greetd/config.toml`), `accountsservice` 23.13.9, `orca` 50.1.2, `libpam0g-dev` 1.7.0.
  - Polkit and keyring: `polkitd` 127-2ubuntu1.1 (ships `polkit-agent-helper-1`, socket-activated by `polkit-agent-helper.socket`), `libpolkit-agent-1-0` 127, `gnome-keyring` 50.0-1 (depends on `gcr` 3.41.2-6, whose `gcr-prompter` and the D-Bus names `org.gnome.keyring.SystemPrompter` and `org.gnome.keyring.PrivatePrompter` we replace), `gir1.2-gcr-3` 3.41.2.
  - Boot: `plymouth` 24.004.60, `plymouth-label` and `plymouth-label-ft`, `plymouth-x11` (same version); `grub-efi-amd64-bin` / `grub-efi-arm64-bin` / `grub-pc-bin` 2.14, `grub-emu` 2.14 (amd64 only, universe).
  - Test rig: `qemu-system-x86` 10.2.1 (+ `qemu-system-arm` on arm64 hosts), `ovmf` and `qemu-efi-aarch64` 2025.11, `xorriso` 1.5.6, `xvfb` 21.1.22 (universe), `wayland-utils` 1.3.0 (universe), plus SP1's rig packages.
- **Not in resolute:** `libgtk4-session-lock0`. Not needed (see ruling).

**Spec:** `docs/design/2026-11-30-pikko-desktop-core.md`: sections 2, 5, 6.4, 7, 8, 9.1 (all), 9.2.15, 10.3, 11, 12, 13. Main design `docs/design/2026-11-27-pikko-os-design.md`: 7.4, 8.6. Sub-project 1's plan `docs/plans/2026-11-30-pikko-shell-core.md` supplies the names used here. Boards: `prototype/interface/project/{Lock,Main,Control}.dc.html` (design data only; never load their Google Fonts link). Brand: `brand/README.md` and `brand/png/`.

## Decisions applied (30 Nov)

Founder answers:
- **Shared computer-control code merges into main now; SP2 M0 starts at once.** Nothing in this plan waits for SP2. Task 12 no longer calls computer control at all (SP2's guard reads `LockedHint` itself and stops its own session), and Task 22 still publishes `SystemPromptOpen` and the `PromptRegistry` for SP2 to read (Cross-plan request 5).
- **On-device local AI model is later and in no plan.** Removed from this plan: agentd `LocalModel` and `ModelStatus`, `LocalModels`, `FakeModels`, `model_waiter`, the download choices, the progress bar and the wait-for-Wi-Fi test. First-run keeps one information screen that says "The on-device model arrives in an update. Pikko works without it." (R8, Tasks 3, 18 to 20).
- **Office-fidelity check (Office for the web plus OnlyOffice):** no SP3 task opens an Office file. No change.
- **Hardware.** The 8 GB reference laptop is used in the M1 and M4 founder runs for what a VM cannot show (lid close, real screen-off, real boot, a real memory reading). The spare Windows PC and the webcam PC are not used in SP3: the importer is SP6 and camera sign-in is phase 3 (the lock status line keeps the camera sentence out).
- **Mac is out of scope:** no Mac target or task here. macOS stays a place to run the pure-logic cargo tests, and UTM on the founder's Mac stays the VM host for founder runs.
- **App Store (SP7: Ubuntu archive, Snap Store and Flathub in one search; snapd only on the first Snap install):** nothing in SP3 installs or depends on snapd or Snap. No change.

Controller rulings:
- **Fast user switching** that proves unreliable at the VM run falls back to "Log out to switch". The fallback is built now as a tested mode so the M2 run flips one constant (R6; Tasks 3, 16, 17).
- **First-run inside `pikko-shell` (R2)**, **no guest tile in SP3 (R5)** and **Docker PAM with random per-run fixtures** (Global Constraints, Tasks 4 and 10) are accepted as written.
- **The display-manager change on the VM** is shown command by command at the M2 run, each one waiting for a yes (Task 17).

Builder-check gaps (`.superpowers/plan-checks/sp3-check.md`), all closed in this plan:
1. Hotplug while locked: Task 0 (rig helpers), Task 1 (finds the route), R17, Task 10 (fake monitor feed as the always-on test).
2. Logind session id: R16 and Task 4B (`pikko_login::session`), used by Tasks 10, 12, 22 and handed to Task 5.
3. What ends first-run: R18 (phases `Steps`, `Tour`, `Done`; the tour is not a screen), Tasks 3, 19, 20.
4. Who writes the "while you slept" start time: R19 (`lock-since`, written by `pikko-lock`), Tasks 2, 10, 11.
5. User list in the shell and the polkit rule: Task 4B (shared readers), R20 and Task 16.
6. Parallel start and shared files: Task 0 and the table below, plus Cross-plan requests 1 and 2.
7. First-run overlay in SP1's tests: Task 0 (`PIKKO_NO_FIRST_RUN=1` in `rig.env`), Task 19.
8. First-run on every output: R15 (covers every output; the page and native field are on the main one).

## Lock-screen ruling: how ext-session-lock is reached (evidence)

**Decision: use the `gtk4-session-lock` 0.5.0 crate against the C library Ubuntu already ships. Do not vendor and do not build C.**

- Ubuntu's source package `gtk4-layer-shell` 1.3.0-1 (universe) builds `libgtk4-layer-shell0`, `libgtk4-layer-shell-dev`, `libgtk4-session-lock-dev`, `gir1.2-gtk4sessionlock-1.0`. Since upstream 1.1 the session-lock functions live **inside** `libgtk4-layer-shell.so.1.3.0`, so there is no `libgtk4-session-lock0` runtime package. The `-dev` package holds only `gtk4-session-lock.h` and the `.gir`.
- The crate's `-sys` build script probes pkg-config `gtk4-layer-shell-0` (>= 1, features `v1_1`/`v1_2` raise it to 1.1/1.2). `libgtk4-layer-shell-dev` ships `gtk4-layer-shell-0.pc`, version 1.3.0. The default feature `v1_2` is satisfied.
- Crate: MIT, depends on `gtk4` 0.11, `gdk4` 0.11, `glib` 0.22 (the SP1 stack), rust-version 1.93. Its README: link `gtk4-layer-shell` before `libwayland-client`, and use the same `.so` for layer-shell and session-lock.
- labwc 0.9.3 (`src/session-lock.c`): if the locking client dies, the session stays locked and screens stay blank; a new `lock` request logs "replacing abandoned lock" and the new client gets `locked` with no unblank in between. Spec risk 6 is therefore expected to hold; Task 1 proves it in the rig, and Task 10 pins it.
- Residual risks, both tested in Task 1: link order when WebKit is in the same process (fallback `LD_PRELOAD=libgtk4-layer-shell.so.0` in the unit), and the crate being "passively maintained" (it is a thin generated wrapper; pin `=0.5.0`).

## Dependencies and parallel start

"SP1 Task N" means a task in `2026-11-30-pikko-shell-core.md`. **"Can start now"** means everything the task consumes already exists on branch `pikko-desktop` (SP1 Tasks 1 and 2, and the finished part of Task 3: the Docker rig, `pikko-ipc`, agentd where-tags, streamed Working, change ids, targeted undo, `HistoryItem.kind`) or is made by an earlier task of this plan that is also marked can start now. A task that needs unbuilt SP1 code says so and is not start-now.

Task 0 and Task 4B are inserted. All other numbers are unchanged because other plans quote them.

| Task | Consumes that is not on the branch yet | Can start now? |
|---|---|---|
| 0 Shared rig and workspace scaffolding | nothing | **Yes. Merge first and alone.** It is the only task that edits the workspace member list, `rig.Dockerfile`, `rig.env` and the shared parts of `rig.sh` |
| 1 Lock-screen spike | Task 0 | **Yes**, after Task 0 |
| 2 Signin-core: lock, idle, sleep, slept logic | Task 0 | **Yes**, after Task 0 |
| 3 Signin-core: greeter, first-run, switch logic | Task 2 (same crate and `lib.rs`) | **Yes**, after Task 2 lands |
| 4 `pikko-auth`: PAM and greetd | Task 0 | **Yes**, after Task 0 |
| 4B `pikko-login`: session, `LockedHint`, Accounts, live sessions | Tasks 0, 3 (`AccountsUser`) | **Yes**, after Tasks 0 and 3 |
| 5 `pikko-polkit`: agent core | Task 0 | **Yes**, after Task 0 |
| 6 Plymouth theme | nothing (own Docker image) | **Yes** |
| 7 GRUB theme | nothing (own Docker image) | **Yes** |
| 8 `pikko-branding` and `pikko-boot-theme` | Tasks 6, 7 | **Yes**, after 6 and 7 |
| 9 Extract `pikko-web-host`, native slots | SP1 Task 7 (bridge), Task 8 (host, scheme, views) | No. Lands right after SP1 Task 8 merges (Cross-plan request 2) |
| 10 `pikko-lock` host and PAM unlock | Tasks 1, 4, 4B, 9 | No (Task 9). Nothing else from SP1; the rig sets `XDG_SESSION_ID`, and SP1 Task 6 supplies it in the real session |
| 11 Lock screen UI | Tasks 2, 10; SP1 Task 5 (locked mode, for `t_lock_ask`), 8 (UI build), 9 (`AgentClient`, in `pikko-shell-core`), 12 (components) | No |
| 12 Shell lock manager (idle, sleep, Super+L) | Tasks 2, 4B, 10; SP1 Task 11 (Wayland worker), 12 (menu bar), 19 (notification store, `HoldReason`), 23 (swaylock stopgap it replaces) | No. SP1 Task 26 is not needed: tests turn Presenting on with a test hook |
| 13 M1 VM run | Tasks 9 to 12 | No |
| 14 Greeter app | Tasks 3, 4, 4B, 9; SP1 Task 6 (`pikko-session`), 10 (wallpaper) | No |
| 15 Greeter UI, greeter labwc mode, `pikko-greeter` package | Task 14; SP1 Task 12 (components), 15 (package CI) | No |
| 16 Switch user | Tasks 3, 4B, 10, 12, 15; SP1 Task 12 (menu bar), 29 (power flow) | No |
| 17 M2 VM run | Tasks 14 to 16 | No |
| 18 agentd: spending cap and text-size tool | SP1 Task 5 (locked mode, `SetCloudKey`); SP1 Task 3 finished | No (edits the same agentd files as SP1 Task 5; start after it merges) |
| 19 First-run host in the shell | Tasks 3, 9, 18; SP1 Task 8, 13 (dock, `Shell1`), 17 (secret prompt) | No |
| 20 First-run UI and tour | Task 19; SP1 Task 12, 13 | No |
| 21 M3 VM run | Tasks 18 to 20 | No |
| 22 Native prompt card and polkit agent in the shell | Tasks 4B, 5, 12; SP1 Task 17 (secret prompt), 23 (stopgap it removes) | No |
| 23 Keyring prompter | Task 22 | No |
| 24 M4 VM run | Tasks 6 to 8, 22, 23 (and 13, 17 for the repeated items) | No |

**Shared files, so parallel worktrees do not collide:**
- After Task 0, Tasks 1, 2, 4, 5, 6 and 7 write only to their own new directories. Task 1 also changes the hotplug part of `rig.sh` and `labwc-test/rc.xml`, which no other Part A task touches. Order inside a crate: 2 then 3 then 4B; 6 and 7 then 8.
- **Bridge lane** (`desktop/bridge/src/{surface,call,event}.rs`): one task at a time, in the order 9, 10, 11, 14, 16, 19, 20. Each only appends variants.
- **Shell lane** (`desktop/shell/src/main.rs`, `dbus_shell.rs`): one at a time, in the order 12, 16, 19, 22, 23.
- **agentd lane** (`core/pikko-agent/src/{service,router,tier}.rs`): Task 18 after SP1 Task 5.
- **Task 9 and SP1 Task 8:** the controller does not start SP1 Tasks 9 to 14 until Task 9 has merged, or SP1 Task 8 has built the host as `pikko-web-host` directly (Cross-plan request 2). Implementers do not ask; the controller sequences.

Later sub-projects: SP2's computer-control guard reads `LockedHint` (Task 12 sets it before the lock starts) and stops its own session on lock, and reads Task 22's `PromptRegistry`. SP4 adds Bluetooth pairing to the prompt card and the Settings pages for idle timing and lock options. SP6 calls `pikko-boot-theme` and owns the real image, the display-manager choice, recovery entry, snapshots and the importer that first-run step 5 waits for.

## Global Constraints

- **Repo hygiene:**
  - No Claude attribution anywhere: no `Co-Authored-By` trailer, no credit in any file, commit message or PR text.
  - No `CLAUDE.md` or `.claude/` in the repository.
  - Never `--no-verify`.
  - The `test-hooks` feature is never built into a package (`strings` check, as SP1 Task 15).
- **Secrets never enter web code:**
  - Every password, PIN and API key is typed into a native GTK field drawn above the web view (greeter, lock, polkit, keyring, OpenRouter key). The text goes straight to PAM, greetd, polkit's helper, gcr or agentd.
  - No web DOM may contain `<input type=password>`. No password crosses the bridge, a log, an event or a state file. Fields are cleared right after reading.
  - Test passphrases in the rig are generated per run and never committed. Nobody types a password in a plan step; the founder types his own in VM runs.
- **No free-form commands:** Pikko processes start programs only from fixed lists with fixed argv. The new fixed entries are `/usr/libexec/pikko/pikko-lock`, `/usr/libexec/pikko/pikko-greeter`, `/usr/bin/pikko-session` (the greeter's only session), `/usr/bin/orca`, and the D-Bus `StartUnit` of `pikko-lock.service` (user bus) and `pikko-greeter-switch.service` (system bus), nothing else. No call from a web page takes a path, command or URL.
- **Indicator honesty:** only agentd's reports set the colour; neutral until agentd names the route; "Assistant off" when agentd is down. The lock screen never shows a cloud indicator because agentd allows no cloud while locked.
- **No network from shell or app UI:** CSP `default-src pikko:; connect-src 'none'`, no inline scripts, navigation away refused, no `file://`, no pop-ups, no WebGL or media, ephemeral storage, no developer tools in release builds. Greeter and lock use the same host code, so the same rules.
- **Safety rules 4 and 5 (spec 5.3):** locked means locked (agentd limits asks, including no cloud and no approval cards); the lock and greeter surfaces carry fixed layer namespaces `pikko-lock` and `pikko-greeter` so SP2 can treat them as protected; Pikko system prompts report themselves open through `org.pikkoos.Shell1.SystemPromptOpen`.
- **Privacy (spec 5.2):** lock and greeter hide other apps' notification text and show only a count. Nothing reports home. Crash notices stay on the computer. Clipboard and notification history stay in memory.
- **Never unlock as a fallback.** Any failure while locked leaves the screen covered.
- **One source for the logind session:** every process that needs its logind session (hint, lock requests, the polkit subject) gets it from `pikko_login::session::own_session` (R16). Nobody calls `/org/freedesktop/login1/session/self`.
- **Secret size:** no secret longer than 511 bytes reaches PAM or greetd (PAM's own limit is 512). An over-long paste counts as a wrong password and is never truncated.
- **Memory (spec 8):** greeter 0 after sign-in (it exits); lock 0 at rest; first-run, prompts and the polkit and keyring agents add nothing at rest beyond one small D-Bus object each. WebKit: no disk cache, `CacheModel::DocumentViewer`, memory-pressure limit 150 MB, ephemeral network session, one shared web process per host process. Everything else is created only when opened and freed when closed. SP1's gate (shell + compositor <= 300 MB) must stay green; this plan adds a lock-screen measurement that is recorded, not gated.
- **Style:** coral `#FF8A66`, sky `#9FD3FF`, ink `#0B1520`, peach `#FFE2BE`, mist `#EAF0F5`; Sora headings, Inter interface, IBM Plex Mono labels and numbers; 2 px sky `:focus-visible` outline; the Ask-bubble mark; never look like a web page (no scroll bars, no text selection on buttons, no browser right-click menu, no white flash).
- **Timing defaults (spec 9.1.5):** screen off after 300 s on battery or 600 s on power; lock 60 s after the screen goes off.
- **Packaging:** `pikko-greeter` holds greeter, lock, greetd config; `pikko-branding` holds the Plymouth and GRUB themes; `pikko-desktop` loses `swaylock` and `lxpolkit`. Packages never change the display manager or touch a home folder. Upgrades never restart a running session.
- **Testing reality:** implementers have Docker only (no GUI, no GPU, no KVM) plus macOS for pure-logic cargo tests. Each task says where its commands run. Founder-present runs (UTM on the founder's Mac, x86_64 emulation where an image is involved, and his 8 GB reference laptop for what a VM cannot show: lid, real boot, real memory) are separate tasks run by the controller with the founder present, never by implementers.

## Review Focus

1. **Lock integrity under abuse:** the locker is killed, the shell is killed, or a monitor is plugged in while locked. Expected: screens stay covered, a new locker takes over, a new output is covered at once, nothing ever unlocks, and `LockedHint` stays true. Pinned in Task 10 (`killed_locker_leaves_screen_covered_and_next_locker_takes_over`, `fake_monitor_add_gets_a_window_at_once`, and `output_added_while_locked_is_covered_at_once` when Task 1 finds a way to plug an output while locked) and Task 12 (`shell_restart_while_locked_restarts_missing_locker`). If the rig cannot plug an output while locked (R17), the compositor half of hotplug is pinned only by the M1 VM run.
2. **Idle while the person is watching a video or presenting:** the screen must not blank or lock when an app holds a Wayland idle inhibitor, a logind `idle` inhibitor, or Presenting is on. Pinned in Task 12 (`idle_inhibitor_blocks_screen_off_and_lock`).
3. **Odd password input:** empty field, 10,000-character paste, Tamil text, trailing spaces, double Enter while PAM takes 3 s, Caps Lock on. Expected: empty is not submitted; a paste over 511 bytes is a wrong password with no PAM call (PAM's limit is 512 bytes and a truncated password must never be tried); exactly one PAM attempt per submit; other text reaches PAM unchanged; the UI never freezes; Caps Lock shows a plain warning. Pinned in Task 10 (`empty_password_is_not_submitted`, `oversized_paste_is_wrong_without_pam`, `double_enter_runs_one_pam_attempt`, `non_ascii_password_reaches_pam_unchanged`) and Task 4 (`tamil_passphrase_round_trips`, `oversized_secret_is_wrong_and_never_truncated`).
4. **First-run interrupted** (power cut, shell killed mid-step or mid-tour, user quits half-way, key typed then Skip or Back). Expected: it resumes at the same step next sign-in (or at the tour chip when the steps were finished), a key that was not saved is gone, and no key ever reaches the state file. Pinned in Task 19 (`shell_killed_mid_step_resumes_at_same_step`, `shell_killed_during_tour_resumes_the_tour_without_overlay`, `state_file_never_contains_the_key`).
5. **Sleep or lid close before the lock is up:** expected: sleep waits for the screen to be covered (up to 4 s, under logind's 5 s default), and resume shows the lock, never the desktop. Pinned in Task 12 (`sleep_waits_for_covered_then_releases_inhibitor`, `sleep_released_after_timeout_and_lock_still_requested`).

---

## Rulings (my call; each is listed again in the final reply)

- **R1 Lock screen via the shipped C library** (above).
- **R2 First-run is a full-screen surface of `pikko-shell`, not `pikko-app`.** The spec says "a `pikko-app` shown full screen", but `pikko-app` is built in SP5 and first-run must exist at M3. The shell already owns the bridge, the native key field and agentd. The surface is freed when first-run ends. Accepted by the controller, 30 Nov.
- **R3 UI on every screen while locked** (identical page per output). The compositor chooses which lock surface gets the keyboard. Cost is paid only while locked; one shared web process.
- **R4 Greeter UI on the first output only;** other outputs get native wallpaper (greeter uses an exclusive-keyboard layer surface, which is deterministic).
- **R5 No Guest tile in SP3.** Spec 9.1.6 puts guest sessions in phase 3. The greeter has a `guest_enabled` flag that stays false. Accepted by the controller, 30 Nov.
- **R6 Switch user = lock this session, start a second greetd on the next VT, pick a user.** Verified only in VM (Task 17). The controller accepted the fallback in advance: if fast switching proves unreliable at the VM run, the menu item becomes **Log out to switch** (apps close, with the warning the log-out flow already shows). The fallback is built now as a tested mode (`SwitchMode`, Tasks 3 and 16), so the M2 run flips one constant and waits for no new design.
- **R7 "While you slept" shows only what exists today:** an updates card from `/var/log/dpkg.log`, counting only upgrades since this lock began (R19). "Unfinished made things" and weather cards wait for agentd's phase 2 and weather tool; their providers return nothing until then.
- **R8 First-run steps** that agentd cannot do yet are handled honestly. The spending cap needs one new agentd request (Task 18). The on-device model is later and in no plan (founder, 30 Nov): the Model step is an information screen that says "The on-device model arrives in an update. Pikko works without it.", with no choices, no download and no state. Step 5 "bring things over" is hidden until `/usr/libexec/pikko/pikko-import` exists (SP6). Step 4 stores the location choice only; nothing calls the network.
- **R9 `pikko-boot-theme enable|disable`** (POSIX sh, reversible, dry-run first) switches Plymouth and GRUB; SP6's `pikko-convert` calls it. SP3 does not set `GRUB_DISTRIBUTOR` (image-only, SP6).
- **R10 Greeter runs the constant argv `pikko-session`.** The `pikko-preview` session file stays for the GDM path.
- **R11 Spending cap presets are USD** (`$2`, `$5`, `$10`, default `$5`, matching agentd's `PIKKO_MONTHLY_CAP_USD` default) because agentd's cap is `cap_usd_per_month`.
- **R12 Forgot-password steps** include "Open a terminal from Pikko recovery and type `passwd` and your user name", because there is no back door and recovery arrives in SP6; the step list is a constant so SP6 can refine it.

- **R16 One way to find the logind session.** `pikko_login::session::own_session` (Task 4B) takes `$XDG_SESSION_ID` (SP1 Task 6 imports it into the systemd user manager, so user units like `pikko-lock.service` and `pikko-shell.service` inherit it with no `EnvironmentFile` line), falls back to `Manager.GetUser(uid)` then `Display`, then resolves the object path with `Manager.GetSession`. It refuses a session of another uid or a remote session. `/org/freedesktop/login1/session/self` is never used: it resolves only for a process inside the session scope, and user units are not. The same id is the polkit `unix-session` subject (Task 5 takes it as an argument). The rig's logind mock exports only `session/_3`, so a `self` call fails the test.
- **R17 Plugging an output while the session is locked.** labwc ignores compositor keybinds while an ext-session-lock is active, so SP1's keybind route (W-A-F2 and friends) may not work then. Task 1 settles it in this order: (a) the `allowWhenLocked="yes"` attribute on the test keybinds, if `labwc-config(5)` in the rig image has it; (b) any other route that makes labwc create a real `wl_output` without a keybind; (c) none. The result is `RIG_HOTPLUG_LOCKED=keybind|other|none` in `rig.env`. With `none`, rig hotplug tests print `SKIP:` and Task 10's fake monitor feed pins the handler; the M1 VM run covers the compositor half. `none` is not a stop for Task 1. Only a failed takeover, an unblank, or a missing global is.
- **R18 What ends first-run.** First-run has phases `Steps`, `Tour` and `Done`. The wizard has five screens at most (Where, Key, Model information, Privacy, Bring over; Key is hidden for "This device only", Bring over without an importer; "n of m" counts what is shown). Finishing the last screen with Next or Skip moves to `Tour`: the overlay closes and the dock shows the chip. The tour is not a screen. Only `FirstRunTourDone` (a first reply card or dismissing the chip) sets `Done`. A shell killed during the steps resumes at the same step; killed during the tour it resumes the tour with no overlay.
- **R19 "While you slept" start time.** `pikko-lock` writes `$XDG_STATE_HOME/pikko/lock-since` (default `~/.local/state`) once, when the session first becomes covered, as the logind session id and the local time. A takeover locker finds the file and keeps it; unlock removes it. A missing file, another session's id, a future time or garbage means `since = now`, so the card is empty rather than listing old upgrades. The page re-reads every 60 s while locked. (This replaces the earlier `last-unlock` wording; a time of last unlock would include hours the person was using the computer.)
- **R20 Switch-user polkit rule.** Rule file `/usr/share/polkit-1/rules.d/50-pikko-greeter-switch.rules`; system unit `/usr/lib/systemd/system/pikko-greeter-switch.service`. "Interactive user" means uid 1000 to 60000 inclusive (Ubuntu's `login.defs` defaults, the same range `merge_users` uses) or the user `pikko-greeter`. The package test fails if the container's `/etc/login.defs` disagrees with the rule's constants.

## Part A · Start now (no sub-project 1 code needed)

### Task 0: Shared rig and workspace scaffolding (inserted; merge first, alone)

Several start-now tasks used to edit the same four files. This task edits them once so Tasks 1, 2, 4, 5, 6 and 7 can run in parallel worktrees. It adds no product code. **Runs in:** Docker rig (and `cargo metadata` on macOS).

**Files:**
- Modify: `desktop/Cargo.toml` (members `lock-probe`, `signin-core`, `auth`, `login`, `polkit`; `[workspace.dependencies]` pins for every new crate in the Tech Stack, including `gtk4-session-lock = "=0.5.0"`), `desktop/docker/rig.Dockerfile`, `desktop/docker/rig/rig.env`, `desktop/docker/rig/rig.sh`, `desktop/docker/rig/selftest.sh`.
- Create: stub crates `desktop/{lock-probe,signin-core,auth,login,polkit}/{Cargo.toml,src/lib.rs}` (`lock-probe` has `src/main.rs`; no dependencies yet, so each task fills in only its own `Cargo.toml`), `desktop/docker/session-tests/run.sh`, `desktop/docker/rig/logind_mock.py`, `desktop/docker/rig/accounts_mock.py`.

**Interfaces:**
- **Consumes:** SP1 Task 1's rig (`rig.sh`, `rig.env`, `rig-run.sh`, `selftest.sh`).
- **Produces:**
  - `rig.Dockerfile` gains every rig package this plan needs, once: `libgtk4-layer-shell-dev`, `wayland-utils`, `libpam0g-dev`, `libpam-modules`, `libgcr-base-3-dev`, `gir1.2-gcr-3`, `python3-dbusmock` and `python3-dbus` if absent; the directory `/etc/pikko-test` owned by `ubuntu`, the PAM service `/etc/pam.d/pikko-test` (`auth required pam_exec.so expose_authtok quiet /usr/local/libexec/pikko-test-auth`, `account required pam_permit.so`) and `/usr/local/libexec/pikko-test-auth`, which exits 0 only if the typed text equals the contents of `/etc/pikko-test/passphrase`. Tests write a fresh random passphrase there each run; nothing is committed.
  - `desktop/docker/session-tests/run.sh [NAME…]`: runs each `t_NAME.sh` (all `t_*.sh` with no argument), prints `PASS NAME`, `FAIL NAME` or `SKIP NAME reason` (a test prints a line starting `SKIP:` and exits 0), and ends with `ALL SESSION TESTS PASSED` or a non-zero exit. This is the contract SP1 Task 6 spells out; SP1 Task 6 reuses this file (Cross-plan request 1).
  - `rig.env` gains `PIKKO_NO_FIRST_RUN=1` (so SP1's session tests never meet the first-run overlay; Task 19's tests `unset` it) and, later by Task 1, `RIG_HOTPLUG_LOCKED`. `rig_up` also exports `XDG_SESSION_ID=3` (the id the logind mock gives the rig's session) and a fresh `XDG_STATE_HOME=$RIG_RUNTIME/state`, and `rig_down` unsets both.
  - `rig.sh`: `rig_mock_start_file PATH BUS_NAME` starts a python3-dbusmock template from a file on the private system bus (`rig_mock_start` only takes built-in template names) and logs calls to `$RIG_OUT/mock-<name>.calls`.
  - `logind_mock.py`: `org.freedesktop.login1` with `GetSession`, `GetUser`, `ListSessions`, `ListInhibitors`, `Inhibit` (returns a pipe's write end; the mock watches the read end and logs `InhibitorClosed <what>` when the client closes it), `ActivateSession`, `TerminateSession`, `PowerOff`, `Reboot`, `Suspend`; session objects only at `/org/freedesktop/login1/session/_<id>` (the rig session is `_3`, user `ubuntu`, class `user`, seat `seat0`, `Display` of the user) with `Id`, `User`, `Seat`, `Class`, `Remote`, `State`, `Active`, `LockedHint`, `SetLockedHint`, signal `Lock`; and signal `PrepareForSleep`. It has **no** `session/self`. Helpers `AddSession`, `Emit` through dbusmock. Every call is logged with its object path.
  - `accounts_mock.py`: `org.freedesktop.Accounts` with `ListCachedUsers` and user objects (`UserName`, `RealName`, `IconFile`, `Locked`, `SystemAccount`, `Uid`), plus an `AddUser` helper.
- [ ] **Step 1: Failing checks** (extend `selftest.sh`): `run_sh_reports_pass_fail_and_skip`; `logind_self_path_does_not_exist` (a call on `session/self` fails); `set_locked_hint_is_logged_with_its_path_and_changes_the_property`; `inhibit_fd_close_is_logged`; `accounts_lists_cached_users`; `rig_env_defaults_to_no_first_run`; `rig_down_unsets_xdg_state_home`; and `cargo build --manifest-path desktop/Cargo.toml --workspace` builds the stubs.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/rig/selftest.sh`. Expected: FAIL.
- [ ] **Step 3:** Implement. Rebuild the rig image once and note the new tag in the commit body.
- [ ] **Step 4:** Rerun, plus the whole of SP1's existing selftest and `shellcheck` on the shell scripts. Expected: all PASS.
- [ ] **Step 5: Commit** `desktop: shared rig additions, mocks and workspace stubs for the sign-in work`.

### Task 1: Lock-screen spike: ext-session-lock in the rig

Closes the ruling's open risks with evidence and settles how the rig plugs an output while locked (R17). **Runs in:** Docker rig. **Needs:** Task 0.

**Files:**
- Modify: `desktop/lock-probe/{Cargo.toml,src/main.rs}` (Task 0's stub; `publish = false`, never packaged).
- Create: `desktop/docker/session-tests/t_lockprobe.sh`.
- Modify: `desktop/docker/rig/{rig.sh,rig.env,labwc-test/rc.xml}` (only the hotplug route; the helpers `rig_output_names` and `rig_shot_output` already exist in SP1 Task 1's `rig.sh`).

**Interfaces:**
- **Consumes:** `rig_up`, `rig_output_add`, `rig_output_remove`, `rig_output_names`, `rig_shot`, `rig_shot_output`, `rig_pixel`, `rig_key`, `rig_type`, `rig_wait` from `rig.sh` (all on the branch); `rig.env`; Task 0's packages and `run.sh`.
- **Produces:**
  - `lock-probe --with-webkit` / `--plain`: locks the session with `gtk4_session_lock::Instance` (`new`, `lock`, `connect_locked`, `connect_monitor`, `assign_window_to_monitor`, `unlock`), one ink window per monitor with a `gtk::PasswordEntry`; prints `LOCKED`, `FAILED`, `UNLOCKED`. `--with-webkit` also creates a `webkit6::WebView` so the link order is exercised. `lock-probe --window` shows an ordinary coral toplevel (to prove a new client cannot appear over the lock).
  - `RIG_HOTPLUG_LOCKED=keybind|other|none` in `rig.env` (R17), and `rig_output_add`/`rig_output_remove` working while locked when it is not `none`. Helper `rig_require_hotplug_locked` prints `SKIP: no way to plug an output while locked` and exits 0 when it is `none`.
  - A written finding in the commit body: link order result, labwc takeover result, hotplug route, idle and power globals.
- [ ] **Step 1: Write `t_lockprobe.sh` first** with these checks:
  - `lock_succeeds_plain_and_with_webkit`: both modes print `LOCKED`; `rig_pixel` at (100,100) is `#0B1520`.
  - `killed_locker_keeps_screen_covered`: `kill -9` the probe; the pixel is still ink; then `lock-probe --window` starts and the pixel at the window's centre is not coral.
  - `second_locker_takes_over`: start `lock-probe --plain` again; it prints `LOCKED`, then `rig_type` into it works.
  - `keybind_works_while_locked` (route probe): with the probe locked, `rig_output_add HEADLESS-2` makes `rig_output_names` list it. Pass or fail decides `RIG_HOTPLUG_LOCKED` (Step 3).
  - `output_added_while_locked_is_covered` (`rig_require_hotplug_locked` first): after `rig_output_add HEADLESS-2` while locked, `rig_shot_output s2 HEADLESS-2` has an ink pixel at (100,100) within 1 s, after the probe's `connect_monitor` fires.
  - `output_removed_while_locked_keeps_the_rest_covered` (same guard): `rig_output_remove HEADLESS-2`; HEADLESS-1 is still ink.
  - `globals_present`: `wayland-info` lists `ext_session_lock_manager_v1`, `ext_idle_notifier_v1` and `zwlr_output_power_manager_v1`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_lockprobe`. Expected: FAIL (probe missing).
- [ ] **Step 3: Implement the probe.** If `--with-webkit` makes `lock()` print `FAILED` or crash, rerun with `LD_PRELOAD=/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH)/libgtk4-layer-shell.so.0` and record which is needed; put the needed environment in `rig.env` with a comment. **Hotplug route (R17):** check `labwc-config(5)` in the rig image for `allowWhenLocked`; if present add `allowWhenLocked="yes"` to every test keybind in `labwc-test/rc.xml` and set `RIG_HOTPLUG_LOCKED=keybind`; if `keybind_works_while_locked` still fails try one other route (record it, set `other`); otherwise set `none`. The hotplug tests then skip, which is not a stop. **If takeover fails or the screen unblanks after the kill, or a global is missing: stop and report to the controller** (spec risk 6). Never add an unlock fallback.
- [ ] **Step 4:** Rerun. Expected: `PASS lockprobe` (hotplug lines may `SKIP` only when the route is `none`), `ALL SESSION TESTS PASSED`; `shellcheck` clean, and SP1's `selftest.sh` still passes.
- [ ] **Step 5: Commit** `desktop: session-lock spike proves gtk4-session-lock on Ubuntu's libgtk4-layer-shell`.

### Task 2: `pikko-signin-core`, lock and idle logic

**Runs in:** macOS and Docker (pure Rust). **Needs:** Task 0.

**Files:**
- Modify: `desktop/signin-core/{Cargo.toml,src/lib.rs}` (Task 0's stub; add `chrono`).
- Create: `desktop/signin-core/src/{idle.rs,lockview.rs,sleep.rs,slept.rs}`.
- Test: `desktop/signin-core/tests/{idle.rs,lockview.rs,sleep.rs,slept.rs}`.

**Interfaces:**
- **Produces:**
  - `idle`:
    - `pub struct IdlePolicy { pub screen_off_battery: Duration, pub screen_off_power: Duration, pub lock_after_off: Duration }`, `Default` = 300 s, 600 s, 60 s. A zero duration means never.
    - `pub enum IdleInput { ScreenIdle, Resumed, Tick, Inhibited(bool), Locked(bool), OnBattery(bool) }`, `pub enum IdleAction { ScreenOff, ScreenOn, Lock }`.
    - `pub struct IdleMachine`; `fn new(p: IdlePolicy) -> Self`; `fn step(&mut self, i: IdleInput, now: Instant) -> Vec<IdleAction>`; `fn screen_off_timeout(&self) -> Option<Duration>` (what the shell registers with ext-idle-notify for the current power source).
  - `lockview` (the shell's reconciliation with logind and systemd; it never clears the hint):
    - `pub struct LockView { pub hint: bool, pub unit_active: bool, pub covered: bool }`; `pub enum LockCmd { SetHint(bool), StartUnit, ResetFailedThenStartUnit }`.
    - `pub fn on_request(v: &LockView) -> Vec<LockCmd>`; `pub fn reconcile(v: &LockView) -> Vec<LockCmd>`.
  - `sleep`:
    - `pub const SLEEP_LOCK_WAIT: Duration = Duration::from_secs(4);`
    - `pub enum SleepInput { PrepareForSleep(bool), Covered(bool), Tick }`, `pub enum SleepCmd { RequestLock, ReleaseInhibitor, TakeInhibitor }`.
    - `pub struct SleepGate`; `fn new() -> Self`; `fn step(&mut self, i: SleepInput, now: Instant) -> Vec<SleepCmd>`.
  - `slept`:
    - `pub enum SleptKind { Updates, Unfinished, Weather }`, `pub struct SleptCard { pub kind: SleptKind, pub text: String }`.
    - `pub fn updates_card(dpkg_log: &str, since: chrono::NaiveDateTime, restart_needed: bool) -> Option<SleptCard>`: counts distinct packages with an `upgrade` line after `since` (log times are local). Text: `"{n} updates installed. Nothing needs a restart."`, `"1 update installed. Nothing needs a restart."`, or `"{n} updates installed. Restart to finish."`; `None` for zero.
    - `pub fn held_text(n: u32) -> Option<String>`: `None` for 0, `"1 notification is waiting."`, `"{n} notifications are waiting."`.
    - `pub fn since_file(session_id: &str, at: NaiveDateTime) -> String` (the content of `lock-since`, R19: the id, a newline, `%Y-%m-%dT%H:%M:%S`, a newline) and `pub fn parse_since(file: &str, session_id: &str, now: NaiveDateTime) -> NaiveDateTime`: the file's time when the id matches and the time is not after `now` and not more than 30 days before it; otherwise `now`.
- [ ] **Step 1: Failing tests:**
  - `idle`: `screen_off_after_5_min_on_battery` (`screen_off_timeout()` = 300 s with `OnBattery(true)`, 600 s with `false`); `lock_one_minute_after_screen_off` (`ScreenIdle` gives `[ScreenOff]`; `Tick` at +59 s gives `[]`; at +60 s gives `[Lock]`); `resume_within_the_minute_cancels_lock` (`Resumed` gives `[ScreenOn]`, a later `Tick` gives `[]`); `inhibited_never_screen_off`; `already_locked_does_not_lock_again`; `zero_means_never`; `lock_fires_once`.
  - `lockview`: `request_when_unlocked_sets_hint_and_starts` (`[SetHint(true), StartUnit]`); `request_when_locked_and_unit_dead_resets_and_starts`; `request_when_locked_and_alive_is_noop`; `reconcile_restarts_missing_locker`; `reconcile_never_clears_the_hint` (property loop over all 8 `LockView` values: no output contains `SetHint(false)`).
  - `sleep`: `sleep_waits_for_covered_then_releases_inhibitor` (`PrepareForSleep(true)` uncovered gives `[RequestLock]`; `Covered(true)` gives `[ReleaseInhibitor]`); `already_covered_releases_at_once`; `sleep_released_after_timeout_and_lock_still_requested` (`Tick` at +4 s gives `[ReleaseInhibitor]` and no cancel of the request); `resume_retakes_inhibitor` (`PrepareForSleep(false)` gives `[TakeInhibitor]`).
  - `slept`: `counts_distinct_upgrades_since` (fixture log with five lines, two for one package, one before `since`: 3); `singular_text`; `restart_text`; `zero_is_none`; `held_text_cases`; `since_file_round_trips`; `since_of_another_session_is_now`; `future_or_ancient_or_garbage_since_is_now`.
- [ ] **Step 2:** Run `cargo test --manifest-path desktop/Cargo.toml -p pikko-signin-core`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun, plus `cargo clippy --manifest-path desktop/Cargo.toml -p pikko-signin-core --all-targets -- -D warnings`. Expected: PASS (on macOS too).
- [ ] **Step 5: Commit** `desktop: signin-core idle, lock reconciliation, sleep gate and while-you-slept logic`.

### Task 3: `pikko-signin-core`, greeter, first-run and switch logic

**Runs in:** macOS and Docker. **Needs:** Task 2 (same crate).

**Files:**
- Create: `desktop/signin-core/src/{users.rs,crash.rs,words.rs,firstrun.rs}`; add the four `pub mod` lines to `lib.rs`.
- Test: `desktop/signin-core/tests/{users.rs,crash.rs,firstrun.rs}`.

**Interfaces:**
- **Produces:**
  - `users`:
    - `pub struct AccountsUser { pub uid: u32, pub name: String, pub real_name: String, pub icon: Option<PathBuf>, pub locked: bool, pub system: bool }`.
    - `pub struct LoginUser { pub uid: u32, pub name: String, pub display: String, pub avatar: Option<PathBuf>, pub signed_in: bool }`.
    - `pub fn merge_users(accounts: Option<Vec<AccountsUser>>, passwd: &str, login_defs: &str, live_uids: &[u32]) -> Vec<LoginUser>`: uses Accounts when `Some`; otherwise parses `passwd` for UIDs in `UID_MIN..=UID_MAX` from `login_defs` (defaults 1000..=60000) whose shell isn't `nologin` or `false`. Drops locked and system accounts. `display` = real name, else user name; control characters stripped, 64 chars max. Sorted case-insensitively by `display`.
    - `pub enum GreeterView { NoUsers, Single(LoginUser), Many(Vec<LoginUser>) }`; `pub fn view(users: Vec<LoginUser>, guest_enabled: bool) -> GreeterView` (`guest_enabled` is ignored in SP3 and covered by a test so the flag exists).
    - `pub enum SwitchMode { Fast, LogOut }`; `pub const SWITCH_MODE: SwitchMode = SwitchMode::Fast;` (the one constant the M2 run flips if fast switching is unreliable, R6); `pub struct SwitchItem { pub label: &'static str, pub closes_apps: bool }`; `pub fn switch_item(mode: SwitchMode, users: &[LoginUser]) -> Option<SwitchItem>`: `None` with fewer than two users; `Fast` gives `("Switch user", false)`; `LogOut` gives `("Log out to switch", true)`.
  - `crash`:
    - `pub struct Marker { pub uid: u32, pub mtime: u64 }`; `pub const CRASH_NOTICE: &str = "Your last session stopped unexpectedly. Your files are safe.";`
    - `pub fn crash_notice(markers: &[Marker], live_uids: &[u32], acked: &BTreeMap<u32, u64>) -> Option<(u32, u64)>`: a marker with no live session and `mtime` newer than `acked[uid]`. (The session writes a marker at start and removes it on clean exit; the greeter records `acked`.)
  - `words`:
    - `pub const FORGOT_STEPS: [&str; 2] = ["Ask someone who has an administrator account on this computer to set a new password for you in Settings.", "If no one else can, restart, choose Pikko recovery from the start-up menu, open a terminal there, and type passwd followed by your user name."];`
    - `pub enum GreeterPower { Sleep, Restart, ShutDown }`; `pub fn power_denied_words(a: GreeterPower, others: &[String]) -> String` = `"Other people are signed in ({names}). Sign in as one of them to {restart|shut down}."` (Sleep never needs it).
  - `firstrun` (R18):
    - `pub enum FirstRunStep { Where, Key, Model, Privacy, BringOver }` (this order). `Model` is an information screen: no choice, no state.
    - `pub enum FirstRunPhase { Steps, Tour, Done }`; `pub enum AiPlaces { DeviceOnly, DeviceAndCloud }`.
    - `pub struct FirstRunState { pub version: u32 /*1*/, pub phase: FirstRunPhase, pub step: FirstRunStep, pub places: Option<AiPlaces>, pub key_saved: bool, pub cap_usd: Option<u32>, pub location_for_weather: Option<bool>, pub skipped: Vec<FirstRunStep> }`. It has no field that can hold a key.
    - `pub struct Availability { pub importer: bool }`; `pub fn steps(a: &Availability, places: Option<AiPlaces>) -> Vec<FirstRunStep>` (`Key` absent for `DeviceOnly`, `BringOver` only when `importer`). The screen counter "n of m" is the position in this list.
    - `fn next(&mut self, a: &Availability)`, `fn back(&mut self, a: &Availability)`, `fn skip(&mut self, a: &Availability)` (records the step in `skipped`, then moves on). All three step over absent steps; leaving `Where` with `DeviceOnly` records `Key` in `skipped` (R15). `next` or `skip` on the last shown step sets `phase = Tour`, never `Done`.
    - `fn tour_done(&mut self)` sets `phase = Done` and is the only thing that does. `fn overlay_wanted(&self) -> bool` (phase is `Steps`) and `fn tour_wanted(&self) -> bool` (phase is `Tour`).
    - `pub fn to_json(&self) -> String`, `pub fn load(s: &str) -> FirstRunState`: corrupt JSON gives a fresh state at `Where` in `Steps`; a `version` above 1 gives `Done` (never re-run for a newer file).
- [ ] **Step 1: Failing tests:**
  - `users`: `accounts_service_down_falls_back_to_passwd`; `locked_and_system_accounts_hidden`; `no_real_name_uses_user_name`; `tamil_and_long_names_kept_and_capped` (64 chars, no panic on a multi-byte boundary); `control_chars_stripped`; `one_user_is_single`; `zero_users_is_no_users`; `signed_in_flag_from_live_uids`; `guest_flag_ignored_in_sp3`; `uid_range_from_login_defs`; `switch_hidden_with_one_user`; `fast_mode_label_and_no_app_closing`; `log_out_mode_label_warns_apps_close`.
  - `crash`: `marker_without_live_session_shows_notice`; `live_session_marker_is_ignored`; `acked_marker_not_shown_twice`; `newer_marker_shows_again`.
  - `words`: `power_denied_lists_names`; `sleep_is_never_denied`.
  - `firstrun`: `importer_absent_hides_bring_over`; `device_only_hides_key_and_records_it_skipped`; `step_count_follows_hidden_steps` (3, 4 and 5 shown for the combinations); `skip_records_and_advances`; `back_from_first_stays`; `back_steps_over_hidden_steps`; `next_on_last_step_enters_tour_not_done`; `skip_on_last_step_enters_tour`; `tour_done_is_the_only_way_to_done`; `tour_phase_survives_json_round_trip`; `corrupt_json_restarts_in_steps`; `future_version_is_done`; `json_has_no_secret_fields` (serialised keys are exactly the struct's field names).
- [ ] **Step 2:** Run `cargo test --manifest-path desktop/Cargo.toml -p pikko-signin-core`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun and clippy as in Task 2. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: signin-core user list, crash notice, forgot-password words and first-run state`.

### Task 4: `pikko-auth`: PAM and the greetd client

**Runs in:** Docker rig (links `libpam`). **Needs:** Task 0 (workspace stub, PAM fixture, packages).

**Files:**
- Modify: `desktop/auth/{Cargo.toml,src/lib.rs}` (Task 0's stub; Linux only, the crate is `#![cfg(target_os = "linux")]`).
- Create: `desktop/auth/src/{pam.rs,greetd.rs}`.
- Test: `desktop/auth/tests/{pam.rs,greetd.rs}`.

**Interfaces:**
- **Produces:**
  - `pub const MAX_SECRET_BYTES: usize = 511;` A longer secret is `Wrong` with no PAM call and no truncation (PAM's own limit is 512 bytes).
  - `pub enum AuthOutcome { Success, Wrong, TooManyTries, NeedsNewPassword, Unavailable }`.
  - `pub trait Authenticator: Send + Sync { fn authenticate(&self, user: &str, secret: secrecy::SecretString) -> AuthOutcome; }` (blocking; callers use a thread).
  - `pub struct PamAuth`; `PamAuth::new(service: &str) -> PamAuth`. Uses `pam-client` 0.5.0; the conversation answers `PromptEchoOff` with the secret, ignores or reports others, and calls `acct_mgmt` and `setcred(REFRESH)` after `authenticate`.
  - `pub fn map_pam(code: PamCode) -> AuthOutcome`, with `pub enum PamCode { Success, AuthErr, MaxTries, AcctExpired, NewAuthtokReqd, UserUnknown, Other(i32) }`.
  - `pub enum GreetdStep { Secret { prompt: String, echo: bool }, Info(String), Error(String), Authenticated }`.
  - `pub struct GreetdClient`: `fn connect_from_env() -> io::Result<Self>` (`GREETD_SOCK`), `fn connect(path: &Path) -> io::Result<Self>`, `fn create_session(&mut self, user: &str) -> io::Result<GreetdStep>`, `fn answer(&mut self, secret: Option<secrecy::SecretString>) -> io::Result<GreetdStep>` (a secret over `MAX_SECRET_BYTES` gives `InvalidInput` and sends nothing; the greeter treats that as a wrong password), `fn cancel(&mut self) -> io::Result<()>`, `fn start(&mut self, cmd: &[&str], env: &[&str]) -> io::Result<()>`. Wraps `greetd_ipc` 0.10.3.
  - Tests use Task 0's rig PAM service `pikko-test` and a random passphrase file written per test.
- [ ] **Step 1: Failing tests:**
  - `pam.rs` (each test writes a fresh random passphrase file; nothing is committed): `right_passphrase_succeeds`; `wrong_passphrase_is_wrong`; `empty_passphrase_is_wrong_not_panic`; `tamil_passphrase_round_trips` (a passphrase of Tamil letters plus a random suffix succeeds); `oversized_secret_is_wrong_and_never_truncated` (10,000 characters, and a 600-byte secret whose first 511 bytes are the right passphrase: both `Wrong`, within 5 s, and the PAM script was never run); `unknown_service_is_unavailable`; `maps_pam_codes` (every `PamCode` row).
  - `greetd.rs` against a scripted fake greetd on a temp `UnixListener`: `wrong_password_returns_error_then_new_session_possible`; `secret_prompt_then_authenticated_then_start_sends_exact_cmd`; `cancel_session_sent_on_drop_mid_auth`; `debug_output_never_shows_the_secret`; `connect_from_env_missing_is_error`; `oversized_secret_refused_before_sending`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh cargo test --manifest-path desktop/Cargo.toml -p pikko-auth`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun plus clippy. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: pikko-auth with PAM and greetd client and a rig PAM test stack`.

### Task 4B: `pikko-login`: the logind session, `LockedHint`, AccountsService and live sessions (inserted)

One small crate so the lock, the greeter and the shell never each guess a session id or re-read Accounts (R16, R20). **Runs in:** Docker rig (Task 0's logind and Accounts mocks). **Needs:** Tasks 0, 3.

**Files:**
- Modify: `desktop/login/{Cargo.toml,src/lib.rs}` (Task 0's stub; Linux only; `zbus` 6, `pikko-signin-core`).
- Create: `desktop/login/src/{session.rs,accounts.rs,sessions.rs}`, `desktop/docker/session-tests/t_login.sh`.
- Test: `desktop/login/tests/{session.rs,accounts.rs,sessions.rs}`.

**Interfaces:**
- **Consumes:** `pikko_signin_core::users::AccountsUser` (Task 3); `logind_mock.py`, `accounts_mock.py`, `XDG_SESSION_ID=3` (Task 0).
- **Produces:**
  - `session::SessionRef { pub id: String, pub path: zbus::zvariant::OwnedObjectPath }`.
  - `async fn own_session(conn: &zbus::Connection) -> zbus::Result<SessionRef>`: id from `$XDG_SESSION_ID`, else `Manager.GetUser(getuid())` then its `Display` session; then `Manager.GetSession(id)` for the path. It returns an error unless that session's `User` uid is `getuid()` and `Remote` is false. It never touches `session/self`.
  - `async fn set_locked_hint(conn, &SessionRef, on: bool) -> zbus::Result<()>`, `async fn locked_hint(conn, &SessionRef) -> zbus::Result<bool>`, and `fn locked_hint_stream(conn, &SessionRef) -> impl Stream<Item = bool>` (from `PropertiesChanged`).
  - `accounts::list(conn: &zbus::Connection) -> Option<Vec<AccountsUser>>` through `ListCachedUsers`; `None` when the service is absent or errors, so `merge_users` falls back to `/etc/passwd`.
  - `sessions::LiveSession { pub id: String, pub uid: u32, pub name: String, pub class: String, pub seat: Option<String>, pub active: bool }`; `async fn live(conn) -> zbus::Result<Vec<LiveSession>>` (from `ListSessions` and the session properties); `fn live_uids(&[LiveSession]) -> Vec<u32>` (class `user`, seat `seat0`, not closing); `fn session_of(&[LiveSession], uid: u32) -> Option<&LiveSession>`.
- [ ] **Step 1: Failing tests** (`t_login.sh` runs `cargo test -p pikko-login` against the mocks):
  - `uses_xdg_session_id_and_never_self` (the mock log has `GetSession("3")` and no call on `session/self`; a direct call on `session/self` fails in the mock);
  - `falls_back_to_user_display_when_env_unset`;
  - `refuses_a_session_of_another_uid`; `refuses_a_remote_session`;
  - `set_locked_hint_calls_the_exact_session_path` (log shows `SetLockedHint` on `/org/freedesktop/login1/session/_3`);
  - `locked_hint_stream_reports_changes`;
  - `accounts_lists_cached_users`; `accounts_service_absent_is_none`;
  - `live_uids_only_user_class_on_seat0`; `session_of_finds_the_live_session`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_login`. Expected: FAIL.
- [ ] **Step 3:** Implement. agentd reads the user's `Display` session (SP1 Task 5); on a greetd login `own_session` is that same session, and Task 13 confirms it on the VM.
- [ ] **Step 4:** Rerun plus clippy. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: pikko-login reads the logind session, Accounts and live sessions in one place`.

### Task 5: `pikko-polkit`: the authentication agent core

Spike-gated on `zbus-polkit-agent` 0.5.0 (zbus ^6, `systemd` ^0.11, young crate). **Runs in:** Docker rig (private system bus). **Needs:** Task 0.

**Files:**
- Modify: `desktop/polkit/{Cargo.toml,src/lib.rs}` (Task 0's stub).
- Create: `desktop/polkit/src/{agent.rs,helper.rs}`.
- Create: `desktop/docker/rig/polkit_authority_mock.py` (started with `rig_mock_start_file`; a `python3-dbusmock` template for `org.freedesktop.PolicyKit1.Authority` recording `RegisterAuthenticationAgent`, `UnregisterAuthenticationAgent`, `AuthenticationAgentResponse2`) and `desktop/docker/rig/polkit_begin.py` (calls `BeginAuthentication` on the agent).
- Test: `desktop/polkit/tests/agent.rs`, `desktop/docker/session-tests/t_polkit_core.sh`.

**Interfaces:**
- **Produces:**
  - `pub struct PromptRequest { pub action_id: String, pub message: String, pub icon_name: String, pub caller_pid: Option<u32>, pub details: BTreeMap<String, String> }` (the cookie is not in it).
  - `pub enum PromptAnswer { Password(secrecy::SecretString), Cancel }`.
  - `#[async_trait] pub trait PromptUi: Send + Sync { async fn ask(&self, req: &PromptRequest, retry_note: Option<&str>) -> PromptAnswer; fn close(&self); }`.
  - `#[async_trait] pub trait HelperRunner: Send + Sync { async fn verify(&self, uid: u32, cookie: &str, ui: &dyn PromptUi, req: &PromptRequest) -> HelperResult; }`, `pub enum HelperResult { Authenticated, Cancelled, Failed }`. `RealHelper` uses `zbus-polkit-agent`'s `PolkitAgentSession`; `FixtureHelper` (tests) checks a passphrase file.
  - `pub struct AgentOptions { pub session_id: String, pub allowed_caller_uid: u32 }` (production: the id from `pikko_login::session::own_session`, Task 22, and `0`).
  - `pub async fn serve(conn: &zbus::Connection, opts: AgentOptions, ui: Arc<dyn PromptUi>, helper: Arc<dyn HelperRunner>) -> zbus::Result<AgentHandle>`: exports `org.freedesktop.PolicyKit1.AuthenticationAgent` at `/org/pikkoos/PolicyKit1/AuthenticationAgent` on the **system** bus and calls `Authority.RegisterAuthenticationAgent((s a{sv}) unix-session subject with "session-id" = opts.session_id, locale "en_US.UTF-8", that object path)`. `BeginAuthentication` and `CancelAuthentication` from any sender whose uid is not `opts.allowed_caller_uid` (polkitd runs as root) get `org.freedesktop.DBus.Error.AccessDenied` and show nothing. `AgentHandle::unregister(self)`.
  - Identity choice: the current uid when listed; otherwise the first `unix-user`; `unix-group` entries are skipped.
  - Behaviour: after `Authenticated` the agent calls `Authority.AuthenticationAgentResponse2(uid, cookie, identity)` **before** returning from `BeginAuthentication`; cancel returns `org.freedesktop.PolicyKit1.Error.Cancelled`; `CancelAuthentication(cookie)` closes the prompt; a wrong password re-asks with `retry_note = "That password didn't work."` up to 3 times, then returns `Cancelled`; one prompt at a time, later requests queue in order.
- [ ] **Step 1: Failing tests** (rig, mock Authority, `FixtureHelper`):
  - `registers_unix_session_subject_and_object_path` (the subject's `session-id` is the one passed in);
  - `non_authority_caller_is_refused` (`allowed_caller_uid` set to a uid that is not the caller's: `AccessDenied`, no prompt);
  - `begin_authentication_asks_with_message_and_responds_before_returning` (the mock saw `AuthenticationAgentResponse2` before the call returned);
  - `cancel_returns_cancelled_error_and_no_response`;
  - `cancel_authentication_signal_closes_prompt`;
  - `wrong_password_retries_then_cancels_after_three`;
  - `second_request_waits_for_first`;
  - `picks_current_uid_over_other_admin`;
  - `unregisters_on_handle_drop`;
  - `cookie_and_password_absent_from_logs` (captured tracing output contains neither).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_polkit_core` (it starts the mock with `rig_mock_start_file` and runs `cargo test -p pikko-polkit`). Expected: FAIL.
- [ ] **Step 3: Implement.** Spike first: write `RealHelper` against `PolkitAgentSession`. If it cannot be compiled or driven (the real helper is socket-activated by systemd, so it cannot run in Docker anyway), keep it behind `HelperRunner`, cover it only in Task 24's VM run, and if the crate is unusable on resolute, implement the helper protocol directly (fixed helper path `/usr/lib/polkit-1/polkit-agent-helper-1`, as in polkit's `polkitagentsession.c`). Record the outcome in the commit body.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: polkit authentication agent core with a fixture helper`.

### Task 6: Plymouth theme (boot, shutdown, updates, disk-password prompt)

Covers 9.1.2. **Runs in:** Docker (Xvfb + Plymouth's X11 renderer). **Needs:** nothing (own image).

**Files:**
- Create: `os/plymouth/pikko/{pikko.plymouth,pikko.script}`, `os/plymouth/pikko/{mark.png,spark.png,box.png}` (cut from `brand/png/pikko-mark-on-dark-512.png`), `os/plymouth/test/{Dockerfile,run.sh,shot.sh}`.

**Interfaces:**
- **Produces:**
  - Script theme `Pikko` (`ModuleName=script`, `ImageDir=/usr/share/plymouth/themes/pikko`, `ScriptFile=…/pikko.script`).
  - Look: solid ink `#0B1520`; the Ask-bubble mark centred; a spark that pulses (opacity 0.55 to 1.0 over 1.6 s). Shutdown and reboot modes show the mark with no pulse.
  - Text appears only when slow: after `SLOW_AFTER_S = 4` seconds in the splash, a fixed phrase in Inter-like `plymouth-label` text: `"Checking your disk, this can take a minute"` when the status string starts with `fsck`, `"Finishing an update"` when `Plymouth.GetMode()` is `updates`. Raw Plymouth messages are never printed.
  - Disk-password prompt: Plymouth's own prompt drawn by `Plymouth.SetDisplayPasswordFunction`: a rounded box `box.png` under the mark, a label "Enter your disk password" and one bullet per typed character; a wrong try (`prompt` called again with a bullet count of 0) shows "That didn't work. Try again." The text is typed into Plymouth itself, never into any Pikko code.
- [ ] **Step 1: Write `run.sh` first.** In an Ubuntu 26.04 container (run as root; this test image only) with `plymouth plymouth-x11 plymouth-label plymouth-label-ft xvfb xdotool imagemagick fonts-inter` (`xdotool` types the keys, ImageMagick `import -window root` takes the screenshots): start `Xvfb :9 -screen 0 1280x800x24`, install the theme, then `plymouthd --mode=boot --no-daemon --debug --debug-file=$OUT/ply.log &`, `plymouth show-splash`, and assert:
  - `boot_splash_is_ink_with_mark`: the screenshot corner pixel is `#0B1520` and the centre 128 px square contains coral `#FF8A66` pixels;
  - `no_text_before_slow`: at 2 s the label area equals the ink colour;
  - `fsck_text_after_slow`: `plymouth update --status=fsck:sda1:40`, at 5 s the label area is not ink;
  - `password_prompt_draws_bullets`: `plymouth ask-for-password` then three `xdotool key` presses give three bullets (pixel count in the bullet row rises);
  - `updates_mode_phrase`: `plymouthd --mode=updates` shows the "Finishing an update" label after 5 s;
  - `script_has_no_errors`: `ply.log` has no line matching `script.*error`.
- [ ] **Step 2:** Run `docker build -f os/plymouth/test/Dockerfile -t pikko-plymouth-test . && docker run --rm pikko-plymouth-test`. Expected: FAIL (theme missing).
- [ ] **Step 3: Implement the theme.** If Plymouth's X11 renderer cannot run in Docker (record the exact error), reduce the Docker test to `script_has_no_errors` plus a headless `plymouthd --debug` load, say so in the commit body, and leave pixels to Task 24.
- [ ] **Step 4:** Rerun. Expected: `PLYMOUTH TEST OK`.
- [ ] **Step 5: Commit** `os: Pikko Plymouth theme with the disk-password prompt`.

### Task 7: GRUB theme, tested by booting GRUB in QEMU

Covers 9.1.1's look. **Runs in:** Docker (QEMU TCG, EFI on the container's own architecture; no KVM; slow, so the test polls rather than sleeps). **Needs:** nothing (own image).

**Files:**
- Create: `os/grub/pikko/{theme.txt,background.png,logo.png,select_*.png,icons/{pikko,ubuntu,windows,gnu-linux,recovery}.png}`, `os/grub/build-theme.sh` (runs `grub-mkfont` on `fonts-inter` and `fonts-sora` to `.pf2`; Inter and Sora are OFL; ship their licence texts), `os/grub/test/{Dockerfile,run.sh}`.

**Interfaces:**
- **Produces:**
  - Theme tokens: background ink `#0B1520`; menu title none; menu items in Inter 16, selected item coral `#FF8A66` bar with ink text; unselected mist `#EAF0F5`; the mark top centre; countdown label in Plex-free Inter. Class icons: `pikko`, `ubuntu`, `windows`, `gnu-linux`, `recovery`.
  - `build-theme.sh <outdir>` yields `theme.txt` + `.pf2` fonts + images in one folder, deterministic.
  - Test image: a `grub-mkrescue` ISO (xorriso) with `grub.cfg` that sets `theme=` and has entries "Pikko OS" (`--class pikko`), "Windows" (`--class windows`), "Pikko recovery" (`--class recovery`), timeout 30 s.
- [ ] **Step 1: Write `run.sh` first:** boot the ISO under `qemu-system-x86_64 -bios OVMF.fd` (or `qemu-system-aarch64 -M virt -bios QEMU_EFI.fd` on arm64 hosts) with `-display none -vga std` and a QMP socket; poll `screendump` every 5 s (up to 240 s, TCG is slow) until the menu is on screen (the background pixel is ink), then convert to PNG and assert:
  - `theme_background_is_ink`: pixel (5,5) is `#0B1520`;
  - `selected_row_is_coral`: a coral run exists in the menu column;
  - `three_entries_visible`: three text rows (row-colour scan) are present;
  - `down_arrow_moves_selection`: QMP `send-key down`, second screendump: the coral run moved by one row height;
  - `font_loaded`: the text rows of the three entries are drawn in the theme's font, not GRUB's fallback (the row-colour scan finds anti-aliased glyphs of the right height); GRUB's error text goes to its console, not the serial port, so there is no log check.
- [ ] **Step 2:** Run `docker build -f os/grub/test/Dockerfile -t pikko-grub-test . && docker run --rm pikko-grub-test`. Expected: FAIL.
- [ ] **Step 3: Implement** the theme and `build-theme.sh`.
- [ ] **Step 4:** Rerun. Expected: `GRUB THEME TEST OK`; `shellcheck os/grub/*.sh` clean.
- [ ] **Step 5: Commit** `os: Pikko GRUB theme, verified by booting GRUB in QEMU`.

### Task 8: `pikko-branding` package and `pikko-boot-theme`

Covers the "switched to Pikko's theme, Ubuntu's stays installed" row of 3.2 for SP6 to call. **Runs in:** Docker.

**Files:**
- Create: `os/branding/{pikko-boot-theme,debian/…}` (the package is built with `dpkg-deb` from a staging tree; arch `all`), `os/branding/test/{Dockerfile,run.sh}`.

**Interfaces:**
- **Consumes:** the Plymouth theme dir (Task 6) and `build-theme.sh` output (Task 7).
- **Produces:**
  - Package `pikko-branding` (Depends: `plymouth`, `plymouth-label`, `grub-common`; Recommends `fonts-inter`, `fonts-sora`): `/usr/share/plymouth/themes/pikko/`, `/usr/share/grub/themes/pikko/`, `/usr/sbin/pikko-boot-theme`. No maintainer scripts. Installing it changes nothing about the boot.
  - `pikko-boot-theme [--dry-run] enable|disable|status` (POSIX sh, run as root, idempotent):
    - `enable`: `update-alternatives --install /usr/share/plymouth/themes/default.plymouth default.plymouth /usr/share/plymouth/themes/pikko/pikko.plymouth 200` and `--set`; writes `/etc/default/grub.d/90-pikko.cfg` with `GRUB_THEME=/usr/share/grub/themes/pikko/theme.txt`, `GRUB_TIMEOUT_STYLE=menu`, `GRUB_TIMEOUT=5`, `GRUB_DEFAULT=saved`, and `GRUB_SAVEDEFAULT=true` only when `findmnt -no FSTYPE /boot` is not `btrfs` (my call: grubenv writes are unreliable on btrfs); then `update-initramfs -u` and `update-grub`. Nothing else is touched.
    - `disable`: removes the drop-in and the alternative, restores the previous alternative, regenerates.
    - `status`: prints `enabled` or `disabled`.
    - Every action is printed in plain words before it runs. `PIKKO_BOOT_THEME_NO_REGEN=1` skips the two regenerate commands (tests and `--dry-run`).
- [ ] **Step 1: Failing tests** (`run.sh`, in a container as root):
  - `dry_run_changes_nothing` (file tree hash before and after);
  - `enable_sets_alternative_and_drop_in` (`update-alternatives --query default.plymouth` shows the pikko path; the drop-in has exactly the five keys, four on btrfs);
  - `enable_twice_is_identical`;
  - `disable_restores_previous_alternative_and_removes_drop_in` (tree hash equals the start);
  - `status_reports_both_states`;
  - `package_has_no_maintainer_scripts_and_installs_clean` (`dpkg -i`, `dpkg -c`, `lintian` no errors, purge leaves `/etc/default/grub.d` untouched).
- [ ] **Step 2:** Run `docker build -f os/branding/test/Dockerfile -t pikko-branding-test . && docker run --rm pikko-branding-test`. Expected: FAIL.
- [ ] **Step 3:** Implement the script and package; `shellcheck` it.
- [ ] **Step 4:** Rerun. Expected: `BRANDING TEST OK`.
- [ ] **Step 5: Commit** `os: pikko-branding package and the reversible pikko-boot-theme helper`.

---

## Milestone M1 · Lock screen, idle, lock before sleep

### Task 9: Extract `pikko-web-host`, native slots and the password field

SP1 builds the web host inside `shell`. The greeter and lock need the identical loading rules, so this is a mechanical move plus two additions. **Needs:** SP1 Tasks 7 and 8. It lands right after SP1 Task 8 merges and SP1's later tasks rebase onto it; the controller sequences this (Cross-plan request 2: if SP1 Task 8 builds the host as `pikko-web-host` directly, this task shrinks to the slots, the password field and the bridge additions). **Runs in:** Docker rig.

**Files:**
- Create: `desktop/web-host/{Cargo.toml,src/lib.rs,src/{scheme.rs,view.rs,layer.rs,slots.rs,password.rs}}`; add to workspace.
- Modify: `desktop/shell/Cargo.toml` and `desktop/shell/src/main.rs` (use the crate; delete `desktop/shell/src/host/*`), `desktop/bridge/src/{surface.rs,call.rs,event.rs}`, `desktop/shell/src/test_hooks.rs` (adds `ShellTest1.DomInputTypes`).
- Test: `desktop/web-host/tests/slots.rs` (GTK needs a Wayland display, so `t_slots.sh` runs it after `rig_up`), `desktop/docker/session-tests/{t_skeleton.sh,t_noload.sh}` (SP1's, must still pass unchanged), `desktop/docker/session-tests/t_slots.sh`.

**Interfaces:**
- **Consumes:** SP1 Task 8's `scheme::register`, `ShellViews`, `bridge_attach`, `emit`, `layer_window`, `set_input_rects`; SP1 Task 7's `Surface`, `Call`, `Namespace`, `allowed`, `Event`.
- **Produces:**
  - The moved items keep their names and signatures, under `pikko_web_host::{scheme, view, layer}`.
  - `bridge`: `Surface` gains `Lock`, `Greeter`, `FirstRun`; `Namespace` gains `Lock`, `Greeter`, `FirstRun` (the prompt card is native and has no web surface). `Call` gains `SurfaceSetNativeSlot { slot: NativeSlot, rect: Rect }` (namespace `Surface`) with `pub enum NativeSlot { Password, Key }`. Permissions: `Lock` allows `{Surface, Lock}`; `Greeter` allows `{Surface, Greeter}`; `FirstRun` allows `{Surface, FirstRun}` only: the host, not the page, talks to agentd.
  - Test hook (`--features test-hooks`): `org.pikkoos.ShellTest1.DomInputTypes(surface: s) -> as` returns the `type` of every `<input>` in that surface's page (the lock, greeter and first-run tests read the same thing from their own `State()`).
  - `slots::NativeSlots`: `fn new(overlay: &gtk::Overlay) -> NativeSlots`; `fn place(&self, slot: NativeSlot, widget: &gtk::Widget, rect: Rect)` positions a native widget over the web view using margins and alignment, clamped to the window, re-placed on resize.
  - `password::PasswordField`: wraps `gtk::PasswordEntry` with accessible label "Password", a show-text toggle, Caps Lock detection; `fn connect_submit(&self, f: impl Fn(secrecy::SecretString) + 'static)` (Enter; an empty field does not call `f`; the entry text is cleared immediately after reading); `fn set_busy(&self, on: bool)` (insensitive while PAM runs); `fn caps_lock_on(&self) -> bool`; signal `caps-changed`.
- [ ] **Step 1: Failing tests:**
  - `slots.rs` (GTK, run by `t_slots.sh` after `rig_up`): `place_clamps_into_window`; `place_follows_resize`.
  - `t_slots.sh` with the test page: the page reports a slot rect through `surface_set_native_slot`; `rig_pixel` and the AT-SPI dump (`password text` role, name "Password") show the native entry at that rect; `DomInputTypes` has no `password`; `Lock` surface calling `net_wifi_list` is `NotAllowed(Net)`; empty submit does not fire; typed text is empty in the entry after submit.
  - SP1 `t_skeleton` and `t_noload` still pass.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_slots t_skeleton t_noload` and `rig-run.sh cargo test --manifest-path desktop/Cargo.toml -p pikko-bridge`. Expected: `t_slots` FAIL, the others PASS before the move.
- [ ] **Step 3:** Move the code, add the new items, regenerate ts-rs bindings.
- [ ] **Step 4:** Rerun everything above. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: extract pikko-web-host with native slots and the password field`.

### Task 10: `pikko-lock`: session-lock windows, PAM unlock and `LockedHint`

The lock process itself, with a plain test page. Content comes in Task 11. **Runs in:** Docker rig. **Needs:** Tasks 1, 4, 4B, 9.

**Files:**
- Create: `desktop/lock/Cargo.toml` (add `lock` to the workspace members; features `default = []`, `test-hooks`; depends on `pikko-web-host`, `pikko-auth`, `pikko-login`, `pikko-signin-core`, `pikko-shell-core` (for `AgentClient`, Task 11) and `gtk4-session-lock`).
- Create: `desktop/lock/src/{main.rs,session.rs,unlock.rs,dbus.rs,since.rs,test_hooks.rs}`.
- Create: `desktop/lock/data/{pikko-lock.service,pam.d/pikko-lock}` (installed by Task 15's package).
- Modify: `desktop/bridge/src/{call.rs,event.rs}`, `desktop/ui/src/surfaces/lock/index.tsx` (test page only).
- Test: `desktop/docker/session-tests/{t_lock.sh,t_lock_pam.sh}`.

**Interfaces:**
- **Consumes:** `pikko_web_host::{ShellViews or its successor, layer, slots::NativeSlots, password::PasswordField}` (Task 9); `pikko_auth::{Authenticator, PamAuth, AuthOutcome, MAX_SECRET_BYTES}` (Task 4); `pikko_login::session::{own_session, set_locked_hint}` (Task 4B); `pikko_signin_core::slept::since_file` (Task 2); `gtk4_session_lock::{Instance, is_supported}` (Task 1's pin); Task 0's `logind_mock.py`; `rig.env` flags (`XDG_SESSION_ID=3`, `XDG_STATE_HOME`, `RIG_HOTPLUG_LOCKED`).
- **Produces:**
  - `pikko-lock` at `/usr/libexec/pikko/pikko-lock`: locks the session; one window per monitor, each holding the lock page and its own `PasswordField`; layer namespace `pikko-lock`. A monitor that appears while locked gets a window at once. `session::MonitorSource` has two implementations behind one tested `reconcile`: GDK's monitor list (`connect_monitor`), and, under `test-hooks`, a FIFO `PIKKO_LOCK_FAKE_MONITORS` fed lines `add NAME` and `remove NAME` (R17). Exit code 0 only after PAM success and `unlock()`; code 2 when `lock()` fails or `is_supported()` is false; any signal or crash is non-zero.
  - Authentication: PAM service `pikko-lock` (`/etc/pam.d/pikko-lock`: `@include common-auth`, `@include common-account`) as the current user. The attempt runs on a worker thread; the field is busy meanwhile; one attempt at a time. Under `test-hooks`, `PIKKO_LOCK_PAM_SERVICE` overrides the service name.
  - The hint goes through `pikko_login::session::{own_session, set_locked_hint}` on the session `$XDG_SESSION_ID` names (R16; the user manager has it from SP1 Task 6, so the unit needs no extra line). The shell sets it true before starting the lock (Task 12). The lock sets it **false only after PAM success, just before `unlock()`**, never on any failure path.
  - `lock-since` (R19): `since::mark(state_dir, session_id, now)` writes `$XDG_STATE_HOME/pikko/lock-since` (content from `since_file`, atomic temp file and rename) when the session first becomes covered and the file is missing, for another session's id or unreadable; a takeover locker leaves a valid file alone; `since::clear` removes it after PAM success.
  - An attempt longer than `MAX_SECRET_BYTES` is shown as Wrong and never sent to PAM.
  - `org.pikkoos.Lock1` on the session bus at `/org/pikkoos/Lock1`: property `Covered: b` (true on the `locked` signal, false after unlock). The shell reads it (Task 12).
  - Bridge: `Call::LockFocusPassword` (namespace `Lock`); `Event::LockAuth { state: LockAuthState }` with `pub enum LockAuthState { Idle, Checking, Wrong { attempts: u32 }, TooManyTries, NeedsNewPassword, Unavailable }` and `Event::LockCaps { on: bool }`.
  - Words (constants): Wrong "That password didn't work. Try again."; TooManyTries "Too many tries. Wait a few minutes and try again."; NeedsNewPassword "Your password has expired. Ask an administrator to reset it."; Unavailable "Pikko can't check passwords right now."; Caps Lock "Caps Lock is on."
  - `--features test-hooks`: D-Bus `org.pikkoos.LockTest1` with `State() -> s` (JSON `{ covered, outputs: [String], pam_attempts: u32, dom_input_types: [String], web_process_count: u32 }`).
  - `pikko-lock.service` (user unit): `Type=simple`, `ExecStart=/usr/libexec/pikko/pikko-lock`, `EnvironmentFile=%t/pikko/trusted.env`, `Restart=on-failure`, `RestartSec=0.2`, `StartLimitIntervalSec=0`, no `WantedBy` (the shell starts it).
- [ ] **Step 1: Failing rig tests** (`t_lock.sh` with `rig_mock_start logind`; `t_lock_pam.sh` with the `pikko-test` PAM service, a fresh passphrase file per run, and a `slow` marker file that makes the PAM script sleep 3 s):
  - `locks_every_output_and_covers_with_ink` (`rig_up --outputs 2`; both outputs show ink at (5,5); `State().outputs` has both);
  - `fake_monitor_add_gets_a_window_at_once` and `fake_monitor_remove_keeps_a_focusable_password_field` (always run; they feed `PIKKO_LOCK_FAKE_MONITORS`; `State().outputs` changes within 1 s and a `password text` node is still focused in the AT-SPI dump);
  - `output_added_while_locked_is_covered_at_once` (`rig_require_hotplug_locked`, then `rig_output_add HEADLESS-3`; ink on `HEADLESS-3` within 1 s; prints `SKIP:` when Task 1 found no route);
  - `unplug_focused_output_keeps_a_password_field_focused` (same guard; `rig_output_remove` the output whose entry has focus; a `password text` node is still focused within 2 s);
  - `hint_goes_to_the_session_in_xdg_session_id` (the mock log shows `SetLockedHint` on `.../session/_3` and no call on `session/self`);
  - `lock_since_written_once_and_survives_locker_restart` (kill and restart: the file's time is unchanged); `lock_since_removed_after_unlock`; `lock_since_of_another_session_is_replaced`;
  - `killed_locker_leaves_screen_covered_and_next_locker_takes_over` (`kill -9`; pixels stay ink; start `pikko-lock` again; `Covered` true and typing works);
  - `lock_failure_exits_2_and_never_clears_hint` (force `lock()` failure with a second locker running; the mock logind recorded no `SetLockedHint(false)`);
  - `correct_passphrase_unlocks_clears_hint_and_exits_0` (order in the mock call log: `SetLockedHint(false)` then process exit 0; the pixel is no longer ink);
  - `wrong_passphrase_stays_locked_and_reports_wrong` (event state `Wrong{attempts:1}`; no `SetLockedHint(false)`);
  - `empty_password_is_not_submitted` (`pam_attempts` stays 0);
  - `oversized_paste_is_wrong_without_pam` (600 bytes pasted: `Wrong`, `pam_attempts` stays 0);
  - `double_enter_runs_one_pam_attempt` (slow PAM; two Enters; `pam_attempts` = 1; the entry is insensitive while checking);
  - `non_ascii_password_reaches_pam_unchanged` (Tamil passphrase unlocks);
  - `no_web_view_has_password_input` (`dom_input_types` has no `password`);
  - `nothing_left_after_unlock` (no `pikko-lock` process, and no extra `WebKitWebProcess` once the shell-less rig has none).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_lock t_lock_pam`. Expected: FAIL. (Both scripts start `rig_mock_start_file desktop/docker/rig/logind_mock.py org.freedesktop.login1`.)
- [ ] **Step 3:** Implement. Link order or `LD_PRELOAD` follows Task 1's finding.
- [ ] **Step 4:** Rerun. Expected: PASS; `desktop-file-validate`-style checks: `systemd-analyze verify --user desktop/lock/data/pikko-lock.service`.
- [ ] **Step 5: Commit** `desktop: pikko-lock with session-lock windows, PAM unlock and the locked hint`.

### Task 11: Lock screen UI, "While you slept" and ask without unlocking

Covers 9.1.5 and the Lock board. **Runs in:** Docker (Playwright via `ui-run.sh`; rig). **Needs:** Tasks 2, 10; SP1 Tasks 5, 8, 9, 12.

**Files:**
- Create: `desktop/ui/src/surfaces/lock/{index.tsx,lock.css}` (replaces Task 10's test page), `desktop/lock/src/{cards.rs,slept.rs,shellinfo.rs,ask.rs}`, `desktop/ui/tests/lock.spec.ts`, `desktop/docker/session-tests/t_lock_ask.sh`.
- Modify: `desktop/bridge/src/{call.rs,event.rs}`; `desktop/lock/Cargo.toml` (already depends on `pikko-shell-core`, which holds `AgentClient`).
- Test: `desktop/lock/tests/slept.rs`.

**Interfaces:**
- **Consumes:** `AgentClient::ask(&self, text: &str, on_working: impl FnMut(Option<Where>)) -> Result<Response, AgentDown>` (SP1 Task 9); `pikko_signin_core::slept::{updates_card, held_text, parse_since}` (Task 2); the `lock-since` file (Task 10); the lock's `Covered`/auth events (Task 10); SP1 components `Card`, `Button`, tokens.
- **Produces:**
  - `Call::LockAsk { text: String }` (namespace `Lock`; `Lock` allows nothing else from `Agent`). `Event::LockView { time: String, date: String, cards: Vec<SleptCardView>, held: Option<String> }` and `Event::LockReply(LockCard)` with `pub enum LockCard { Working, Done { message: String }, Refused { message: String } }`, `SleptCardView { kind: SleptKind, text: String }`.
  - `cards::lock_card(r: Response) -> LockCard`: `Done` and `Working` map directly; `Refused` keeps agentd's words; **every other variant, including `NeedsApproval`, becomes `Refused { "I can do that after you unlock." }`**. The where-tag is not shown (nothing runs in the cloud while locked).
  - `slept::gather(now: NaiveDateTime) -> Vec<SleptCardView>`: reads `/var/log/dpkg.log`, `/run/reboot-required` and `$XDG_STATE_HOME/pikko/lock-since` (written by `pikko-lock` itself, Task 10, R19). `parse_since` turns it into `since`; a missing or foreign file means `since = now`, so the card is empty rather than listing old upgrades. The page asks again every 60 s while locked. Only the updates card exists today (ruling R7).
  - `shellinfo::held_count() -> Option<u32>`: calls `org.pikkoos.ShellLock1.HeldCount()` (Task 12); `None` when the shell is not answering. The lock never receives notification text.
  - Page layout per the Lock board: date (18 px Inter 500) and time (Sora 300, 168 px, tabular), the glass "While you slept" card (Plex Mono 11 px label), the **native password slot** (440 px glass, above the ask box; my call, because the board omits it), the ask box (placeholder `Ask without unlocking: “pause the music”`), and the status line. Status copy: `"Locked: you can ask for music here. Alarms, timers and weather are coming."` (the board's camera sentence waits for face sign-in, phase 3). The ask box's microphone button says "Voice is coming soon".
- [ ] **Step 1: Failing tests:**
  - `cards.rs` and `slept.rs` (rig, `rig-run.sh cargo test -p pikko-lock`): `needs_approval_becomes_after_unlock_words`; `refused_keeps_words`; `done_passes_through`; `gather_without_lock_since_has_no_card`; `gather_counts_only_upgrades_after_lock_since`; `gather_ignores_another_sessions_file`.
  - Playwright `lock.spec.ts`: `shows_updates_card_text`; `no_cards_hides_the_section`; `held_count_only_no_text` (event with `held: "2 notifications are waiting."`; the DOM has no other notification wording); `ask_refused_shows_after_unlock_words_in_polite_live_region`; `wrong_password_state_shows_words_and_does_not_move_layout`; `caps_lock_warning`; `tab_from_ask_calls_lock_focus_password`; goldens `lock-idle`, `lock-with-cards`, `lock-wrong` at 1440x900; axe has no serious or critical violations; `markup_in_text_stays_text`.
  - Rig `t_lock_ask.sh` (agentd `--fake-system` with its `fake-locked` file, mock `ShellLock1` returning 2): `play music` gives Done "Playing."; `free up space` gives "I can do that after you unlock."; an ask never shows a cloud tag; the web process opens no TCP socket (`ss -tnp`); the lock DOM contains none of a planted notification body.
- [ ] **Step 2:** Run `desktop/docker/ui-run.sh npx playwright test lock` and `rig-run.sh … run.sh t_lock_ask`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun, plus `eslint src`. Expected: PASS; goldens created with `--update-snapshots` and committed for founder approval at Task 13.
- [ ] **Step 5: Commit** `desktop: lock screen page with while-you-slept cards and safe asks`.

### Task 12: Shell lock manager: Super+L, idle, screen off, lock before sleep

Replaces SP1 Task 23's swaylock stopgap. **Runs in:** Docker rig (+ macOS for the logic already in Task 2). **Needs:** Tasks 2, 4B, 10; SP1 Tasks 11, 12, 19, 23.

**Files:**
- Create: `desktop/shell/src/services/{lockmgr.rs,idle.rs,sleepgate.rs,screensaver.rs,lockinfo.rs}`; `desktop/lock-probe/src/bin/idle_inhibit.rs` (a `wayland-client` test client holding a `zwp_idle_inhibitor_v1`, `publish = false`); `desktop/docker/rig/lock_service_mock.py` (owns `org.pikkoos.Lock1` with a settable `Covered`).
- Modify: `desktop/shell/src/services/lock.rs` (delete the swaylock argv), `desktop/shell/src/wl/mod.rs` (bind `ext_idle_notifier_v1` and `zwlr_output_power_manager_v1`), `desktop/shell/src/dbus_shell.rs`, the gschema (`idle-screen-off-battery` u 300, `idle-screen-off-power` u 600, `idle-lock-after-off` u 60; 0 means never), the SP1 unit-name allow-list (add `pikko-lock.service`), `desktop/shell-core/src/test_state.rs` (`idle: String`), `desktop/shell/src/test_hooks.rs` (`ShellTest1.SetHold(reason: s, on: b)`), `desktop/shell/Cargo.toml` (adds `pikko-login` and `pikko-signin-core`), `[package.metadata.deb]` (remove `swaylock` from Depends).
- Test: `desktop/docker/session-tests/{t_lockmgr.sh,t_idle.sh,t_sleep.sh}`, `desktop/docker/package-test.sh`.

**Interfaces:**
- **Consumes:** `pikko_signin_core::{idle::*, lockview::*, sleep::*}` (Task 2); SP1's `WlEvent`/`WlCommand` worker (Task 11), `NotificationStore::set_hold(HoldReason::Locked, …)` and the `HoldReason::Presenting` variant (Task 19; SP1 Task 26 turns Presenting on in real use, the tests here use `SetHold`), `PowerAction::Lock` and `Shell1.Lock` (Tasks 12, 23); `pikko_login::session::{own_session, set_locked_hint, locked_hint_stream}` (Task 4B); `org.pikkoos.Lock1.Covered` (Task 10).
- **Produces:**
  - `lockmgr::request_lock()`: runs `on_request`/`reconcile` against logind's `LockedHint` and the unit state, then `SetLockedHint(true)` (through `pikko_login`, on the `XDG_SESSION_ID` session, R16) and `systemd1.Manager.StartUnit("pikko-lock.service", "replace")` or `ResetFailedUnit` + `StartUnit`. Triggers: `Shell1.Lock` (Super+L, menu bar **Lock**, command bar), logind `Lock` signal for this session, idle. It also reconciles at shell start. It does not call computer control: it sets `LockedHint` first, and SP2's guard stops its own session when it sees `locked` (SP2 Task 36).
  - `HoldReason::Locked` follows `LockedHint` (banners go to history only).
  - `idle::Idle`: registers `ext_idle_notifier_v1` for `IdleMachine::screen_off_timeout()` and re-registers when UPower's `OnBattery` changes; `ScreenOff` sets `zwlr_output_power_v1` mode off on every output; `ScreenOn` sets it on; `Lock` calls `request_lock()`. Inhibitors: Wayland idle inhibitors are honoured by labwc (the notifier never fires); in addition `Inhibited(true)` while `HoldReason::Presenting` is on, while logind `ListInhibitors()` has an `idle` block inhibitor (checked on each idle event, retried every 30 s), or while a `org.freedesktop.ScreenSaver` cookie is held.
  - `screensaver`: `org.freedesktop.ScreenSaver` at `/org/freedesktop/ScreenSaver` and `/ScreenSaver`: `Inhibit(s app, s reason) -> u32`, `UnInhibit(u32)`, `GetActive() -> b`, `Lock()`; a vanished caller drops its cookie.
  - `sleepgate`: a logind delay inhibitor `Inhibit("sleep", "Pikko", "Locking the screen", "delay")`, driven by `SleepGate` with `PrepareForSleep` and `Covered` changes; released per Task 2's rules, retaken on resume.
  - `lockinfo`: `org.pikkoos.ShellLock1` on the session bus, method `HeldCount() -> u32` (number of held notifications). It accepts only a caller whose `/proc/<pid>/exe` is `/usr/libexec/pikko/pikko-lock` (under `test-hooks`, `PIKKO_LOCKINFO_EXE` names the allowed path instead); others get `org.freedesktop.DBus.Error.AccessDenied`.
- [ ] **Step 1: Failing rig tests** (Task 0's `logind_mock.py` with `Inhibit`/`ListInhibitors` via `rig_mock_start_file`, `rig_mock_systemd`, UPower via `rig_mock_start upower`, `lock_service_mock.py`; test-hook idle timeouts `PIKKO_IDLE_TEST=2,1` under `--features test-hooks`):
  - `t_lockmgr.sh`: `super_l_requests_lock` (mock log: `SetLockedHint(true)` on `.../session/_3`, never `session/self`, then `StartUnit pikko-lock.service replace`); `logind_lock_signal_requests_lock` (the mock emits `Lock` on `.../session/_3`); `shell_restart_while_locked_restarts_missing_locker` (hint true at start and unit inactive gives `ResetFailedUnit` then `StartUnit`, never `SetLockedHint(false)`); `locked_hold_puts_banners_in_history`; `no_swaylock_started` (`pgrep -x swaylock` empty); `held_count_only_for_pikko_lock_caller` (a `dbus-send` caller gets AccessDenied; the test copies the lock probe binary to a temp path and sets `PIKKO_LOCKINFO_EXE` to it, because the rig's lock is not at `/usr/libexec/pikko/pikko-lock`).
  - `t_idle.sh`: `idle_screen_off_then_lock` (`State().idle` goes `screen_off` at 2 s and the mock records a lock request 1 s later); `activity_during_the_minute_prevents_lock` (`rig_key` after screen off gives `screen_on` and no request); `on_battery_uses_the_battery_timeout` (UPower mock `OnBattery` toggles `screen_off_timeout`); `idle_inhibitor_blocks_screen_off_and_lock` for three sources in turn: the `idle_inhibit` Wayland client, a logind `idle` inhibitor, and `org.freedesktop.ScreenSaver.Inhibit` (plus: the cookie disappears when the caller exits); `presenting_blocks_idle` (turned on with `ShellTest1.SetHold("Presenting", true)`).
  - `t_sleep.sh`: `sleep_waits_for_covered_then_releases_inhibitor` (the mock emits `PrepareForSleep(true)`; it logs `InhibitorClosed` only after `Covered` turns true); `sleep_released_after_timeout_and_lock_still_requested` (no `Covered`; `InhibitorClosed` at 4 s and a lock request exists); `resume_retakes_inhibitor`.
  - `package-test.sh`: `pikko-desktop` Depends no longer has `swaylock`; `grep -r swaylock` over shipped files is empty.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_lockmgr t_idle t_sleep`. Expected: FAIL.
- [ ] **Step 3:** Implement. If the headless backend cannot report output power, assert through `State().idle` and a probe that logs `zwlr_output_power_v1.mode` events, and say so in the commit body.
- [ ] **Step 4:** Rerun, plus the whole `run.sh` and the package test. Expected: `ALL SESSION TESTS PASSED`, `DESKTOP PACKAGE TEST OK`, and SP1's memory gate still passes.
- [ ] **Step 5: Commit** `desktop: lock manager with idle, screen off, lock before sleep and inhibitors, replacing swaylock`.

### Task 13: M1 founder VM run (controller only, founder present)

- [ ] CI is green: `desktop-logic`, `desktop-ui`, `desktop-session`, `desktop-package`. Install the new CI-artifact debs for the VM's architecture (show the exact `apt install ./…deb` first; the founder types sudo).
- [ ] Pikko (preview) session: Super+L locks. Time, date, glass card (after an `apt upgrade` the card shows the count), password field, ask box. The founder types his own password and the screen unlocks. A wrong password shows "That password didn't work. Try again."
- [ ] Ask without unlocking: with music playing, "pause the music" works; "free up space" answers "I can do that after you unlock."
- [ ] Idle: wait the defaults (or set the three GSettings keys to 20/20/10 first; show the commands) and see screen off then lock; any key wakes the screen; a video playing in Firefox prevents both.
- [ ] Lid close or `systemctl suspend` (show the command): on wake the lock is showing, never the desktop. Repeat the idle, screen-off and lid-close items on the founder's 8 GB reference laptop (a VM has no lid or real screen-off).
- [ ] The hint lands on the right session (show the commands first): `systemctl --user show-environment` lists `XDG_SESSION_ID`; while locked, `loginctl show-session $XDG_SESSION_ID -p LockedHint` says `yes` and `loginctl show-user $USER -p Display` names the same session (agentd reads that one).
- [ ] Kill the locker from a second TTY or SSH (founder runs `systemctl --user kill -s KILL pikko-lock.service`): the screen stays covered and a locker returns within 1 s.
- [ ] Second monitor (UTM display) while locked: covered at once, and unplugged without losing a focused password field. This is the only compositor-side hotplug check if Task 1 found no rig route (R17).
- [ ] `pikko-mem` reading with the lock showing and after unlocking, in the VM and on the 8 GB reference laptop; record all in the milestone issue. Founder approves the lock goldens.

---

## Milestone M2 · Greeter and switch user

Two more rulings. **R13:** keyboard-layout switching in the greeter uses XKB's own group toggle (`XKB_DEFAULT_OPTIONS=grp:alt_shift_toggle` in the greeter's labwc `environment`), because labwc 0.9.3's action list has no layout action (checked in `labwc-actions(5)`); the greeter shows the active layout name (read from `gdk::Device`) and the hint "Alt+Shift changes the keyboard layout" only when more than one layout is configured. **R14:** the greeter's Wi-Fi and battery readers are a small copy of the shell's (system bus, read-only); extracting them is later cleanup.

### Task 14: `pikko-greeter` app: greetd flow, users, power and accessibility

The process and its plain test page. **Runs in:** Docker rig. **Needs:** Tasks 3, 4, 4B, 9; SP1 Tasks 6, 10.

**Files:**
- Create: `desktop/greeter/{Cargo.toml,src/main.rs,src/flow.rs,src/power.rs,src/access.rs,src/status.rs,src/markers.rs,src/test_hooks.rs}` (features `default = []`, `test-hooks`); `desktop/auth/src/bin/greetd_fake.rs` (feature `fake`, never packaged: serves `GREETD_SOCK`, asks one password, accepts only the contents of `/etc/pikko-test/passphrase`, records `StartSession` and `CancelSession` to a log).
- Modify: `desktop/bridge/src/{surface.rs,call.rs,event.rs}`, `desktop/session/src/bin/pikko-session.rs` (becomes a supervisor: it starts labwc as a child instead of exec'ing it, forwards SIGTERM and SIGHUP, writes `/run/pikko-greeter/started-<uid>` at start, removes it when labwc exits with status 0, and returns labwc's status. Cross-plan request 1 asks SP1 Task 6 to build it this way from the start; if SP1 already built the exec form, this task changes it and SP1's `t_seccontext` must still pass. `/run` is a tmpfs, so a power cut clears the marker and only a crash within a boot shows the notice), `desktop/ui/src/surfaces/greeter/index.tsx` (test page only), workspace.
- Test: `desktop/docker/session-tests/t_greeter.sh`.

**Interfaces:**
- **Consumes:** `pikko_auth::{GreetdClient, GreetdStep, MAX_SECRET_BYTES}` (Task 4); `pikko_login::{accounts::list, sessions::{live, live_uids}}` (Task 4B, with `accounts_mock.py` and `logind_mock.py` from Task 0); `pikko_signin_core::{users, crash, words}` (Task 3); `pikko_web_host` (Task 9); SP1 `Event::A11y`, `WifiView`, `BatteryView`.
- **Produces:**
  - `pikko-greeter` at `/usr/libexec/pikko/pikko-greeter` (`--switch` is Task 16). Layer namespace `pikko-greeter`; the page and native field on the **first output only**, native wallpaper (`/usr/share/pikko/wallpapers/sunrise.*`, SP1 Task 10) on the rest (R4). Exclusive keyboard on the first output.
  - Flow: pick a user (or the only user) → `create_session(name)` → `Secret` step shows the native field → `answer(Some(secret))` → `Authenticated` → `start(&["/usr/bin/pikko-session"], &[])` → process exits 0. `Error` or a wrong password shows "That password didn't work. Try again." and begins a new session for the same user. Back or a timeout of 5 minutes calls `cancel`. The command is a constant (R10).
  - Users: `merge_users(pikko_login::accounts::list(conn), passwd, login_defs, live_uids)`; `accounts::list` returns `None` when the service is absent, so `merge_users` falls back to `/etc/passwd`. Avatars come from AccountsService icon files only (`/var/lib/AccountsService/icons/*`); any other path gets the default avatar. They are served as `pikko://greeter/avatar/<token>` through the dynamic scheme handler.
  - `power`: logind `PowerOff(false)`, `Reboot(false)`, `Suspend(false)` (non-interactive). A denial (other sessions, inhibitors) shows `power_denied_words` with the names of signed-in users from `ListSessions`.
  - `access`: **Bigger text** (greeter's own GSettings `text-scaling-factor` 1.25), **High contrast** (`Event::A11y`), **Screen reader** (starts or stops `/usr/bin/orca` with fixed argv, no arguments; absent means the switch reports "Screen reader isn't installed"). Choices apply only to the greeter; the user's own settings apply after sign-in.
  - `markers::read(dir: &Path) -> Vec<Marker>` and the acknowledged map at `/var/lib/pikko-greeter/acked.json`; the `CRASH_NOTICE` text shows once per marker.
  - Bridge: `Call`s (namespace `Greeter`): `GreeterSelect { uid: u32 }`, `GreeterBack`, `GreeterPower { action: GreeterPowerAction }`, `GreeterAccess { setting: AccessSetting, on: bool }`, `GreeterForgot { open: bool }`, `GreeterFocusPassword`. `pub enum GreeterPowerAction { Sleep, Restart, ShutDown }`, `pub enum AccessSetting { ScreenReader, BiggerText, HighContrast }`. `Event::Greeter(GreeterState)` with `GreeterState { users: Vec<UserTile>, selected: Option<u32>, auth: GreeterAuth, notice: Option<String>, wifi: Option<WifiView>, battery: Option<BatteryView>, access: AccessView, forgot_steps: Option<Vec<String>>, layout: Option<String> }`, `UserTile { uid: u32, display: String, avatar: Option<String>, signed_in: bool }`, `GreeterAuth` = Task 10's `LockAuthState` renamed in the generated TS only if needed (reuse the same enum).
  - `--features test-hooks`: D-Bus `org.pikkoos.GreeterTest1.State() -> s` (JSON of the above plus `dom_input_types`, `web_process_count`); env `PIKKO_GREETER_RUN_DIR`, `PIKKO_GREETER_STATE_DIR`, `PIKKO_GREETER_ORCA` exist only in this build.
- [ ] **Step 1: Failing rig tests** (`t_greeter.sh`: `greetd_fake`, `accounts_mock.py`, logind mock, fresh passphrase file):
  - `single_user_goes_straight_to_password` (`selected` is set at start);
  - `many_users_are_sorted_with_signed_in_flag`;
  - `no_users_shows_notice` (`"No one can sign in on this computer yet."`);
  - `accounts_service_down_falls_back_to_passwd`;
  - `wrong_password_shows_words_and_starts_a_new_session` (the fake logged `CancelSession`/`CreateSession` for the same user);
  - `right_password_starts_exact_session_and_exits_0` (`StartSession cmd == ["/usr/bin/pikko-session"]`, `env == []`);
  - `empty_password_is_not_submitted`; `oversized_password_is_wrong_and_not_sent` (600 bytes: Wrong, the fake greetd saw no answer); `double_enter_sends_one_answer`;
  - `crash_notice_shows_once_per_marker` (marker file without a live session; restart the greeter; the notice is absent);
  - `power_denied_names_other_signed_in_users`;
  - `avatar_outside_accountsservice_icons_is_refused`;
  - `orca_started_with_fixed_argv_and_missing_orca_is_reported` (`PIKKO_GREETER_ORCA` stub);
  - `password_never_in_dom_state_or_logs` (a random passphrase is absent from `State()`, `dom_input_types` has no `password`, and captured logs);
  - `greeter_exit_leaves_no_greeter_or_web_process` (after sign-in no `pikko-greeter` process and no `WebKitWebProcess` it started remains; the rig runs as one user, so the check is by process, not by owner).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_greeter`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun with `cargo test … -p pikko-greeter -p pikko-bridge`. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: pikko-greeter with the greetd flow, user list, power and accessibility switches`.

### Task 15: Greeter UI, greeter labwc mode and the `pikko-greeter` package

Covers 9.1.3 and the packaging rows for `pikko-greeter`. **Runs in:** Docker (Playwright; rig; package container). **Needs:** Task 14; SP1 Tasks 12, 15.

**Files:**
- Create: `desktop/ui/src/surfaces/greeter/{index.tsx,greeter.css}`, `desktop/ui/tests/greeter.spec.ts`, `desktop/greeter/data/{greetd.toml,labwc/{rc.xml,menu.xml,environment},greetd.service.d/pikko.conf,sysusers.conf,tmpfiles.conf}`, `desktop/docker/session-tests/t_greeter_labwc.sh`, `desktop/docker/pikko-greeter-package-test.sh`.
- Modify: `.github/workflows/ci.yml` (add the package to `desktop-package`), `desktop/greeter/Cargo.toml` and `desktop/lock/Cargo.toml` (`[package.metadata.deb]` for one `pikko-greeter` package).

**Interfaces:**
- **Consumes:** Task 14's events and calls; SP1 components and tokens.
- **Produces:**
  - Page: wallpaper time and date; user tiles (96 px round avatar, name; a "signed in" dot); the **native password slot** under the selected tile; **Back** when more than one user; Wi-Fi and battery status; an accessibility button opening a small menu (Screen reader, Bigger text, High contrast, layout name and hint); **Sleep / Restart / Shut down**; a "Forgot your password?" link showing `FORGOT_STEPS` as a plain list (no reset action); the crash-notice and "denied" lines as a polite live region.
  - `greetd.toml`: `[terminal] vt = 1`, `switch = true`; `[default_session] command = "labwc -C /usr/share/pikko/greeter/labwc -S /usr/libexec/pikko/pikko-greeter"`, `user = "pikko-greeter"`.
  - `greetd.service.d/pikko.conf` clears and sets `ExecStart=/usr/sbin/greetd --config /usr/share/pikko/greeter/greetd.toml`, so greetd's own conffile is never touched.
  - Greeter labwc (`-C` dir): no keybinds, empty `menu.xml` (no right-click menu), no title bars, `environment` with `XKB_DEFAULT_OPTIONS=grp:alt_shift_toggle` and `XKB_DEFAULT_LAYOUT/VARIANT` taken from `/etc/default/keyboard` at start by a small wrapper; `-S` makes labwc exit when the greeter exits.
  - `sysusers.conf`: `u pikko-greeter - "Pikko greeter" /var/lib/pikko-greeter /usr/sbin/nologin`; `tmpfiles.conf`: `d /var/lib/pikko-greeter 0750 pikko-greeter pikko-greeter -` and `d /run/pikko-greeter 1777 root root -`.
  - Package `pikko-greeter` (cargo-deb): `/usr/libexec/pikko/{pikko-greeter,pikko-lock}`, the data above, `/usr/lib/systemd/user/pikko-lock.service`, `/etc/pam.d/pikko-lock`. Depends: `$auto, greetd, labwc, libgtk4-layer-shell0, libwebkitgtk-6.0-4, accountsservice, libpam-gnome-keyring, fonts-inter, fonts-sora, fonts-ibm-plex, pikko-desktop (= ${binary:Version})`. Recommends: `orca`. Postinst only runs `systemd-sysusers` and `systemd-tmpfiles --create` for its two files; **it never enables greetd or touches display-manager.service**. No `Provides: x-display-manager`.
  - **PAM decision rule:** the stock `/etc/pam.d/greetd` is greetd's conffile. If, after installing `greetd` and `libpam-gnome-keyring` in the container, it lacks `pam_gnome_keyring.so` in both its `auth` and `session` stacks, the package ships `/etc/pam.d/greetd` through `dpkg-divert --package pikko-greeter --rename` (preinst, undone in postrm) with those two lines added; otherwise it ships nothing for PAM.
- [ ] **Step 1: Failing tests:**
  - Playwright `greeter.spec.ts`: `tiles_are_a_keyboard_listbox` (arrows, Enter selects, Esc goes back); `signed_in_dot_has_a_label`; `forgot_steps_are_plain_text_and_have_no_action_button`; `crash_notice_is_a_live_region`; `access_menu_toggles_call_greeter_access`; `layout_hint_only_with_two_layouts`; `long_and_tamil_names_truncate_without_overflow`; goldens `greeter-many`, `greeter-single`, `greeter-wrong`; axe clean.
  - Rig `t_greeter_labwc.sh` (`labwc -C desktop/greeter/data/labwc -S pikko-greeter` with the fake greetd): `greeter_covers_every_output` (wallpaper pixel on `HEADLESS-2`); `labwc_exits_when_greeter_exits` (sign in; `pgrep labwc` empty within 3 s); `right_click_shows_no_menu`; `no_alt_f4_or_super_binds_escape_the_greeter`.
  - `pikko-greeter-package-test.sh`: installs the debs plus `greetd` in a clean `ubuntu:26.04`; `systemd-analyze verify` on the unit files; `greetd.toml` loads with Python `tomllib` and has the keys listed above (greetd has no check mode); the PAM rule above is applied or not as decided and `grep pam_gnome_keyring` finds both stacks; with `greetd` installed first and a baseline taken, installing `pikko-greeter` leaves the `display-manager.service` link and its enabled state unchanged, and its maintainer scripts never mention `display-manager` (greetd's own postinst may enable greetd itself; that is greetd's package, and the M2 run records what it did); no file under any home folder changes; `lintian` has no errors; purge removes package files only. Prints `GREETER PACKAGE TEST OK`.
- [ ] **Step 2:** Run `ui-run.sh npx playwright test greeter`, `rig-run.sh … run.sh t_greeter_labwc`, and `docker build -f desktop/docker/package.Dockerfile …` then `pikko-greeter-package-test.sh`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS and `GREETER PACKAGE TEST OK`.
- [ ] **Step 5: Commit** `desktop: greeter page, greeter labwc mode, greetd config and the pikko-greeter package`.

### Task 16: Switch user

Covers 9.1.6 (switching only; ruling R5 and R6). Only the logic and files are Docker-testable; the VT behaviour is proven in Task 17. **Runs in:** Docker rig. **Needs:** Tasks 3, 4B, 10, 12, 15; SP1 Tasks 12, 29.

**Files:**
- Create: `desktop/greeter/data/{greetd-switch.toml,pikko-greeter-switch.service,50-pikko-greeter-switch.rules}`, `desktop/shell/src/services/switchuser.rs`, `desktop/docker/session-tests/{t_switch.sh,rules_check.js}`.
- Modify: `desktop/greeter/src/{main.rs,flow.rs}` (the `--switch` mode), `desktop/bridge/src/call.rs` (`PowerAction` gains `SwitchUser`), the menu bar (a Pikko menu item from `switch_item(SWITCH_MODE, &users)`, Task 3: hidden with fewer than two users, labelled **Switch user** or, in the fallback mode, **Log out to switch**; the shell builds `users` with `merge_users(pikko_login::accounts::list(conn), passwd, login_defs, live_uids)` from `pikko_login` (Task 4B) when the menu opens), `desktop/shell-core/src/power.rs` (SP1 Task 29: `SwitchUser` never asks apps to close), `[package.metadata.deb]` of `pikko-greeter`.

**Interfaces:**
- **Consumes:** `lockmgr::request_lock`, `Covered` (Task 12); `merge_users`, `switch_item`, `SWITCH_MODE` (Task 3); `pikko_login::{accounts, sessions}` (Task 4B); Task 14's greeter.
- **Produces:**
  - `switchuser::switch() -> Result<(), SwitchError>`: asks for the lock, waits for `Covered`, then calls the **system** systemd `StartUnit("pikko-greeter-switch.service", "replace")`. It never closes or signals any app. In `SwitchMode::LogOut` the menu item instead starts SP1 Task 29's log-out flow with its apps-will-close warning, and none of the rest of this task runs.
  - `pikko-greeter-switch.service` (system): `ExecStart=/usr/sbin/greetd --config /usr/share/pikko/greeter/greetd-switch.toml`; `greetd-switch.toml`: `[terminal] vt = "next"`, `switch = true`; default session `labwc -C /usr/share/pikko/greeter/labwc -S "/usr/libexec/pikko/pikko-greeter --switch"` as `pikko-greeter`.
  - `pikko-greeter --switch`: lists all users; choosing one with a live logind session (class `user`, seat `seat0`) calls logind `ActivateSession(<that session id>)` then system `StopUnit("pikko-greeter-switch.service", "replace")` and exits; choosing anyone else signs in normally (the new session stays beside the others).
  - `50-pikko-greeter-switch.rules`: allows `org.freedesktop.systemd1.manage-units` with `unit == "pikko-greeter-switch.service"` and `verb` `start` or `stop` for a `subject.local && subject.active` caller who is an interactive user (uid 1000 to 60000 inclusive, read with `polkit.spawn(["/usr/bin/id", "-u", subject.user])`) or the user `pikko-greeter` (R20). Nothing else. Installed at `/usr/share/polkit-1/rules.d/`; the unit at `/usr/lib/systemd/system/`.
- [ ] **Step 1: Failing tests:**
  - `rules_check.js` (run with `node`, with a stub `polkit` object): `rule_allows_only_that_unit_and_verbs`; `inactive_or_remote_subject_gets_no_decision`; `other_unit_gets_no_decision`; `uid_1000_and_60000_allowed`; `uid_999_and_60001_get_no_decision`; `pikko_greeter_user_allowed`.
  - `t_switch.sh` (logind mock with two sessions, systemd system-bus mock): `lock_precedes_start_unit` (call order); `switch_never_asks_apps_to_close` (no `Close` toplevel command, and `PowerFlow` not started); `menu_item_hidden_with_one_account`; `signed_in_user_is_activated_not_signed_in_again` (mock saw `ActivateSession(id)` then `StopUnit`); `unlisted_user_signs_in_through_greetd` (fake greetd log); `switch_greeter_exits_after_activate`; `menu_item_says_log_out_to_switch_in_the_fallback_mode` (built with `SWITCH_MODE = LogOut`: the item starts the log-out flow and no `StartUnit` is sent).
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_switch` and `node desktop/docker/session-tests/rules_check.js`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun, plus the package test (the new files ship in `pikko-greeter`; the rule file passes `node --check`; `rule_range_matches_login_defs` fails if the container's `/etc/login.defs` `UID_MIN` and `UID_MAX` differ from the rule's constants). Expected: PASS.
- [ ] **Step 5: Commit** `desktop: switch user through a second greetd on the next VT, behind the lock`.

### Task 17: M2 founder VM run (controller only, founder present)

- [ ] CI is green. Record the display manager first (`readlink /etc/systemd/system/display-manager.service`; show it). Install the new debs (show each command; the founder types sudo), then read the link again: installing `greetd` and `pikko-greeter` must not have changed it. Note what greetd's own package did.
- [ ] Switching to the greeter is a **display-manager change**. Show each command one at a time, command by command, and wait for a yes before each. To try: `sudo systemctl disable gdm3.service`, `sudo systemctl enable greetd.service`, `sudo reboot`. To go back: `sudo systemctl disable greetd.service`, `sudo systemctl enable gdm3.service`, `sudo reboot`. (Write both into the run notes before starting.)
- [ ] The greeter: wallpaper, time, user tiles (more than one account if available), Wi-Fi and battery, accessibility menu (Bigger text applies; Screen reader starts Orca; layout hint), Sleep, Restart, Shut down. "Forgot your password?" shows the plain steps and nothing else. The founder types his own password; a wrong one shows the retry words; the right one lands in Pikko with **no** greeter process left (`pgrep pikko-greeter` empty).
- [ ] Crash notice: from a TTY the founder runs `pkill -KILL labwc`; the greeter says "Your last session stopped unexpectedly. Your files are safe." once.
- [ ] Switch user with a second account (the founder types both passwords): Pikko menu › Switch user locks the first session, the second greeter appears on another VT, signing in as the second user works, and switching back to the first user shows the lock and unlocks with his password. Record: does either user's session get pulled to another VT when the other logs out? If yes, set `switch = false` in `greetd.toml` and rerun this item (a follow-up commit). If VT switching is unreliable overall, the controller flips `SWITCH_MODE` to `LogOut` (accepted ruling, R6: a one-line commit; both modes are already tested), reruns this item once as **Log out to switch**, and records why.
- [ ] `pikko-mem` in the second user's session; confirm the first greeter and its web process are gone. Founder approves the greeter goldens.

---

## Milestone M3 · First-run setup

**R15:** choosing "This device only" in step 1 skips step 2 (the cloud key has no use then); the step is recorded as skipped. The first-run overlay covers **every** output, as design 9.1.4 says ("before the desktop appears"): the main output carries the page and the native key field (exclusive keyboard); every other output gets an opaque native wallpaper cover with no web view and no keyboard, so memory stays at one shared web process (the same split as the greeter, R4). A monitor plugged in during first-run is covered at once, and unplugging the main output moves the page to the first output left.

### Task 18: agentd: spending cap and the "make the text bigger" tool

Closes the agentd gaps behind 9.1.4 (ruling R8). The on-device model is later and in no plan (founder, 30 Nov), so no model request is added. **Runs in:** macOS and Docker rig (`cargo test --manifest-path core/Cargo.toml --workspace`). **Needs:** SP1 Task 5 merged first (locked mode and `SetCloudKey`; both edit the same agentd files).

**Files:**
- Modify: `core/pikko-ipc/src/lib.rs`, `core/pikko-agent/src/{model.rs,service.rs,router.rs,tier.rs}`, `core/pikko-agent/src/tools/{mod.rs,display.rs}`, `core/agentd/src/{main.rs,fake.rs}`.
- Test: `core/pikko-ipc/tests/compat.rs`, `core/pikko-agent/tests/{cap.rs,tools_display.rs,router.rs,lock.rs}`.

**Interfaces:**
- **Consumes:** SP1 Task 2's `Request`, `Response`, `StatusInfo`; SP1 Task 5's locked mode (deny by default) and `SetCloudKey`.
- **Produces** (all additive; `PROTOCOL_VERSION` stays 2; an older agentd answers `Error`, which the UI shows as "Pikko's assistant needs an update."):
  - `Request::SetCloudCap { usd_per_month: u32 }` (1 to 1000, else `Refused { "That limit isn't allowed." }`); `StatusInfo` gains `cap_usd_per_month: Option<f64>`.
  - `SpendTracker::set_cap(&self, usd: f64)` (the cap becomes runtime-settable); the cap persists in `<data>/cap_usd` and overrides the `PIKKO_MONTHLY_CAP_USD` default (5) at start.
  - Locked mode: SP1 Task 5 already refuses every request outside its short allow-list, so `SetCloudCap` gets "I can do that after you unlock." with no new rule; this task only pins it with a test.
  - Tool `display.adjust_text_scale` (JustDoesIt, undoable, no cloud): steps `org.gnome.desktop.interface text-scaling-factor` by 0.1 within 1.0 to 2.0 through fixed argv `gsettings set …`; router pattern (case-insensitive) `^(?:please\s+)?make\s+the\s+text\s+(bigger|larger|smaller)$`; replies "Text is bigger." / "Text is smaller." (or "Text is already as big as it goes.").
- [ ] **Step 1: Failing tests:**
  - `compat.rs`: `old_client_lines_still_parse_with_new_variants_present`; `new_requests_round_trip`; `v030_status_decodes_without_cap_field`.
  - `cap.rs`: `set_cap_persists_and_applies_to_the_next_reserve`; `cap_out_of_range_refused`; `cap_file_overrides_env_default`.
  - `lock.rs`: `locked_refuses_set_cloud_cap`.
  - `tools_display.rs` and `router.rs`: `text_scale_steps_clamps_and_undoes`; `router_text_bigger_and_smaller`; `router_does_not_match_make_the_text_in_the_slides_bigger`.
- [ ] **Step 2:** Run `cargo test --manifest-path core/Cargo.toml --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement. `cargo clippy … -D warnings`.
- [ ] **Step 4:** Rerun in the rig too (`rig-run.sh cargo test --manifest-path core/Cargo.toml --workspace`) and the existing agentd idle-memory gate. Expected: PASS, and idle memory still under 60 MB.
- [ ] **Step 5: Commit** `agentd: a settable spending cap and a text-size tool for first-run`.

### Task 19: First-run host in the shell

Covers 9.1.4 (shell side; R2, R8, R15, R18). **Runs in:** Docker rig. **Needs:** Tasks 3, 9, 18; SP1 Tasks 8, 13, 17.

**Files:**
- Create: `desktop/shell/src/surfaces/firstrun.rs`, `desktop/shell/src/services/{firstrun_store.rs,timezone.rs}`.
- Modify: `desktop/bridge/src/{surface.rs,call.rs,event.rs}`, the gschema (`org.pikkoos.shell location-for-weather`, string `'unset'|'yes'|'no'`, default `'unset'`), `desktop/shell/src/main.rs` (the gate), `desktop/shell-core/src/test_state.rs`.
- Test: `desktop/docker/session-tests/t_firstrun.sh`.

**Interfaces:**
- **Consumes:** `pikko_signin_core::firstrun::*` (Task 3); `AgentClient::call` with `Request::{SetDeviceOnly, SetCloudKey, SetCloudCap}` (SP1 Task 2 and 5, Task 18); `PasswordField` and `NativeSlots` (Task 9); SP1 `Shell1`, the dock event, the native wallpaper surface (SP1 Task 10); the `timedated` mock for tests.
- **Produces:**
  - `firstrun_store::{load() -> FirstRunState, save(&FirstRunState) -> io::Result<()>}` at `$XDG_STATE_HOME/pikko/first-run.json`, written atomically (temp file + rename) after every step change and phase change.
  - **The gate** (R18): on shell start, `load()`, then:
    - `overlay_wanted()` (phase `Steps`): open the overlay on every output (R15). Main output: a layer overlay surface, keyboard Exclusive, namespace `pikko-first-run`, holding the page and the native key slot. Other outputs: a native wallpaper cover, namespace `pikko-first-run-cover`, no web view, no keyboard. Output hotplug re-runs this.
    - `tour_wanted()` (phase `Tour`): no overlay; emit the dock chip (`Event::TourHint`, below).
    - otherwise: nothing.
    - Under `test-hooks`, `PIKKO_NO_FIRST_RUN=1` suppresses the whole gate. `rig.env` sets it by default (Task 0) so SP1's session tests never meet the overlay; `t_firstrun.sh` and `t_tour.sh` `unset` it. It exists in no release build.
  - Bridge (namespace `FirstRun`): `FirstRunNext`, `FirstRunBack`, `FirstRunSkip`, `FirstRunSetPlaces { places: AiPlaces }`, `FirstRunSetCap { usd: u32 }` (only 2, 5, 10 are accepted; default 5), `FirstRunSaveKey` (**no arguments**: the host reads the native field and sends `Request::SetCloudKey`), `FirstRunLocation { on: bool }`, `FirstRunTourDone`. There is no separate Finish call: Next or Skip on the last screen enters the tour. `Event::FirstRun(FirstRunView)` with `FirstRunView { step: FirstRunStep, steps: Vec<FirstRunStep>, index: u32, places: Option<AiPlaces>, key_saved: bool, cap_usd: Option<u32>, model_note: String, location: Option<bool>, time_zone: String, importer: bool, error: Option<String> }`, and `Event::TourHint { chip: Option<String> }` (the dock shows the chip and a pointer; `None` clears it; Task 20 draws it).
  - Behaviour: `SetPlaces` sends `SetDeviceOnly { on: places == DeviceOnly }`, and `DeviceOnly` skips the Key step. `SaveKey` takes the key from the native field, clears the field, sends `SetCloudKey`, then `SetCloudCap`; the reply's words are shown; the key is never stored, logged or evented. `Skip`, `Back` and leaving the step clear the field. `Model` is information only: `model_note` is "The on-device model arrives in an update. Pikko works without it." and no agentd request is made. `Privacy`: writes only the GSettings key; the time zone is read from `org.freedesktop.timedate1` and shown read-only, and the note "Crash reports stay on this computer." is part of the view. `BringOver` exists only when `/usr/libexec/pikko/pikko-import` exists. When the state enters `Tour` the overlay and its cover surfaces are freed and `Event::TourHint { chip: Some("Try: make the text bigger") }` is sent; `FirstRunTourDone` (a first reply card or Skip on the chip) sets `Done`, saves, and sends `TourHint { chip: None }`.
- [ ] **Step 1: Failing rig tests** (`t_firstrun.sh`, agentd `--fake-system` with a recording wrapper, `rig_mock_start timedated`, `FirstRunNext` etc. through `CallAs FirstRun`; the script starts with `unset PIKKO_NO_FIRST_RUN`):
  - `fresh_user_sees_first_run_on_every_output` (`rig_up --outputs 2`: the page surface is on HEADLESS-1, a cover is on HEADLESS-2, a pixel on HEADLESS-2 is wallpaper and not the menu bar, `web_process_pids` has length 1);
  - `output_added_during_first_run_is_covered_at_once` (`rig_output_add HEADLESS-2`; wallpaper on it within 1 s); `main_output_unplug_moves_the_page`;
  - `done_user_never_sees_it`; `default_rig_env_suppresses_the_overlay` (with `PIKKO_NO_FIRST_RUN=1` there is no `pikko-first-run` surface);
  - `shell_killed_mid_step_resumes_at_same_step` (kill -9 at `Key`; restart; the view's step is `Key`);
  - `shell_killed_during_tour_resumes_the_tour_without_overlay` (state phase `Tour`: no overlay surface, the chip event is sent again);
  - `state_file_never_contains_the_key` (a random key typed into the native field, saved and skipped in two runs: absent from the state file, the whole state dir, the shell log and every `State()` and event dump);
  - `key_goes_through_agentd_only` (agentd saw `SetCloudKey`; `DomInputTypes` has no `password`; no bridge call carried it);
  - `skip_after_typing_stores_nothing` (agentd never saw `SetCloudKey`; the field is empty);
  - `back_clears_the_field`; `device_only_skips_the_key_step`;
  - `only_preset_caps_are_accepted` (7 is refused; 2, 5, 10 work);
  - `model_screen_is_information_only` (the view carries the update note; agentd saw no request during the step);
  - `bring_over_hidden_without_importer`; `location_choice_only_touches_gsettings`;
  - `last_screen_next_enters_tour_frees_the_view_and_is_not_done` (state phase `Tour`, `has_view=false`, one `TourHint` with the chip); `tour_done_sets_done_and_clears_the_chip`;
  - `first_run_view_opens_no_sockets` (`ss -tnp`).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_firstrun`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun with the whole `run.sh` (SP1's tests, which must not see the overlay) and SP1's memory gate. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: first-run flow in the shell with resumable state, a native key field and an overlay on every output`.

### Task 20: First-run UI and the 30-second tour

**Runs in:** Docker (Playwright; rig). **Needs:** Task 19; SP1 Tasks 12, 13.

**Files:**
- Create: `desktop/ui/src/surfaces/firstrun/{index.tsx,steps/*.tsx,firstrun.css}`, `desktop/ui/tests/firstrun.spec.ts`, `desktop/docker/session-tests/t_tour.sh`.
- Modify: `desktop/ui/src/surfaces/dock/*` (draws the chip and a pointer on `Event::TourHint`; clears on the first reply card or dismissal and then calls `FirstRunTourDone`).

**Interfaces:**
- **Consumes:** Task 19's calls, `FirstRunView` and `Event::TourHint`; SP1's `Card`, `Button`, `Chip`.
- **Produces:**
  - One screen per shown step on the sunrise wallpaper with a glass card and a counter in Plex Mono, "{index+1} of {steps.len()}" (so "2 of 4", or "2 of 3" for "This device only"). Titles: "Where may Pikko's AI run?" (two choices, **This device only** and **Device + cloud**, each with the board's own explanation text from `Control.dc.html`); "Add a cloud key (optional)" (the native slot, the three cap presets "$2 a month", "$5 a month", "$10 a month", **Save key**); "On-device model" (the `model_note` words and one **Continue** button; no choices, no progress bar, no Skip); "Privacy" (a switch "Use my location for weather", the read-only time zone line, "Crash reports stay on this computer."); "Bring things over" (hidden without an importer). The last shown screen's primary button reads **Finish**; it calls `FirstRunNext`.
  - Every screen except Model has **Skip**; screens after the first have **Back**. Esc does nothing destructive (it asks nothing and keeps state). Focus order is title, choices, primary, Skip.
  - **The tour is not a screen** (R18): after Finish the overlay is gone and the dock shows the chip **Try: make the text bigger**; Enter on the chip fills the ask bar and sends it; the first reply card (or dismissing the chip) ends the tour.
- [ ] **Step 1: Failing tests:**
  - `firstrun.spec.ts`: `every_step_is_keyboard_only_reachable`; `skip_everything_reaches_finish_and_calls_next_on_the_last_screen`; `counter_follows_hidden_steps` ("2 of 4", "2 of 3" for device only, "2 of 5" with an importer); `key_step_has_no_input_element_only_a_native_slot_rect_call`; `device_only_hides_key_step`; `model_screen_has_no_choices_and_shows_update_words`; `bring_over_absent_without_importer`; `cap_presets_only`; goldens for each screen at 1440x900 (`firstrun-where`, `-key`, `-model`, `-privacy`); axe clean; `reduced_motion_removes_transitions`. The tour golden `firstrun-tour` is of the dock with the chip, in the dock's spec.
  - Rig `t_tour.sh` (fake agentd; `unset PIKKO_NO_FIRST_RUN`): the dock shows the chip after the last screen; sending it yields a Done card "Text is bigger." with **Undo**; the chip is gone afterwards and the state file says `Done`.
- [ ] **Step 2:** Run `ui-run.sh npx playwright test firstrun` and `rig-run.sh … run.sh t_tour`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun with `eslint src` and the full Playwright suite. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: first-run screens and the ask-bar tour`.

### Task 21: M3 founder VM run (controller only, founder present)

- [ ] CI is green. Install the new debs (show commands; the founder types sudo).
- [ ] A fresh user (the founder creates it with `sudo adduser`, typing the password himself; show the command first) signs in and sees first-run before the desktop, on a second monitor too (covered by wallpaper, not the desktop). Step through every screen with the keyboard only once.
- [ ] Choose Device + cloud; the founder pastes a throwaway OpenRouter key into the **native** field (or skips). Check afterwards that `grep -r` for a fragment of it under `~/.local/state/pikko` finds nothing (show the command), and that Settings later shows the key as saved only.
- [ ] On-device model screen: the "arrives in an update" words show with only **Continue**.
- [ ] Quit the shell mid-flow (`systemctl --user kill pikko-shell`): first-run resumes at the same step after restart. Quit it again after Finish, during the tour: the chip returns and no overlay shows.
- [ ] Finish: the tour chip appears; "make the text bigger" makes text bigger and Undo restores it.
- [ ] Sign out and in: first-run does not return. A second existing user still sees it once on their first Pikko sign-in.
- [ ] `pikko-mem` after first-run ends: no first-run view left. Founder approves the first-run goldens.

---

## Milestone M4 · Boot look, polkit and keyring prompts

### Task 22: Native prompt card and the polkit agent in the shell

Covers 9.2.15 (polkit) and removes SP1's `lxpolkit` stopgap. **Runs in:** Docker rig. **Needs:** Tasks 4B, 5, 12; SP1 Tasks 17, 23.

**Files:**
- Create: `desktop/shell/src/native/prompt.rs` (replaces the body of SP1 Task 17's `secret_prompt.rs`, which keeps its `ask(title, network_name)` signature as a thin wrapper), `desktop/shell/src/services/polkit_ui.rs`, `desktop/shell-core/src/{prompts.rs,callername.rs}`, `desktop/docker/session-tests/t_polkit.sh`.
- Modify: `desktop/shell/src/dbus_shell.rs` (property `SystemPromptOpen`), `desktop/shell/src/main.rs` (start the agent on the system bus), `desktop/session/data/units/pikko-session.target` (drop the stopgap), delete `desktop/session/data/units/pikko-polkit-stopgap.service`, `[package.metadata.deb]` (remove `lxpolkit`), `desktop/docker/package-test.sh`.
- Test: `desktop/shell-core/tests/{prompts.rs,callername.rs}`.

**Interfaces:**
- **Consumes:** `pikko_polkit::{serve, AgentOptions, PromptUi, PromptRequest, PromptAnswer, HelperRunner, RealHelper}` (Task 5); `pikko_login::session::{own_session, locked_hint_stream}` (Task 4B: the shell passes `AgentOptions { session_id: own_session().id, allowed_caller_uid: 0 }`); SP1's `AppEntry`, `native::secret_prompt`; `LockedHint` watcher (Task 12).
- **Produces:**
  - `native::prompt::PromptSpec { kind: PromptKind, title: String, body: String, app_name: Option<String>, note: Option<String>, confirm_label: String, cancel_label: String, want_password: bool, password_label: String }`, `pub enum PromptKind { WifiPassword, SystemChange, KeyringUnlock, KeyringConfirm }`, `pub enum PromptResult { Password(secrecy::SecretString), Confirmed, Cancelled }`, `pub async fn show(spec: PromptSpec) -> PromptResult`. One native GTK card (420 px glass, tokens, 2 px sky focus ring) on an overlay layer surface, namespace `pikko-prompt`, keyboard Exclusive, Esc cancels, entry cleared after reading, accessible names on every control. The shell always draws it on the focused output.
  - `prompts::PromptRegistry`: `fn open(&mut self, kind: PromptKind) -> u64`, `fn close(&mut self, id: u64)`, `fn any_open(&self) -> bool`; `org.pikkoos.Shell1` gains property `SystemPromptOpen: b` with `PropertiesChanged` (SP2's computer control consumes it).
  - `callername::caller_name(cgroup: &str, exe: &str, apps: &[AppEntry]) -> Option<String>`: `app-<id>-<n>.scope`, `app-gnome-<id>-<pid>.scope` and `app-flatpak-<id>-<n>.scope` map through `apps`; otherwise the executable's file name; `None` shows "An app".
  - `polkit_ui` implements `PromptUi`: title "An app wants to make a system change", body = polkit's message, `app_name` from the caller pid's cgroup and exe, password label "Password for {user}", retry note under the field, buttons **Allow** and **Not now**. While `LockedHint` is true the agent answers `Cancel` at once (no prompt can show above the lock).
  - Test-hooks only: `PIKKO_POLKIT_FIXTURE=1` selects the fixture helper (passphrase file) instead of `RealHelper`, and `PIKKO_POLKIT_CALLER_UID=<uid>` replaces the allowed caller uid `0` (the rig's mock Authority is not root).
- [ ] **Step 1: Failing tests:**
  - `prompts.rs`: `registry_tracks_open_and_close`; `two_open_then_one_closed_is_still_open`.
  - `callername.rs`: `systemd_app_scope`, `gnome_scope`, `flatpak_scope`, `exe_fallback`, `unknown_is_none`, `control_chars_stripped_and_capped_at_64`.
  - Rig `t_polkit.sh` (mock Authority, `polkit_begin.py`, fixture helper):
    - `agent_registers_with_the_own_session_id` (the mock Authority recorded `session-id` equal to `XDG_SESSION_ID`);
    - `prompt_shows_message_app_name_and_native_field` (AT-SPI `password text` named "Password for …"; the DOM dump has no `password` input);
    - `right_passphrase_completes_begin_authentication`; `not_now_returns_cancelled`; `esc_cancels`;
    - `wrong_password_shows_note_and_clears_field`;
    - `system_prompt_open_follows_the_card` (property true then false);
    - `polkit_request_while_locked_is_cancelled_at_once`;
    - `shell_exit_with_prompt_open_cancels_request` (the agent's bus name vanishes and the pending call fails; a restarted shell re-registers within 3 s);
    - `second_request_queues_behind_first`; `no_lxpolkit_started`;
    - `wifi_prompt_still_works_after_the_refactor` (SP1's `t_wifi.sh` passes unchanged).
  - `package-test.sh`: `lxpolkit` is not in Depends; `pikko-polkit-stopgap.service` is not shipped.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core` and `rig-run.sh … run.sh t_polkit t_wifi`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun, plus the full `run.sh` and the package test. Expected: PASS, and `DESKTOP PACKAGE TEST OK`.
- [ ] **Step 5: Commit** `desktop: native prompt card and Pikko's polkit agent, replacing lxpolkit`.

### Task 23: Keyring prompter (replaces `gcr-prompter` while Pikko runs)

Covers 9.2.15 (keyring unlock). Evidence: `gnome-keyring` 50.0-1 depends on `gcr` 3.41.2-6, which ships `/usr/libexec/gcr-prompter` and the D-Bus services `org.gnome.keyring.SystemPrompter` and `org.gnome.keyring.PrivatePrompter`; `gcr4` ships no prompter. gnome-keyring asks that prompter over D-Bus; the password returns through gcr's own secret exchange, which `GcrSystemPrompter` in `libgcr-base-3-1` implements. We therefore implement only the `GcrPrompt` interface and let libgcr speak the protocol. No Rust crate binds gcr 3 (crates.io search, 29 Nov 2026), so this is hand-written FFI. **Runs in:** Docker rig (session bus, `gir1.2-gcr-3` Python client). **Needs:** Task 22.

**Files:**
- Create: `desktop/keyring-prompter/{Cargo.toml,src/lib.rs,src/ffi.rs,src/prompt.rs}` (optional `build.rs` + `src/shim.c` only if the fallback in Step 3 is needed); `desktop/docker/rig/keyring_client.py`; `desktop/shell/src/services/keyring_ui.rs`; `desktop/docker/session-tests/t_keyring.sh`.
- Modify: `desktop/shell/src/main.rs`, `[package.metadata.deb]` (Depends `libgcr-base-3-1`); the rig packages `libgcr-base-3-dev` and `gir1.2-gcr-3` came with Task 0.

**Interfaces:**
- **Consumes:** `native::prompt::{show, PromptSpec, PromptKind, PromptResult}` and `PromptRegistry` (Task 22); the lock watcher.
- **Produces:**
  - `pub struct KeyringRequest { pub title: String, pub message: String, pub description: String, pub warning: String, pub choice_label: String, pub password_new: bool, pub continue_label: String, pub cancel_label: String }`.
  - `#[async_trait] pub trait KeyringUi: Send + Sync { async fn password(&self, r: &KeyringRequest) -> Option<secrecy::SecretString>; async fn confirm(&self, r: &KeyringRequest) -> bool; fn close(&self); }`.
  - `pub fn register(ui: Arc<dyn KeyringUi>) -> Result<KeyringHandle, KeyringError>`: owns `org.gnome.keyring.SystemPrompter` (single-prompt mode) and `org.gnome.keyring.PrivatePrompter` (multiple) on the session bus. If a name is taken (the stock prompter was activated first), it logs once and retries every 30 s. `KeyringHandle::drop` unregisters.
  - `keyring_ui` maps to `PromptSpec { kind: KeyringUnlock | KeyringConfirm, … }`: the title and message are gcr's text shown as plain text; `password_new` shows two native fields and "The two passwords don't match." until equal; choice labels are shown as a native check box; while `LockedHint` is true every request is dismissed at once.
  - The stock `gcr-prompter` stays installed and is never started while Pikko owns the names, so going back to GNOME works unchanged.
- [ ] **Step 1: Failing rig tests** (`t_keyring.sh`, `keyring_client.py` using `Gcr.SystemPrompt.open` against the session bus):
  - `prompter_names_are_owned_by_the_shell` (both names, `gcr-prompter` not running);
  - `password_prompt_shows_native_card_with_title_message_and_description`;
  - `typed_password_reaches_the_client_through_the_secret_exchange` (the client prints it; a fresh random value is absent from the shell log, state and DOM);
  - `cancel_returns_no_password_to_the_client`;
  - `confirm_prompt_uses_continue_and_cancel_labels`;
  - `new_password_requires_matching_entries`;
  - `locked_session_dismisses_at_once`;
  - `second_system_prompt_waits_for_the_first`;
  - `shell_exit_cancels_the_open_prompt`;
  - `name_taken_by_stock_prompter_is_logged_and_retried` (start `/usr/libexec/gcr-prompter` first);
  - `system_prompt_open_follows_the_card`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_keyring`. Expected: FAIL.
- [ ] **Step 3: Implement, spike first.** Implement `GcrPrompt` with `glib::subclass` over hand-declared `extern "C"` items from `libgcr-base-3` (`gcr_system_prompter_new`, `gcr_system_prompter_register`, `gcr_system_prompter_unregister`, the `GcrPrompt` interface). If the interface cannot be implemented from Rust within the spike, write the same few functions in a small C file built by `build.rs` with the `cc` crate behind the same Rust API (`KeyringUi`, `register`). Either way the tests above are the contract. Record which route in the commit body.
- [ ] **Step 4:** Rerun with the full `run.sh`. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: keyring prompt in Pikko's own card, replacing gcr-prompter in the session`.

### Task 24: M4 founder VM run (controller only, founder present)

- [ ] CI is green and `docker run pikko-plymouth-test`, `pikko-grub-test`, `pikko-branding-test` pass. Install `pikko-branding` and the new debs (show commands; the founder types sudo).
- [ ] Show `sudo pikko-boot-theme --dry-run enable` and read the plain-words list with the founder. After his yes: `sudo pikko-boot-theme enable`, then reboot.
- [ ] Where the 8 GB reference laptop runs Ubuntu 26.04 (ask the founder before installing anything on it), do the boot-look items below there as well: UTM cannot show real firmware, a real splash handoff or a real disk-password prompt.
- [ ] Boot menu: ink background, mark, coral selection, entries readable, last choice remembered, short timeout. Boot splash: mark with the gentle pulse, no text on a fast boot. With a LUKS test VM (the founder makes it and types its password himself): the Pikko disk-password box shows bullets and a wrong password shows "That didn't work. Try again." Restart and shut down show the shutdown splash. Pixel review on the VM display, since Docker could only check the script.
- [ ] Greeter, lock, sleep and wake (repeat of M1 and M2 items) with the real splash handoff: no flash of text console between splash and greeter.
- [ ] Polkit: `pkexec true` (show the command) shows Pikko's card with the app's name; a wrong password shows the note; Not now cancels. The real `polkit-agent-helper-1` path works end to end (this is the only place it is exercised; if it fails, report to the controller with the log and do not work around it).
- [ ] Keyring: lock the login keyring (show `busctl --user call org.freedesktop.secrets …` and `secret-tool lookup` commands first), the unlock card appears, the founder types his own login password, and the lookup then works. `pgrep gcr-prompter` is empty.
- [ ] Revert check: `sudo pikko-boot-theme disable`, reboot, Ubuntu's boot look returns; then enable again if the founder wants it.
- [ ] `pikko-mem` with everything idle, in the VM and on the 8 GB reference laptop. Founder approves goldens and the boot pixels; record all readings in the milestone issue.

---

## Self-review notes

- **Spec coverage (10.3 scope):** Plymouth with the encryption prompt (6), GRUB theme (7, 8), greetd + `pikko-greeter` (14, 15), `pikko-lock` replacing swaylock with ask-without-unlocking (10 to 12), first-run (18 to 20), polkit agent and keyring prompt replacing lxpolkit (5, 22, 23), switch user (16). Milestones M1 to M4 match the spec's order; Tasks 13, 17, 21, 24 are the founder-present runs. 9.1.1's snapshot entries and one-time Windows restart are SP6 (stated in Task 8). 9.1.3's "on-screen keyboard later" is out. Guest is out (R5).
- **Spec 10.3 Docker checks:** "PAM with a test user (wrong password fails, right one unlocks)" is Tasks 4 and 10; "killing `pikko-lock` while locked keeps the screen covered and a new locker takes over" is Tasks 1 and 10; "first-run flows in Playwright" is Task 20. The VM list (real splash, encryption prompt, greeter, sleep and wake) is Tasks 13, 17, 24.
- **Names:** `LockAuthState` (Task 10) is reused by the greeter (Task 14); `PromptSpec`/`PromptResult`/`PromptRegistry` (Task 22) are consumed by Task 23; `Surface::{Lock, Greeter, FirstRun}` and `Namespace::{Lock, Greeter, FirstRun}` are added once, in Task 9; `pikko_login::session::own_session` (Task 4B) is the only source of the session id for Tasks 10, 12 and 22 and is handed to Task 5; `FirstRunPhase` (Task 3) decides the gate in Task 19 and the tour chip in Task 20; `Covered` comes from `org.pikkoos.Lock1` (Task 10) and is read in Tasks 12 and 16; `FirstRunState` (Task 3) is persisted in Task 19.
- **SP1 types extended, not redefined:** `PowerAction::SwitchUser` (Task 16), the `StartUnit` allow-list (`pikko-lock.service`, Task 12), `ShellTestState.idle` (Task 12), `SecretPrompt` internals (Task 22; the `ask` signature is kept). Task 14 also edits SP1 Task 6's `pikko-session` to supervise labwc and write and remove the crash marker (Cross-plan request 1).
- **Proportion:** the plan lists signatures, test names and assertions only; bodies are left to implementers.
- **Revision check (30 Nov):** every "can start now" row was re-derived from what is on branch `pikko-desktop` (SP1 Tasks 1 and 2, and the done part of Task 3) and from earlier start-now SP3 tasks; every helper a test calls (`rig_output_names`, `rig_shot_output`, `rig_mock_start_file`, `rig_require_hotplug_locked`, `session-tests/run.sh`, the logind and Accounts mocks, `ShellTest1.SetHold`, `ShellTest1.DomInputTypes`) has a producer; no task consumes `session/self`, `last-unlock` or a Tour screen; no test needs a real systemd, KVM, a GPU, root outside its own image, or a compositor keybind while locked.

## Cross-plan requests

Nothing in these files was edited by this revision. Each request names the plan and task that must change, and what SP3 needs from it.

1. **SP1 Task 6 (session plumbing).** (a) `desktop/docker/session-tests/run.sh` already exists (SP3 Task 0) with the contract SP1 Task 6 spells out; reuse and extend it, do not recreate it. (b) Build `pikko-session` as a supervisor: start labwc as a child, forward SIGTERM and SIGHUP, wait, return labwc's exit status, instead of exec'ing it. SP3 Task 14 then only adds the crash marker; if SP1 builds the exec form, Task 14 changes it and SP1's `t_seccontext` must still pass. (c) Keep importing `XDG_SESSION_ID` into the systemd user manager before `pikko-session.target` starts: SP3's R16 relies on it.
2. **SP1 Task 8 (shell skeleton).** Preferred: build the web host as the crate `desktop/web-host` (`pikko-web-host`, modules `scheme`, `view`, `layer`, with the names and signatures SP1 already lists) from the start, with `shell` depending on it. SP3 Task 9 then shrinks to the slots, the password field and the bridge additions. If SP1 keeps `shell/src/host/`, SP3 Task 9 does the extraction right after SP1 Task 8 merges and the controller holds SP1 Tasks 9 to 14 until then.
3. **SP1 Task 9 (`AgentClient`).** Keep `AgentClient`, `AgentSignal` and `AgentDown` in the GTK-free `pikko-shell-core`: `pikko-lock` (Tasks 10, 11) depends on that crate and must not pull in GTK twice.
4. **SP1 Task 5 (agentd locked mode).** Keep it deny-by-default as written (a short allow-list, everything else refused with "I can do that after you unlock."). SP3 Task 18's `SetCloudCap` relies on that and adds no lock rule of its own.
5. **SP2 (Tasks 20 and 20a).** (a) Its `system_prompt` guard input should read SP3 Task 22's `PromptRegistry::any_open()` (shell-core `prompts`), not the `lxpolkit` window-id heuristic, which SP3 removes with the stopgap. (b) Its protected-surface list must name the layer namespaces `pikko-lock`, `pikko-greeter`, `pikko-first-run`, `pikko-first-run-cover` and `pikko-prompt`. (c) Its guard reads `LockedHint` itself and stops its session on lock (SP2 Task 36); SP3 Task 12 sets the hint before the lock starts and calls nothing else.
6. **SP1 Task 29 (power flow).** `PowerAction` gains `SwitchUser` in SP3 Task 16. Match `PowerAction` with a wildcard arm, or mark it `#[non_exhaustive]`, so the addition does not break SP1's code; Task 16 then makes `SwitchUser` skip the close-apps step.
7. **SP6 (image).** (a) The image sets greetd as the display manager; SP3's packages never do. (b) The image calls `pikko-boot-theme enable` and owns the "Pikko recovery" GRUB entry and `GRUB_DISTRIBUTOR`. (c) It ships `/usr/libexec/pikko/pikko-import`, which turns on first-run's "Bring things over" screen (the screen is hidden until the file exists). (d) It may refine `FORGOT_STEPS` in `pikko-signin-core` once recovery exists.
8. **SP4 (Settings).** Settings pages for the idle keys (`idle-screen-off-battery`, `idle-screen-off-power`, `idle-lock-after-off`, Task 12) and for `location-for-weather` (Task 19); Settings shows the cloud key as saved only.

