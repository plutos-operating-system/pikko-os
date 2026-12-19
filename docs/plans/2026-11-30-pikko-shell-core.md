# Pikko session and shell core (sub-project 1) Implementation Plan

**Goal:** A tester signs in to "Pikko (preview)" on Ubuntu 26.04 and gets Pikko's own desktop on labwc: wallpaper and icons, Bin, menu bar with an honest AI indicator, dock with ask bar and reply/approval cards, control centre with a native Wi-Fi password prompt, notifications, command bar, multiple screens, shortcuts, title bars, shut-down dialog, restart toast and safe desktop. All of it is packaged as `pikko-desktop` and gated in Docker CI at ≤ 300 MB for shell + compositor.

**Architecture:** One Rust + GTK4 host process, `pikko-shell`, owns every shell surface. Wallpaper, desktop icons and secret fields are native GTK. Everything else is a small WebKitGTK 6 view on a gtk4-layer-shell surface. All views share one web process and load embedded Preact bundles from `pikko://`. Views talk to the host through one typed bridge with per-surface permissions. The host talks to agentd over NDJSON (types moved into the new `core/pikko-ipc` crate, extended only in backward-compatible ways), to system services over D-Bus (zbus), and to labwc over a second Wayland connection (the "Wayland worker"). Pure logic (indicator, notifications, output profiles, Bin rules, calculator, ranking, power flow, memory summary) lives in a GTK-free crate that also tests on macOS.

**Tech Stack:**
- **Rust:** 1.93.1, edition 2024. `gtk4` 0.11, `webkit6` 0.6, `gtk4-layer-shell` 0.9, `zbus` 6 (tokio), `wayland-client` 0.31, `wayland-protocols` 0.32 / `-wlr` 0.3, `ts-rs` 12, `chrono-tz`, `serde`, `tokio` 1.54, `cargo-deb` ~2.12.
- **UI:** TypeScript + Preact, built with esbuild. Exact pins in `package-lock.json`: preact 11.2.0, esbuild 0.28.2, typescript 7.0.2, @playwright/test 1.65.1, @axe-core/playwright 4.14.1, eslint 10.16.0.
- **Ubuntu 26.04 packages** (checked on packages.ubuntu.com for resolute on 29 Nov 2026):
  - Session and runtime: labwc 0.9.3, libgtk4-layer-shell0/-dev 1.3.0, libwebkitgtk-6.0-4/-dev 2.52.6, libgtk-4-dev 4.22.2, swaylock 1.8.4, lxpolkit 0.5.6, xdg-desktop-portal-wlr 0.8.1, xdg-desktop-portal-gtk, gnome-keyring 50.0, wl-mirror 0.18.5, wireplumber, pipewire-bin.
  - Fonts: fonts-inter, fonts-sora, fonts-ibm-plex.
  - Test rig: grim 1.4.0, wtype 0.4, wlr-randr, python3-dbusmock 0.38.1, python3-pyatspi, gir1.2-atspi-2.0, at-spi2-core, dbus-daemon, python3-gi, python3-pil, libnotify-bin, mesa-libgallium, libgl1-mesa-dri, libegl1.
  - Build and checks: nodejs 22, npm, desktop-file-utils, libglib2.0-bin, libglib2.0-dev-bin, lintian, shellcheck.
  - Terminal preference list: ptyxis, gnome-terminal, foot.
  - Not in resolute: `libgtk4-session-lock0`. It isn't needed until sub-project 3.

**Spec:** `docs/design/2026-11-30-pikko-desktop-core.md`: sections 5, 6.2, 6.6, 7, 8, 9.1.5 (stopgap), 9.2.1–9.2.8, 9.2.11, 9.2.12, 9.2.14, 9.2.15 (Wi-Fi), 9.2.16, 9.5.2, 9.5.3, 9.5.6, 9.5.9, 10.1, 11, 12. Main design: `docs/design/2026-11-27-pikko-os-design.md` (5.7, 7.6.1, 7.7.1, 8.8). Boards: `prototype/interface/project/{Main,Control,Launcher,Screens,Lock,Updates}.dc.html`. Use these as design data only; never load their Google Fonts link.

**Where commands run:**
- **macOS or any host:** `cargo test --manifest-path core/Cargo.toml --workspace`, and `cargo test --manifest-path desktop/Cargo.toml -p pikko-shell-core -p pikko-bridge`.
- **Docker rig** (`ubuntu:26.04`, no GPU or screen): everything that links GTK, WebKit or Wayland. Run through `desktop/docker/rig-run.sh <cmd…>`, which Task 1 creates.
- **Docker UI image:** Playwright, through `desktop/docker/ui-run.sh <cmd…>` (Task 8).
- **Founder VM:** only the three "founder VM run" tasks. The controller runs them with the founder present. Implementers never do.

## Global Constraints

- **Memory:**
  - Docker CI gates shell + compositor at **≤ 300 MB** (PSS), from M1.
  - Targets: pikko-labwc/labwc ≤ 40 MB; shell host ≤ 70 MB; WebKit web process ≤ 130 MB; WebKit network process ≤ 20 MB; agentd ≤ 60 MB idle (existing gate `LIMIT_KB=61440`).
  - One host process and one web process for all shell surfaces.
  - WebKit: no disk cache, `CacheModel::DocumentViewer`, memory-pressure limit 150 MB, ephemeral network session.
  - Wallpaper blur is done once and downscaled 8×.
  - Surfaces are created only when opened. A panel is freed 60 s after it closes. The command bar is kept 5 min after first open.
- **Loading rules for every web view:**
  - CSP `default-src pikko:; connect-src 'none'`, with no inline scripts.
  - Navigation away is refused, other schemes are cancelled, and there is no `file://`.
  - No pop-ups, and no developer tools in release builds.
  - No WebGL or media. Storage is ephemeral.
  - UI bundles are embedded in the binary and served from `pikko://`.
  - Fonts come from Ubuntu packages and are never fetched.
- **Bridge:**
  - One message handler, with replies.
  - Requests are decoded into Rust enums: unknown fields are rejected, with a 64 KB cap.
  - TypeScript types are generated with ts-rs.
  - Each surface has a permission list.
  - No call runs a command, opens an arbitrary path or reaches the network. Files and apps are opened only by tokens or desktop ids the host issued.
  - Host → UI events go only through the call-function API, with arguments as data.
  - Outside text is inserted as text nodes only. A lint rule bans `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write` and `dangerouslySetInnerHTML`.
- **Secrets never enter web code.** The Wi-Fi password is a native GTK field drawn above the web view, and its text goes straight to NetworkManager.
- **No free-form commands.** Programs start only from fixed lists with fixed arguments (`swaylock`, `lxpolkit`, `wpctl`, `pw-dump`, `wl-mirror`). Apps start only from `.desktop` entries, each in its own systemd transient scope.
- **Indicator honesty:**
  - Only agentd's reports set the colour.
  - It stays neutral ("Thinking…") until agentd names the route, and shows "Assistant off" when agentd is down.
  - Exact labels: "AI on device", "AI: device + cloud", "Working on this device", "Using the cloud" (held 3 s after it ends), "Thinking…", "Assistant off".
- **Privacy:**
  - Notification text, window titles, file names and Wi-Fi names are shown as plain text. They are never passed to agentd unless the user asks about them.
  - Clipboard and notification history stay in memory. Only pinned items are saved.
  - Nothing reports home.
- **Asks-first stays asks-first.** No "always allow" exists anywhere in the shell. Approval cards show agentd's exact list and send one approve per click.
- **agentd protocol:**
  - Socket `$XDG_RUNTIME_DIR/pikko/agentd.sock`, NDJSON.
  - Additions are optional fields or new message types only. Today's `pikko` command, and the 0.3.0 wire format, keep working in both directions.
- **Style:**
  - Colours: coral `#FF8A66` (cloud, primary buttons), sky `#9FD3FF` ("on this device"), ink `#0B1520`, peach `#FFE2BE`, mist `#EAF0F5`.
  - Type: Sora for headings, Inter for the interface, IBM Plex Mono for labels and numbers.
  - Focus ring: 2 px sky outline on `:focus-visible`.
  - Over windows, a solid tint at ≈ 88% opacity instead of blur.
  - Title bar 40 px. The menu bar reserves 32 px; the dock reserves its height.
  - Never look like a web page: no scroll bars, no text selection on buttons, no browser right-click menu, no white flash on start.
- **Packaging:**
  - Package `pikko-desktop` holds shell, session, theme, wallpapers, units, schemas and portals config, for amd64 and arm64.
  - No maintainer script touches a home folder (`pikko-desktop` ships no maintainer scripts at all).
  - Upgrades never restart a running session. The shell says "Pikko was updated. Log out and in to finish."
  - Purge removes package files only.
  - The `test-hooks` feature is never built into a package.
- **Session:** only the "Pikko (preview)" session on Ubuntu's login screen. No conversion work, no GDM changes and no diversions.
- **Repo hygiene:**
  - No Claude attribution anywhere: no `Co-Authored-By` trailer in commits, no credit in files.
  - No `CLAUDE.md` or `.claude/` in the repository.
  - Never `--no-verify`.

## Review Focus

1. **agentd restarts mid-session** (an update makes it exit 75, or it crashes) while an ask is in flight and the event connection is open. Expected: the card shows "Pikko's assistant isn't running" with **Start it**, the indicator goes hollow and never sticks on coral, then everything recovers by itself when agentd is back. Pinned in Task 9 (`event_stream_reconnects_and_indicator_recovers`) and Task 4 (`a_subscriber_does_not_block_restart`).
2. **Hostile outside text** (notification bodies with `<b>`/`<img src=http…>`/100 KB, Wi-Fi names with control characters or Tamil, window titles with RTL marks) must show as plain, truncated text, load nothing and never reach agentd. Pinned in Task 19 (`markup_and_img_in_body_stay_text_and_load_nothing`).
3. **Double actions:** double-click on Approve, Enter pressed twice, Approve after the 10-minute expiry, or Undo pressed twice. Expected: exactly one request, and plain words for the stale case. Pinned in Task 13 (`approve_double_click_sends_one_request`).
4. **The screen holding the dock is unplugged** while a panel or the command bar is open on it. Expected: the dock and open surfaces move to a remaining screen, focus returns, nothing crashes and no surface is left orphaned. Pinned in Task 26 (`unplug_main_moves_dock_and_open_panel`).
5. **The shell dies while a Wi-Fi password prompt or approval card is open.** Expected: NetworkManager's secret request is cancelled, so it can ask again. Nothing is approved. Running apps survive, and the restarted shell re-subscribes. Pinned in Task 17 (`shell_exit_during_secret_prompt_cancels_request`).

---

## Milestone M1 · Log in and ask

### Task 1: Docker spike, a headless labwc + layer-shell WebKit view + grim rig

This settles spec section 16's "exact WebKit and wlroots flags". Every later rig test consumes its output.

**Files:**
- Create: `desktop/Cargo.toml` (workspace `members = ["rig-probe"]`, `[workspace.package] version = "0.1.0"`, edition 2024, rust-version 1.93, Apache-2.0).
- Create: `desktop/rig-probe/{Cargo.toml,src/main.rs}` (`publish = false`, never packaged).
- Create: `desktop/docker/rig.Dockerfile`.
- Create: `desktop/docker/rig-run.sh`.
- Create: `desktop/docker/rig/{rig.sh,rig.env,selftest.sh}`.
- Create: `desktop/docker/rig/labwc-test/rc.xml`.

**Interfaces:**
- **Produces:**
  - `desktop/docker/rig-run.sh <cmd…>`: builds the `pikko-rig` image once (cached), then runs `<cmd>` with the repo mounted at `/src` and a named volume for `desktop/target`.
  - `rig.env`: the settled flags. Always `WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1`, plus the first WebKit/GSK set that renders (see Step 3).
  - `rig.sh` (sourced): `rig_up [--outputs N] [--labwc-config DIR]`, `rig_down`, `rig_shot NAME` (grim to `$RIG_OUT/NAME.png`), `rig_pixel NAME X Y` (prints `#RRGGBB`), `rig_type TEXT`, `rig_key KEYSPEC` (wtype `-M`/`-k`), `rig_wait CMD TIMEOUT_S`, `rig_output_add`, `rig_output_remove`, `rig_mem PID…` (PSS kB), `rig_atspi_dump` (JSON to stdout), `rig_mock_start TEMPLATE…` (python3-dbusmock on a private system bus), `rig_mock_systemd` (records `StartUnit`/`ResetFailedUnit` calls), `rig_assert_eq A B MSG`.
  - `rig_up` sets the headless output to 1440×900 with `wlr-randr --output HEADLESS-1 --custom-mode 1440x900`.
  - `labwc-test/rc.xml`: `W-F11` → `VirtualOutputAdd`, `W-F12` → `VirtualOutputRemove`. It's appended to whatever config a test loads.
- [ ] **Step 1: Write the self-test first.** `selftest.sh` runs `rig_up`, then starts `rig-probe`: a gtk4-layer-shell top-layer surface, 400×100, anchored top-left, holding a `webkit6::WebView` that loads an inline page with background `#FF8A66` and an `<input>` that echoes into `document.title`, which the probe prints. Then it asserts:
  - `rig_pixel shot 20 20` = `#FF8A66`;
  - after `rig_type "hello"` the probe prints `title=hello`;
  - `pgrep -c WebKitWebProcess` = 1;
  - after `rig_output_add`, `wlr-randr` lists `HEADLESS-2`;
  - `rig_atspi_dump` contains a node with role `entry`.

  It prints `RIG SELFTEST OK`, plus `PSS labwc=… probe=… web=… net=…`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/rig/selftest.sh`. Expected: FAIL (the probe isn't written yet).
- [ ] **Step 3: Implement the probe and the rig.** Try WebKit environment sets in this order and keep the first that passes Step 1:
  1. none;
  2. `WEBKIT_DISABLE_DMABUF_RENDERER=1`;
  3. (2) + `LIBGL_ALWAYS_SOFTWARE=1`;
  4. (3) + `GSK_RENDERER=cairo`;
  5. (4) + `WEBKIT_DISABLE_COMPOSITING_MODE=1`.

  Write the winner into `rig.env` with a one-line comment per variable. Also confirm in the probe's `Cargo.lock` that `gtk4-layer-shell` 0.9 and `webkit6` 0.6 resolve to the same `gtk4` 0.11 (`cargo tree -d -p rig-probe` shows no duplicate `gtk4`).

  **If no set renders, or the crates don't share one gtk4: stop and report to the controller** (spec risk 1). Don't invent workarounds.
- [ ] **Step 4:** Run the self-test again. Expected: `RIG SELFTEST OK`. Run `shellcheck desktop/docker/rig-run.sh desktop/docker/rig/*.sh`. Expected: clean.
- [ ] **Step 5: Commit** `desktop: Docker rig for headless labwc, layer-shell WebKit and grim (spike result in rig.env)`. Put the PSS line in the commit body.

### Task 2: `pikko-ipc` crate and the backward-compatible protocol additions (types only)

**Files:**
- Create: `core/pikko-ipc/{Cargo.toml,src/lib.rs}`.
- Test: `core/pikko-ipc/tests/compat.rs`.
- Modify: `core/Cargo.toml` (add the member), `core/pikko-agent/src/ipc.rs` (a re-export shim: `pub use pikko_ipc::*;` plus the existing `default_socket_path`), `core/pikko-agent/src/tier.rs` (`pub use pikko_ipc::Tier`), `core/pikko-agent/tests/ipc.rs`, and the callers of `Request::Undo` in `pikko-cli` and `service.rs`.

**Interfaces:**
- **Produces** (in `pikko_ipc`; every new field has `#[serde(default, skip_serializing_if = …)]`, so `None`/`false` serialises exactly as 0.3.0 did):
  - `pub const PROTOCOL_VERSION: u32 = 2;`
  - `pub enum Tier { JustDoesIt, AsksFirst, Off, UserOnly }` (moved unchanged).
  - `pub enum Where { Device, Cloud }` (serialised `"device"`/`"cloud"`).
  - `Request` (unchanged tag `type`, snake_case):
    - `Ask { text, stream: bool }`;
    - `Undo { change_id: Option<Uuid> }`;
    - new: `Status`, `Subscribe`, `SetCloudKey { key: String }`;
    - all other variants unchanged.
  - `Response` (unchanged `tag = "type", content = "data"`):
    - `Done { message, #[serde(rename = "where")] place: Option<Where>, change_id: Option<Uuid> }`;
    - `NeedsApproval { id, summary, details, not_run, approve_label: Option<String>, place: Option<Where> }`;
    - `Refused { message, place: Option<Where> }`;
    - new: `Working { place: Option<Where> }`, `Status(StatusInfo)`, `CloudUse { active: bool }`, `DeviceOnly { on: bool }`, `Changed { change_id: Option<Uuid>, summary: String }`.
  - `pub struct StatusInfo { pub protocol: u32, pub version: String, pub device_only: bool, pub cloud_configured: bool, pub safe_mode: Option<String>, pub locked: bool }`
  - `HistoryItem` gains `change_id: Option<Uuid>` and `kind: Option<ChangeKind>`, where `pub enum ChangeKind { Files, Setting, System }`.
- [ ] **Step 1: Failing tests** in `compat.rs`. Paste a private `mod v030` holding verbatim copies of 0.3.0's `Request`/`Response`/`HistoryItem`/`TierItem`/`Tier`.
  - `old_client_lines_still_parse`: `{"type":"undo"}` → `Undo { change_id: None }`; `{"type":"ask","text":"hi"}` → `Ask { stream: false, .. }`.
  - `new_defaults_serialise_byte_identical_to_v030`: for every 0.3.0 variant, `serde_json::to_string(new)` equals `to_string(v030)`.
  - `v030_client_reads_new_replies`: a `Done` with `place` and `change_id`, and a `NeedsApproval` with `approve_label`, both decode as `v030::Response` with the same message, id and details.
  - `where_is_spelled_where_on_the_wire`: the JSON contains `"where":"cloud"`.
  - `status_round_trips`.
- [ ] **Step 2:** Run `cargo test --manifest-path core/Cargo.toml -p pikko-ipc`. Expected: FAIL (the crate doesn't exist).
- [ ] **Step 3: Implement the crate.** Then update callers to `Request::Undo { change_id: None }` and `Response::Done { message, place: None, change_id: None }`. Today's CLI `show()` ignores the new fields; new response variants it never asks for go to the error arm.
- [ ] **Step 4:** Run `cargo test --manifest-path core/Cargo.toml --workspace` and `cargo clippy --manifest-path core/Cargo.toml --workspace --all-targets -- -D warnings`. Expected: all PASS (on macOS too).
- [ ] **Step 5: Commit** `core: move protocol types into pikko-ipc with backward-compatible additions`.

### Task 3: agentd replies say where they ran, stream "working", carry change ids, and undo a given change

**Files:**
- Modify: `core/pikko-agent/src/{model.rs,service.rs,executor.rs,tool.rs,tools/storage.rs}`, `core/agentd/src/{main.rs,fake.rs}`.
- Test: `core/pikko-agent/tests/{service.rs,executor.rs,undo.rs}` (extend), `core/agentd/tests/socket.rs` (extend).

**Interfaces:**
- **Consumes:** Task 2's types.
- **Produces:**
  - `ModelChooser::chat_routed_observed(&self, route, msgs, tools, on_route: &(dyn Fn(Used) + Send + Sync)) -> Result<(Reply, Used, Option<String>), ModelError>`. It calls `on_route` immediately before each real model request: `Cloud` before the HTTP call, `Local` before the local call, and `Local` again if it falls back. `chat_routed` delegates with a no-op.
  - `Service::handle_with(&self, req: Request, progress: &(dyn Fn(Response) + Send + Sync)) -> Response`. `handle` delegates with a no-op.
    - With `Ask { stream: true }`, it emits `Working { place: None }` first, then `Working { place: Some(..) }` per `on_route`.
    - `Route::Direct` replies carry `place: Some(Device)`. Model replies carry the `Used` that answered.
  - `Submit::Done { outcome: Outcome, change_id: Option<Uuid> }` (was `Done(Outcome)`), and `Executor::approve(&self, id) -> Result<(Outcome, Option<Uuid>), ExecError>`. A `change_id` is minted in `record()` only when a snapshot exists. `HistoryEntry` gains `change_id: Uuid`; entries loaded from disk get fresh ids.
  - `Executor::undo_change(&self, id: Uuid) -> Result<String, ExecError>`, with new `ExecError::AlreadyUndone` ("That was already put back.") and `ExecError::UnknownChange` ("That change can't be put back any more."). It restores exactly that change, never the latest one.
  - `ActionPlan` gains `approve_label: Option<String>` (`#[serde(default)]`). `storage.delete` sets `Some(format!("Free up {}", human_size(total)))`.
  - agentd `--fake-cloud` (debug builds only, needs `--fake-system`): `Route::Cloud` asks go to a canned in-process cloud client that replies `"(pretend cloud reply)"`. No network.
  - `serve_connection` writes progress lines before the final line when `stream` is set.
- [ ] **Step 1: Failing tests:**
  - `direct_route_reply_is_on_device`: "brightness up" → `Done { place: Some(Device), change_id: Some(_) }`.
  - `stream_emits_thinking_then_route`: the progress sequence for a cloud ask under fake-cloud is `[Working{None}, Working{Some(Cloud)}]`, then `Done{place: Some(Cloud)}`.
  - `cloud_fallback_reports_device`: with a refusing cloud, progress is `[Working{None}, Working{Some(Cloud)}, Working{Some(Device)}]` and the final `place` is `Device`.
  - `undo_change_targets_that_change_only`: make change A, then B; `undo_change(A)` restores A and B stays.
  - `undo_change_twice_is_already_undone`.
  - `undo_unknown_change_is_plain_words`.
  - `old_undo_still_undoes_latest`.
  - `cleanup_plan_has_free_up_label`.
  - `socket_streams_working_lines` (agentd test over the socket with `--fake-system --fake-cloud`).
- [ ] **Step 2:** Run `cargo test --manifest-path core/Cargo.toml --workspace`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the workspace tests, clippy and `sh core/docker/package-test.sh` via `docker build -f core/docker/package.Dockerfile -t pikko-pkg . && docker run --rm pikko-pkg`. Expected: PASS and `PACKAGE TEST OK` (today's CLI flow still works).
- [ ] **Step 5: Commit** `agentd: where-tags, streamed working state, change ids and targeted undo`.

### Task 4: agentd `status` and `subscribe` events

**Files:**
- Create: `core/pikko-agent/src/events.rs`.
- Modify: `service.rs`, `model.rs`, `executor.rs`, `core/agentd/src/main.rs`.
- Test: `core/pikko-agent/tests/events.rs`, `core/agentd/tests/socket.rs`.

**Interfaces:**
- **Produces:**
  - `pub struct EventHub { tx: tokio::sync::broadcast::Sender<Response> }` with capacity 64, `fn publish(&self, r: Response)` and `fn subscribe(&self) -> broadcast::Receiver<Response>`. `Service` gains `pub events: Arc<EventHub>`.
  - Published events:
    - `CloudUse { active: true }` right before a cloud HTTP call, and `{ active: false }` when it returns, either way;
    - `DeviceOnly { on }` on `SetDeviceOnly`;
    - `Changed { change_id, summary }` after every recorded or undone change.
  - `Service::status(&self) -> StatusInfo`:
    - `cloud_configured` = the key lookup is non-empty, with the existing secret timeout. The key itself is never returned.
    - `safe_mode = Some("I found a problem with your settings, so I'm asking before everything until you check them.")` while the policy is in safe mode.
    - `version = env!("CARGO_PKG_VERSION")`.
  - `Subscribe` connections: agentd writes `Status(..)` first, then each event as one line. On `Lagged` it writes a fresh `Status`. These connections never count in `in_flight`.
- [ ] **Step 1: Failing tests:**
  - `status_reports_protocol_2_and_no_key`;
  - `cloud_ask_publishes_cloud_use_true_then_false`;
  - `set_device_only_publishes_event`;
  - `approve_publishes_changed_with_same_change_id_as_reply`;
  - `subscriber_gets_status_first` (socket);
  - `a_subscriber_does_not_block_restart` (socket, with `PIKKO_RESTART_CHECK_MS=50`: replace the binary as `tests/restart.rs` does, keep a subscriber open, and agentd still exits 75);
  - `lagged_subscriber_gets_fresh_status`.
- [ ] **Step 2:** Run `cargo test --manifest-path core/Cargo.toml --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the workspace tests and clippy. Expected: PASS.
- [ ] **Step 5: Commit** `agentd: status and subscribe events for the desktop`.

### Task 5: agentd locked mode, MPRIS tools and `set_cloud_key`

**Files:**
- Create: `core/pikko-agent/src/lock.rs`, `core/pikko-agent/src/tools/media.rs`.
- Modify: `router.rs`, `tier.rs` (DEFAULTS gains `("media.*", Tier::JustDoesIt)`), `tools/mod.rs`, `service.rs`, `core/agentd/src/{main.rs,fake.rs}`, and `pikko-agent/Cargo.toml` (Linux only: `zbus = { version = "~6.5", default-features = false, features = ["tokio"] }`).
- Test: `core/pikko-agent/tests/{lock.rs,tools_media.rs,router.rs}`.

**Interfaces:**
- **Produces:**
  - `pub trait LockWatch: Send + Sync { fn locked(&self) -> bool; }`
    - `LogindLock::spawn() -> Arc<LogindLock>` (Linux): system bus → `Manager.GetUser(uid)` → the `Display` session → `LockedHint`, updated by `PropertiesChanged`. No display session means unlocked. A read error after the session was found means locked (fail closed).
    - `FileLock(PathBuf)`: locked while the file exists. agentd uses `<socket dir>/fake-locked` under `--fake-system`.
    - `NeverLocked`: Mac.
  - `Service` gains `lock: Arc<dyn LockWatch>`. While locked:
    - `Ask` may only run `Route::Direct` calls to `LOCKED_SAFE_TOOLS = ["media.play", "media.pause", "media.next"]`, with no cloud;
    - anything else, including a `NeedsApproval`, `Approve`, `Undo`, `History`, `SetTier`, `ClearSafeMode`, `EmptyStaging`, `SetDeviceOnly` or `SetCloudKey`, gets `Refused { message: "I can do that after you unlock." }`;
    - `Status`, `Tiers` and `Subscribe` stay allowed.
  - `pub enum MediaCmd { Play, Pause, Next }` and `#[async_trait] pub trait MediaControl: Send + Sync { async fn send(&self, cmd: MediaCmd) -> Result<String, ToolError>; }`
    - `MprisControl` (Linux, zbus session bus): pick the `org.mpris.MediaPlayer2.*` name whose `PlaybackStatus` is `Playing`, else the first one, and call `Play`/`Pause`/`Next`.
    - Messages: "Playing.", "Paused.", "Skipped to the next track.", and "Nothing is playing music right now." when no player exists.
    - The tools `media.play`/`media.pause`/`media.next` take no snapshot. They're registered on Linux only.
  - Router patterns (case-insensitive, after the existing trimming):
    - `^(?:please\s+)?(?:play|resume)(?:\s+(?:the\s+)?music)?$` → `media.play`;
    - `^(?:please\s+)?(?:pause|stop)(?:\s+the)?\s+music$|^pause$` → `media.pause`;
    - `^(?:please\s+)?(?:next|skip)(?:\s+(?:this|the))?\s+(?:song|track)$` → `media.next`.
  - `SetCloudKey { key }`: a trimmed empty key → `Refused { "That key is empty." }`. Otherwise `secrets.set(OPENROUTER_KEY, key)` → `Done { "Saved your OpenRouter key." }`. The key is never logged or echoed.
- [ ] **Step 1: Failing tests:**
  - `locked_refuses_cleanup_with_plain_words`;
  - `locked_allows_play_music` (fake `MediaControl`);
  - `locked_never_uses_cloud` (a cloud-routed ask under fake-cloud while locked → `Refused`, and no `CloudUse` event);
  - `locked_refuses_approve_of_earlier_pending`;
  - `logind_read_error_counts_as_locked` (a `LogindLock` built from a fake property reader);
  - `router_media_patterns` (three positives, plus "play the slides" not matching);
  - `set_cloud_key_stores_and_never_echoes` (the reply contains no part of the key);
  - `set_cloud_key_empty_refused`;
  - `fake_locked_file_locks_agentd` (socket test).
- [ ] **Step 2:** Run `cargo test --manifest-path core/Cargo.toml --workspace`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the workspace tests and clippy on macOS and in the rig (`desktop/docker/rig-run.sh cargo test --manifest-path core/Cargo.toml --workspace`). Expected: PASS on both.
- [ ] **Step 5: Commit** `agentd: locked mode from logind, music controls, and storing the cloud key from a native field`.

### Task 6: Session plumbing: `pikko-session`, `pikko-session-start`, units, portals and the apps' security-context socket

**Files:**
- Create: `desktop/shell-core/{Cargo.toml,src/lib.rs,src/layout.rs,src/autostart.rs}`. This is a GTK-free crate; add `shell-core` and `session` to the workspace members.
- Create: `desktop/session/{Cargo.toml,src/env.rs,src/seccontext.rs,src/systemd.rs,src/bin/pikko-session.rs,src/bin/pikko-session-start.rs}`.
- Create, in `desktop/session/data/`:
  - `wayland-sessions/pikko-preview.desktop`;
  - `labwc/{rc.xml,menu.xml,environment}`;
  - `units/{pikko-session.target,pikko-shell.service,pikko-polkit-stopgap.service}`;
  - `units/xdg-desktop-portal-wlr.service.d/pikko-trusted.conf`;
  - `units/skip/<unit>.d/pikko-skip.conf` for `localsearch-3.service`, `tracker-miner-fs-3.service`, `evolution-source-registry.service`, `evolution-calendar-factory.service`, `evolution-addressbook-factory.service`;
  - `libexec/pikko-not-in-pikko`;
  - `portals/pikko-portals.conf`.
- Test: `desktop/shell-core/tests/{layout.rs,autostart.rs}`, `desktop/session/tests/env.rs`, `desktop/docker/session-tests/{run.sh,t_seccontext.sh}`.

**Interfaces:**
- **Produces:**
  - `pikko_shell_core::layout::xkb_from_gnome_sources(sources: &str) -> Option<XkbLayout>`, which parses GSettings `org.gnome.desktop.input-sources sources` text like `[('xkb', 'us'), ('xkb', 'in+tam'), ('ibus', 'm17n:ta:phonetic')]`. `pub struct XkbLayout { pub layouts: String, pub variants: String }`; for that input it gives `{ layouts: "us,in", variants: ",tam" }`, ignoring non-xkb sources.
  - `pikko_shell_core::autostart::select(user: &[DesktopEntry], system: &[DesktopEntry], allow: &[&str]) -> Vec<String>`. User entries always count unless `Hidden=true`. A system entry counts only if its id is on the allow-list `["gnome-keyring-pkcs11", "gnome-keyring-secrets", "gnome-keyring-ssh", "at-spi-dbus-bus", "xdg-user-dirs", "user-dirs-update-gtk"]`. A user entry with the same id overrides a system one. `pub struct DesktopEntry { pub id: String, pub hidden: bool }`.
  - `pikko-session` (exec'd by the session file):
    - sets `XDG_CURRENT_DESKTOP=Pikko:wlroots`, `XDG_SESSION_DESKTOP=pikko`, `MOZ_ENABLE_WAYLAND=1`, `QT_QPA_PLATFORM=wayland;xcb`, `ELECTRON_OZONE_PLATFORM_HINT=auto`;
    - sets `XKB_DEFAULT_LAYOUT/VARIANT` from `gsettings get org.gnome.desktop.input-sources sources` (fixed argv);
    - execs `labwc -C /usr/share/pikko/labwc -s /usr/libexec/pikko/pikko-session-start`.
  - `pikko-session-start`:
    - binds `wp_security_context_manager_v1` on the real display;
    - creates the listener `$XDG_RUNTIME_DIR/pikko/apps-wayland` with `sandbox_engine = "org.pikkoos.session"`, `app_id = "pikko.apps"`, `instance_id = "session"`;
    - holds `close_fd` open for its whole life;
    - writes `$XDG_RUNTIME_DIR/pikko/trusted.env` = `WAYLAND_DISPLAY=<real name>`;
    - imports `WAYLAND_DISPLAY=<apps socket path>`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_ID`, `DISPLAY` into systemd and D-Bus activation;
    - starts `pikko-session.target`;
    - starts autostart entries in transient scopes;
    - on SIGTERM, stops the target and removes `trusted.env`.
    - The systemd side sits behind `trait SessionManager { fn import_env(&self, vars: &[(String, String)]) -> io::Result<()>; fn start_target(&self, name: &str) -> io::Result<()>; fn launch_scope(&self, desktop_id: &str) -> io::Result<()>; }`. Production uses zbus; under `--features test-hooks`, `PIKKO_SESSION_NO_SYSTEMD=1` gives a recorder.
  - `pikko-shell.service`: `PartOf=graphical-session.target`, `EnvironmentFile=%t/pikko/trusted.env`, `Restart=on-failure`, `RestartSec=1`, `StartLimitIntervalSec=60`, `StartLimitBurst=3`. Task 30 adds `OnFailure=`.
  - `pikko-polkit-stopgap.service` runs `ExecStart=/usr/bin/lxpolkit`.
  - Portal drop-in: `EnvironmentFile=-%t/pikko/trusted.env`.
  - Skip drop-ins: `ExecCondition=/usr/libexec/pikko/pikko-not-in-pikko`, which exits 1 when `XDG_CURRENT_DESKTOP` starts with `Pikko`.
  - `pikko-portals.conf`: `[preferred] default=gtk; org.freedesktop.impl.portal.Screenshot=wlr; org.freedesktop.impl.portal.ScreenCast=wlr`.
  - Session file: `Name=Pikko (preview)`, `Exec=/usr/bin/pikko-session`, `DesktopNames=Pikko;wlroots`, `Type=Application`.
  - **SP1 limit (ruling):** stock labwc can't move its real socket into `$XDG_RUNTIME_DIR/pikko-wl/`. Until `pikko-labwc` (sub-project 2), the real socket stays at labwc's default name and is passed only through `trusted.env`.
- [ ] **Step 1: Failing tests:**
  - `gnome_sources_to_xkb` (the example above, plus empty/None);
  - `allow_list_drops_unlisted_system_entries`;
  - `user_hidden_entry_wins`;
  - `session_env_has_pikko_desktop` (`env::session_env(None)` contains the five variables).
  - Rig `t_seccontext.sh`: `rig_up`, then run `pikko-session-start` (test-hooks, no systemd); a probe client on `apps-wayland` must not see the `zwlr_screencopy_manager_v1` or `zwlr_layer_shell_v1` globals, while the same probe on the real socket does. It also checks that `trusted.env` exists and is removed after SIGTERM.
- [ ] **Step 2:** Run `cargo test --manifest-path desktop/Cargo.toml -p pikko-shell-core` and `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_seccontext`. Expected: FAIL.
- [ ] **Step 3:** Implement. `run.sh NAME…` runs each `t_NAME.sh`, prints `PASS NAME`/`FAIL NAME`, and ends with `ALL SESSION TESTS PASSED` or a non-zero exit.
- [ ] **Step 4:** Rerun both commands, plus `desktop-file-validate desktop/session/data/wayland-sessions/pikko-preview.desktop` and `systemd-analyze verify --user desktop/session/data/units/*.service` in the rig. Expected: PASS, and validators silent.
- [ ] **Step 5: Commit** `desktop: Pikko (preview) session, units, portals and the apps' restricted Wayland socket`.

### Task 7: `pikko-bridge`, the typed bridge with per-surface permissions

**Files:**
- Create: `desktop/bridge/{Cargo.toml,src/lib.rs,src/surface.rs,src/call.rs,src/event.rs,src/decode.rs}`, and add `bridge` to the workspace members. It depends on `pikko-ipc` through `path = "../../core/pikko-ipc"` for `Where`.
- Create: `desktop/ui/src/gen/` (ts-rs output, committed).
- Test: `desktop/bridge/tests/decode.rs`.

**Interfaces:**
- **Produces:**
  - `pub enum Surface { MenuBar, Dock, ControlCentre, NotificationHistory, Banners, Osd, CommandBar, BinWindow, Dialog, WallpaperPicker, TestPage }`
  - `pub struct Envelope { pub id: u32, pub body: Call }`, with `#[serde(deny_unknown_fields)]`.
  - `pub enum Call`: `#[serde(tag = "call", content = "args", rename_all = "snake_case", deny_unknown_fields)]`. Each variant name begins with its namespace. This task defines the `surface_*` and `agent_*` variants; later tasks add theirs and extend the permission table.
    - `SurfaceReady`;
    - `SurfaceSetInputRects { rects: Vec<Rect> }`;
    - `SurfaceRequestHeight { px: u32 }`;
    - `SurfaceClose`;
    - `AgentAsk { text: String }`;
    - `AgentApprove { id: Uuid }`;
    - `AgentDecline { id: Uuid }`;
    - `AgentUndo { change_id: Uuid }`;
    - `AgentStartAssistant`;
    - `AgentSetDeviceOnly { on: bool }`;
    - `AgentTiers`;
    - `AgentHistory`.
  - `impl Call { pub fn namespace(&self) -> Namespace }`, where `pub enum Namespace { Surface, Shell, Agent, Apps, Windows, Net, Bt, Sound, Display, Focus, Notify, Search, Clip, Snippets, Power, Bin, Displays, Wallpaper }`.
  - `pub fn allowed(s: Surface, ns: Namespace) -> bool`. The table, per spec 7.4:

    | Surface | Allowed namespaces |
    |---|---|
    | MenuBar | Surface, Shell, Power |
    | Dock | Surface, Shell, Agent, Apps, Windows |
    | ControlCentre | Surface, Shell, Agent, Net, Bt, Sound, Display, Focus |
    | NotificationHistory, Banners | Surface, Notify |
    | Osd | Surface |
    | CommandBar | Surface, Shell, Agent, Apps, Windows, Search, Clip, Snippets, Power, Bin |
    | BinWindow | Surface, Bin, Agent |
    | Dialog | Surface, Power, Displays |
    | WallpaperPicker | Surface, Wallpaper |
    | TestPage | Surface |

  - `pub const MAX_MESSAGE_BYTES: usize = 65_536;`
  - `pub fn decode(s: Surface, raw: &str) -> Result<Envelope, BridgeError>`, where `pub enum BridgeError { TooBig, Malformed, NotAllowed(Namespace) }`.
  - `pub struct Reply { pub id: u32, pub ok: Option<serde_json::Value>, pub err: Option<String> }`
  - `pub enum Event`, `#[serde(tag = "event", content = "data", rename_all = "snake_case")]`. This task adds:
    - `Indicator { state: IndicatorView }`, where `pub struct IndicatorView { pub kind: String, pub label: String }`;
    - `AgentCard(AgentCard)`;
    - `A11y { high_contrast: bool, reduce_motion: bool, text_scale: f32 }`.
  - `pub enum AgentCard { Working { place: Option<Where> }, Done { message: String, place: Option<Where>, change_id: Option<Uuid> }, NeedsApproval { id: Uuid, summary: String, details: Vec<String>, not_run: Vec<String>, approve_label: String, place: Option<Where> }, Refused { message: String }, Error { message: String }, AssistantOff { safe_mode: Option<String> }, AssistantTooOld }`. `approve_label` defaults to "Go ahead".
  - Every public type derives `ts_rs::TS` with `#[ts(export, export_to = "../ui/src/gen/")]`.
- [ ] **Step 1: Failing tests:**
  - `unknown_field_rejected`;
  - `message_over_64k_rejected_before_parsing`;
  - `dock_may_ask_menubar_may_not` (`NotAllowed(Agent)`);
  - `banners_cannot_touch_net`;
  - `no_call_takes_a_path_or_command` (via ts-rs: no field of `Call` is named `path`, `cmd`, `command`, `url` or `argv`, checked through each variant's `TS::inline()`);
  - `bindings_are_current` (export, then `git diff --exit-code desktop/ui/src/gen` in the test-runner script).
- [ ] **Step 2:** Run `cargo test --manifest-path desktop/Cargo.toml -p pikko-bridge`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (on macOS too). Expected: PASS.
- [ ] **Step 5: Commit** `desktop: typed bridge with per-surface permissions and generated TypeScript types`.

### Task 8: Shell skeleton: the host, `pikko://` scheme, one web process, layer surfaces, UI build and test hooks

**Files:**
- Create: `desktop/shell/{Cargo.toml,build.rs,src/main.rs,src/host/{mod.rs,scheme.rs,view.rs,layer.rs},src/test_hooks.rs}`, and add `shell` to the workspace members (features: `default = []`, `test-hooks = []`).
- Create: `desktop/shell-core/src/test_state.rs`.
- Create: `desktop/ui/{package.json,package-lock.json,tsconfig.json,eslint.config.js,build.mjs}`.
- Create: `desktop/ui/src/lib/{tokens.css,base.css,bridge.ts}` and `desktop/ui/src/surfaces/testpage/index.tsx`.
- Test: `desktop/docker/session-tests/{t_skeleton.sh,t_noload.sh}`.

**Interfaces:**
- **Consumes:** `pikko_bridge::{decode, allowed, Reply, Event, Surface}` and `rig.env`.
- **Produces:**
  - `build.rs` runs `npm ci && node build.mjs` in `desktop/ui` (skipped when `PIKKO_UI_DIST` points at a prebuilt `dist/`), then embeds `dist/**` through a generated `static ASSETS: &[(&str, &[u8], &str /*mime*/)]`.
  - `host::scheme::register(ctx: &webkit6::WebContext, assets: &'static [(&str, &[u8], &str)], dynamic: Rc<dyn Fn(&str) -> Option<(glib::Bytes, String)>>)`. It serves `pikko://shell/<surface>/…` with response header `Content-Security-Policy: default-src pikko:; connect-src 'none'` and `Cache-Control: no-store`, and answers everything else with 404.
  - `host::view::ShellViews::new() -> ShellViews`. It owns one `WebContext` (cache model `DocumentViewer`, memory-pressure limit 150 MB) and one ephemeral `NetworkSession`. `fn create(&mut self, surface: Surface) -> webkit6::WebView` creates every view `related_view` to the first live one. Settings per view: WebGL, media, page cache, HTML5 storage and developer extras off, with developer extras on only in debug + test-hooks builds. A `decide-policy` handler refuses any navigation or new window off `pikko://shell/`, and logs refused URIs into `TestState.refused_loads`. `context-menu` returns `true`. The background is transparent, and the window is shown only after `LoadEvent::Finished`.
  - `host::view::bridge_attach(view: &WebView, surface: Surface, handler: Rc<dyn Fn(Envelope) -> LocalBoxFuture<'static, Result<serde_json::Value, String>>>)`. This is a script message handler with reply, named `pikko`. Decode failures reply `{err}` and are counted.
  - `host::view::emit(view: &WebView, ev: &Event)`, which calls `call_async_javascript_function("window.__pikko.onEvent(e)", Some(&{"e": ev}.to_variant()), …)`.
  - `host::layer::LayerSpec { layer: Layer, anchors: Edges, exclusive: i32, keyboard: KeyboardMode, monitor: Option<gdk::Monitor>, namespace: &'static str }` and `fn layer_window(app: &gtk::Application, spec: &LayerSpec) -> gtk::Window`. `fn set_input_rects(win: &gtk::Window, rects: &[Rect])` uses `gdk::Surface::set_input_region`.
  - `ui/src/lib/bridge.ts`: `call<C extends Call>(c: C): Promise<unknown>` and `on(event: Event["event"], cb)`, using the generated types.
  - Build output: `ui/dist/<surface>/index.html`, with external `index.js`/`index.css` only.
  - Lint rule: `no-restricted-properties`/`no-restricted-syntax` banning `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write` and `dangerouslySetInnerHTML`.
  - `base.css`: `user-select: none` on controls, hidden scroll bars, the focus ring.
  - Test hooks (`--features test-hooks` only): D-Bus `org.pikkoos.ShellTest1` at `/org/pikkoos/ShellTest1`, with `State() -> s` (JSON of `pikko_shell_core::test_state::ShellTestState { surfaces: Vec<SurfaceInfo>, indicator: String, web_process_pids: Vec<u32>, refused_loads: Vec<String>, bridge_errors: u32, banners: u32, held: u32 }`) `OpenTestPage()`, and `CallAs(surface: s, envelope: s) -> s`. `CallAs` runs a bridge envelope through the same `decode` + permission + handler path as that surface's web view, and returns the `Reply` JSON. Rig tests use it to drive host calls without clicking. `SurfaceInfo { kind: String, output: String, visible: bool, has_view: bool }`.
- [ ] **Step 1: Failing rig tests:**
  - `t_skeleton.sh`: the shell starts under `rig_up`; `OpenTestPage()` shows the test page; `rig_pixel` at its centre matches the token `--ink`; `web_process_pids` has length 1 after opening two test pages; a test-page `call({call:"surface_ready"})` replies; `{"id":1,"body":{"call":"surface_ready"},"x":1}` raises `bridge_errors` by 1.
  - `t_noload.sh`: the test page tries `fetch("https://example.com")`, `<img src="http://10.0.2.2/x.png">`, `location = "file:///etc/passwd"` and `window.open("pikko://shell/dock/")`. Expected: `refused_loads` lists the file/http navigations, no TCP socket belongs to `WebKitNetworkProcess` (`ss -tnp`), and the CSP header is present on `pikko://shell/testpage/index.html`.
  - Lint: `desktop/docker/ui-run.sh npx eslint src` fails on a fixture using `innerHTML`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_skeleton t_noload`. Expected: FAIL.
- [ ] **Step 3:** Implement. `ui-run.sh` is created here: a `desktop/docker/ui.Dockerfile` built `FROM mcr.microsoft.com/playwright:v1.65.1-<tag>`. Confirm the tag that exists with `docker manifest inspect` and pin it. It has a `FROM ubuntu:26.04 AS fonts` stage that installs fonts-inter, fonts-sora and fonts-ibm-plex, then copies `/usr/share/fonts/{truetype,opentype}` across.
- [ ] **Step 4:** Rerun. Expected: `ALL SESSION TESTS PASSED`, and eslint flags only the fixture.
- [ ] **Step 5: Commit** `desktop: shell host with embedded pikko:// pages, one web process, layer surfaces and test hooks`.

### Task 9: agentd client and the honest indicator model

**Files:**
- Create: `desktop/shell-core/src/{agent.rs,indicator.rs}`.
- Test: `desktop/shell-core/tests/{agent.rs,indicator.rs}`.

**Interfaces:**
- **Consumes:** `pikko_ipc::{Request, Response, StatusInfo, Where}`.
- **Produces:**
  - `pub struct AgentClient { socket: PathBuf }`, with:
    - `pub async fn ask(&self, text: &str, on_working: impl FnMut(Option<Where>)) -> Result<Response, AgentDown>`, which uses one short-lived connection with `stream: true`;
    - `pub async fn call(&self, req: Request) -> Result<Response, AgentDown>`;
    - `pub fn signals(&self) -> impl Stream<Item = AgentSignal>`, a long-lived `Subscribe` that reconnects with backoff 0.5 s doubling to 5 s.
  - `pub enum AgentSignal { Up(StatusInfo), Down, TooOld, Event(Response) }` and `pub struct AgentDown;`. `TooOld` means agentd answers `Error` to `Subscribe` (protocol 1, pikko 0.3.x). The indicator treats it like `Down`, and the dock shows `AgentCard::AssistantTooOld` ("Pikko's assistant needs an update."). This is why `pikko-desktop` may depend on `pikko (>= 0.3.0)`: CI artifacts install side by side.
  - `pub enum IndicatorKind { Device, DeviceAndCloud, WorkingDevice, UsingCloud, Thinking, Off }`, with `fn label(&self) -> &'static str` returning exactly the Global Constraints labels.
  - `pub struct IndicatorModel`:
    - `fn on_signal(&mut self, s: &AgentSignal, now: Instant)`;
    - `fn on_working(&mut self, w: Option<Where>, now: Instant)`;
    - `fn on_reply(&mut self, now: Instant)`;
    - `fn state(&self, now: Instant) -> IndicatorKind`;
    - `fn next_change(&self, now: Instant) -> Option<Instant>`, used for the 3 s hold timer.
  - Base state = `DeviceAndCloud` if `!device_only && cloud_configured`, else `Device`. `CloudUse{active:true}` gives `UsingCloud` until 3 s after `active:false`. `Down` gives `Off`, and nothing but an `Up` leaves `Off`.
- [ ] **Step 1: Failing tests:**
  - `working_without_route_is_thinking`;
  - `working_device_then_reply_returns_to_base`;
  - `cloud_use_holds_coral_for_3s_after_end` (2.9 s → `UsingCloud`, 3.1 s → base);
  - `cloud_event_from_another_client_turns_coral`;
  - `agent_down_is_assistant_off_and_ignores_stale_working`;
  - `no_key_means_device_label_even_if_not_device_only`.
  - Agent tests use a scripted `UnixListener` fake: `ask_reads_working_lines_then_reply`, `missing_socket_is_agent_down`, `old_agentd_is_reported_too_old` (the fake answers `{"type":"error",…}` to `subscribe`), `event_stream_reconnects_and_indicator_recovers` (the fake closes, `Down` arrives, the fake reopens, `Up` arrives within 6 s).
- [ ] **Step 2:** Run `cargo test --manifest-path desktop/Cargo.toml -p pikko-shell-core`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (on macOS too). Expected: PASS.
- [ ] **Step 5: Commit** `desktop: agentd client and the indicator state machine`.

### Task 10: Native wallpaper and glass slices

**Files:**
- Create: `desktop/shell/src/native/wallpaper.rs` and `desktop/session/data/wallpapers/{sunrise,dawn,night,monsoon}.svg` (drawn from the Main board's `WALLPAPERS` data: sky gradient, sun colour and opacity, three hill colours).
- Create: `desktop/session/data/schemas/org.pikkoos.shell.gschema.xml`.
- Test: `desktop/docker/session-tests/t_wallpaper.sh`.

**Interfaces:**
- **Produces:**
  - GSettings `org.pikkoos.shell`: `wallpaper` (s, default `'sunrise'`, choices sunrise/dawn/night/monsoon) and `wallpaper-per-output` (a{ss}, default `{}`).
  - `native::wallpaper::Wallpapers::attach(app: &gtk::Application, monitor: &gdk::Monitor) -> WallpaperSurface`. It draws a background-layer `gtk::Picture`, rendered once per output size, and frees the SVG after rendering.
  - `fn glass_slice(&self, region: GlassRegion) -> glib::Bytes` (PNG). `pub enum GlassRegion { MenuBar, Dock { height: u32 } }`. The slice is the wallpaper region, blurred once at 1/8 scale (box blur, 3 passes).
  - Slices are served dynamically at `pikko://shell/glass/<output>/<menubar|dock>.png`.
- [ ] **Step 1: Failing rig test** `t_wallpaper.sh`:
  - the pixel at (720, 120) is within ΔE ≤ 3 of the sunrise SVG's rendered value at the same point (the reference PNG is rendered by `rsvg-convert` in the test);
  - after `gsettings set org.pikkoos.shell wallpaper night`, the same pixel changes to the night reference within 2 s;
  - after `rig_output_add`, both outputs have a background surface (`State().surfaces` has two `wallpaper` entries);
  - the glass slice for menubar is 180×4 at 1440×32 (1/8 scale).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_wallpaper`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: native wallpaper per screen and blurred glass slices`.

### Task 11: Wayland worker (toplevels) and app matching

**Files:**
- Create: `desktop/shell/src/wl/{mod.rs,toplevel.rs}` and `desktop/shell-core/src/appmatch.rs`.
- Test: `desktop/shell-core/tests/appmatch.rs`, `desktop/docker/session-tests/t_toplevels.sh`, `desktop/docker/rig/testapp.py` (a GTK4 window with app id `org.pikkoos.TestApp` and title from argv).

**Interfaces:**
- **Produces:**
  - `wl::Worker::spawn(display: &str) -> (WorkerHandle, async_channel::Receiver<WlEvent>)`. It runs its own `wayland-client` connection on a thread and binds `zwlr_foreign_toplevel_manager_v1`. Later tasks add output management, gamma, data-control and screencopy to the same worker.
  - `pub enum WlEvent { Toplevel(ToplevelEvent) }`, where `pub enum ToplevelEvent { New(Toplevel), Changed(Toplevel), Closed(u64) }` and `pub struct Toplevel { pub id: u64, pub app_id: String, pub title: String, pub activated: bool, pub minimised: bool, pub maximised: bool, pub outputs: Vec<String> }`.
  - `WorkerHandle::send(cmd: WlCommand)`, where `pub enum WlCommand { Activate(u64), Minimise(u64), Unminimise(u64), Maximise(u64), Unmaximise(u64), Close(u64) }`.
  - `pikko_shell_core::appmatch::match_app(app_id: &str, apps: &[AppEntry]) -> Option<String>` (a desktop id). It tries the exact `<app_id>.desktop`, then `StartupWMClass` case-insensitive, then the last dotted segment, then snap's `<name>_<name>.desktop`. `pub struct AppEntry { pub id: String, pub name: String, pub wm_class: Option<String> }`.
- [ ] **Step 1: Failing tests:**
  - `exact_id_wins`;
  - `wm_class_matches_case_insensitive`;
  - `snap_firefox_matches` (`firefox` → `firefox_firefox.desktop`);
  - `unknown_returns_none`.
  - Rig `t_toplevels.sh`: start `testapp.py` with the title `"Tax \u202egpj.exe"` (a right-to-left override); the worker reports `New` with that exact title. `Activate` and `Close` work (the window is gone).
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, then `rig-run.sh … run.sh t_toplevels`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: Wayland worker for windows and matching windows to apps`.

### Task 12: Menu bar

**Files:**
- Create: `desktop/ui/src/surfaces/menubar/*`, `desktop/ui/src/lib/components/{Icon.tsx,MenuButton.tsx,Menu.tsx,Indicator.tsx}`, `desktop/shell/src/surfaces/menubar.rs`.
- Create: `desktop/ui/tests/{harness.ts,menubar.spec.ts}`, `desktop/ui/playwright.config.ts`, `desktop/ui/src/lib/mock-bridge.ts`.
- Modify: `bridge/src/call.rs` (`ShellOpen { target: ShellTarget }` and `PowerRequest { action: PowerAction }`, with `pub enum ShellTarget { AskBar, ControlCentre, Notifications, CommandBar, About, BinWindow, WallpaperPicker }` and `pub enum PowerAction { LogOut, Restart, ShutDown, Lock, Sleep }`), `bridge/src/event.rs` (`MenuBar { front_app: Option<String>, clock: String, wifi: Option<WifiView>, battery: Option<BatteryView> }`).
- Test: `desktop/docker/session-tests/t_menubar.sh`.

**Interfaces:**
- **Consumes:** `IndicatorModel` (Task 9), toplevels and `match_app` (Task 11), glass slices (Task 10), UPower over zbus (`DisplayDevice.Percentage`/`State`), NetworkManager over zbus (`PrimaryConnection` → SSID and strength).
- **Produces:**
  - One menu bar per output: top layer, 32 px exclusive zone, keyboard `OnDemand`.
  - Left side: Pikko mark → menu, front app name, **Ask to change** (`ShellOpen{AskBar}`; the ask bar placeholder becomes "Ask to change {app}", and the app name is never sent to agentd).
  - Right side: indicator, Wi-Fi, battery %, clock (`org.gnome.desktop.interface clock-format`), control-centre button.
  - M1 menu items: **About** (a small card: "Pikko OS preview on Ubuntu 26.04 LTS" and the version) and **Log out** (`PowerRequest{LogOut}` → logind `TerminateSession($XDG_SESSION_ID)`; Task 29 swaps in the full flow). Later tasks add Lock, Restart and Shut down. Settings and Switch user are hidden in SP1.
  - Playwright harness: `mount(page, surface, state)` serves `dist/` from a local static server with header CSP `default-src 'self'; connect-src 'none'`, installs `mock-bridge.ts` (records calls, injects events) and draws the sunrise wallpaper behind at 1440×900.
- [ ] **Step 1: Failing tests:**
  - Playwright `menubar.spec.ts`:
    - `indicator labels follow events`: each of the six `IndicatorView`s shows its exact label as `aria-label`;
    - `thinking is grey, cloud is coral`: the computed colours are the token values;
    - `pikko menu is keyboard reachable` (Tab to the mark, Enter, arrows, Esc returns focus);
    - `ask to change does not call agent`: the mock recorded only `shell_open`;
    - `golden menubar`: `toHaveScreenshot('menubar.png')` at 1440×900;
    - axe: no serious or critical violations.
  - Rig `t_menubar.sh`: with dbusmock `upower` at 82% and `networkmanager` with one AP, the a11y dump has "82%"; the front app name becomes "TestApp" after `testapp.py` is focused; `State().surfaces` has one `menubar` per output.
- [ ] **Step 2:** Run `desktop/docker/ui-run.sh npx playwright test menubar` and `rig-run.sh … run.sh t_menubar`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS. Goldens are created on the first run with `--update-snapshots` and committed for founder approval at the M1 VM run.
- [ ] **Step 5: Commit** `desktop: menu bar with honest AI indicator`.

### Task 13: Dock, ask bar, reply and approval cards, "Assistant off", and `org.pikkoos.Shell1`

**Files:**
- Create: `desktop/ui/src/surfaces/dock/*`, `desktop/ui/src/lib/components/{Card.tsx,Chip.tsx,Button.tsx}`, `desktop/shell/src/surfaces/dock.rs`, `desktop/shell/src/services/{apps.rs,systemd.rs}`, `desktop/shell/src/dbus_shell.rs`, `desktop/shell/src/bin/pikko-shellctl.rs`.
- Modify: `bridge` (`AppsList`, `AppsLaunch { desktop_id: String }`, `WindowsAct { id: u64, action: WindowAction }` with `pub enum WindowAction { Activate, Minimise, Maximise, Close }`; events `Dock { pinned: Vec<DockApp>, running: Vec<DockApp> }` and `AgentCard`), the gschema (`pinned-apps` as, default `['firefox_firefox.desktop', 'firefox.desktop', 'org.gnome.Nautilus.desktop', 'org.gnome.Ptyxis.desktop']`; uninstalled ids are skipped).
- Test: `desktop/ui/tests/dock.spec.ts`, `desktop/docker/session-tests/t_ask.sh`.

**Interfaces:**
- **Consumes:** `AgentClient`, `IndicatorModel`, toplevels, `match_app`.
- **Produces:**
  - Dock on the main output: top layer, exclusive zone = dock height, keyboard `OnDemand`. The surface is taller than the dock so cards can grow above it; input rects cover only the visible content.
  - Order: ask bar with chips, microphone (says "Voice is coming soon"), pinned apps, running apps (dot under each), All apps (opens the command bar in M2; hidden in M1).
  - Clicking a running app raises it; clicking again minimises it.
  - `services::apps::launch(desktop_id: &str) -> Result<(), LaunchError>` accepts only ids in `gio::AppInfo::all()` with `should_show()`. It launches through `gio::DesktopAppInfo` into a systemd transient scope `app-pikko-<id>-<rand>.scope`, so apps survive a shell restart.
  - Cards:
    - **Working**: "Working on this device…" / "…in the cloud" / "Thinking…".
    - **Done**: message, where-tag ("on this device"/"in the cloud"), **Undo** (sends `AgentUndo{change_id}`; shown only with a `change_id`), **Close**.
    - **Needs your OK**: summary, the exact details list, a "Not run yet" list, [`approve_label`] / **Not now**.
    - **Refused / error**: plain words, plus **Try again** for errors.
  - The approve button disables itself on the first click, until a reply comes.
  - **Assistant off** (9.5.9): the card says "Pikko's assistant isn't running" with **Start it**, which calls systemd `StartUnit("pikko-agentd.service", "replace")` on the user bus (the only unit name accepted). In safe mode, the card shows the safe-mode message with **Check my settings**, which opens the control centre at "What the AI does without asking" (Settings arrives in SP4).
  - D-Bus `org.pikkoos.Shell1` at `/org/pikkoos/Shell1`: method `FocusAskBar()`. Later tasks add one method per shortcut.
  - `pikko-shellctl <verb>`: a clap enum mapped one-to-one to `Shell1` methods. It has no free-form arguments.
  - labwc `rc.xml`: `Super_L` with `onRelease="yes"` → `Execute pikko-shellctl focus-ask-bar`.
- [ ] **Step 1: Failing tests:**
  - Playwright `dock.spec.ts`:
    - `approve_double_click_sends_one_request` (the mock records exactly one `agent_approve`);
    - `undo hidden without change_id`;
    - `undo sends its own change_id`;
    - `approval shows exact details and label "Free up 22 GB"`;
    - `assistant off card offers Start it`;
    - `too old card says "Pikko's assistant needs an update."`;
    - `reply card is a polite live region`;
    - `Esc closes card and focus returns to ask bar`;
    - goldens for `dock-idle`, `dock-approval`, `dock-done` at 1440×900;
    - axe clean.
  - Rig `t_ask.sh` (agentd `--fake-system`):
    - `rig_key super` focuses the ask bar;
    - `rig_type "free up space"` + Enter shows an approval card with "Free up";
    - Enter on the approve button gives a done card with Undo; Undo gives "Put back";
    - killing agentd gives the indicator `Assistant off` within 2 s, and restarting it gives `AI on device` within 6 s;
    - `AppsLaunch` for an unlisted id is refused.
- [ ] **Step 2:** Run `ui-run.sh npx playwright test dock` and `rig-run.sh … run.sh t_ask`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: dock with ask bar, reply and approval cards, and assistant-off state`.

### Task 14: Pikko labwc theme, title bars, Alt+Tab and root menu

**Files:**
- Create: `desktop/session/data/themes/Pikko/labwc/themerc` and `desktop/session/data/themes/Pikko/labwc/*.svg` (window buttons from the prototype paths).
- Modify: `desktop/session/data/labwc/{rc.xml,menu.xml}`.
- Test: `desktop/docker/session-tests/t_theme.sh`.

**Interfaces:**
- **Produces:**
  - `rc.xml`:
    - `<theme><name>Pikko</name><cornerRadius>12</cornerRadius><font place="ActiveWindow"><name>Inter</name><size>10</size><weight>Bold</weight></font>…</theme>`;
    - `<core><decoration>server</decoration></core>`;
    - window switcher OSD in the Pikko style;
    - keybinds: Alt+Tab (`NextWindow`), Alt+F4 (`Close`), Super+Left/Right (`SnapToEdge`), Super+Up (`ToggleMaximize`), Super+Shift+Left/Right (`MoveToOutput`), Super+H (`Iconify`), Super+Plus/Minus (`ZoomIn`/`ZoomOut`).
  - `themerc`: title bar height 40 px, dark-glass active and inactive colours from the ink token, drop shadows on, rounded top corners.
  - `menu.xml` root menu: **Terminal** (`Execute pikko-shellctl open-terminal`) and **Log out** (`Exit`).
  - GTK apps follow the colour scheme: the session exports `GTK_THEME` unset, and `pikko-session-start` sets `org.gnome.desktop.interface color-scheme 'prefer-dark'` only when the user has never set it (`gsettings writable` + `get` = default).
- [ ] **Step 1: Failing rig test** `t_theme.sh`:
  - `testapp.py` with SSD has a 40 px title bar (the `rig_pixel` column scan finds the ink colour for exactly rows 0–39 above the client);
  - Alt+Tab shows the OSD (a screenshot pixel at the screen centre changes);
  - root right-click (`rig_key` can't click → the test binds `W-F10` to `ShowMenu root-menu` in `labwc-test/rc.xml`) shows the "Terminal" and "Log out" items in the AT-SPI dump;
  - `labwc --reconfigure` logs no theme parse errors.
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_theme`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: Pikko title bars, window switcher and root menu`.

### Task 15: `pikko-mem`, the `pikko-desktop` package and CI with the 300 MB gate

**Files:**
- Create: `desktop/shell-core/src/mem.rs` and `desktop/session/src/bin/pikko-mem.rs`.
- Create: `desktop/docker/{package.Dockerfile,package-test.sh}` and `desktop/docker/session-tests/t_memory.sh`.
- Modify: `desktop/shell/Cargo.toml` (`[package.metadata.deb]`), `.github/workflows/ci.yml`.
- Test: `desktop/shell-core/tests/mem.rs`.

**Interfaces:**
- **Produces:**
  - `pikko_shell_core::mem::{ProcMem { pid: u32, ppid: u32, comm: String, pss_kb: u64 }, Group { Compositor, Shell, WebPages, WebNetwork, Assistant, Other }, MemSummary { by_group: BTreeMap<Group, u64>, top_other: Vec<(String, u64)> }}`.
  - `fn summarize(procs: &[ProcMem], shell_pid: Option<u32>) -> MemSummary`. `labwc`/`pikko-labwc` count as Compositor, `pikko-shell` as Shell, `WebKitWebProcess`/`WebKitNetworkProcess` whose ancestor is the shell as WebPages/WebNetwork, and `agentd` as Assistant.
  - `fn words(s: &MemSummary) -> String`, giving exactly: `"Pikko's desktop is using {total} MB (screen manager {c} MB, desktop {s} MB, pages {w} MB, network {n} MB). The assistant is using {a} MB."`, plus `" {name} is using the most of everything else ({mb} MB)."` when another process is above 100 MB.
  - CLI `pikko-mem [--json] [--gate shell+compositor=<MB>]` reads `/proc/*/smaps_rollup` for the current uid. A failed gate exits 1 with `"Over the limit: shell + compositor {x} MB > {limit} MB"`.
  - Package `pikko-desktop` (cargo-deb ~2.12, `maintainer-scripts` none):
    - `/usr/bin/{pikko-shell,pikko-shellctl,pikko-session,pikko-mem}`;
    - `/usr/libexec/pikko/{pikko-session-start,pikko-not-in-pikko}`;
    - `/usr/share/wayland-sessions/pikko-preview.desktop`;
    - `/usr/share/pikko/{labwc,wallpapers}`;
    - `/usr/share/themes/Pikko/labwc`;
    - `/usr/lib/systemd/user/…` with drop-ins;
    - `/usr/share/glib-2.0/schemas/org.pikkoos.shell.gschema.xml`;
    - `/usr/share/xdg-desktop-portal/pikko-portals.conf`.
  - Depends: `$auto, pikko (>= 0.3.0), labwc, libgtk4-layer-shell0, libwebkitgtk-6.0-4, xdg-desktop-portal-wlr, xdg-desktop-portal-gtk, gnome-keyring, swaylock, lxpolkit, wl-mirror, wireplumber, pipewire-bin, fonts-inter, fonts-sora, fonts-ibm-plex, librsvg2-common`. Recommends: `network-manager, upower, ptyxis | gnome-terminal | foot`.
  - **Ruling:** in SP1, `pikko-desktop` is built and uploaded as a CI artifact for amd64 and arm64. It isn't added to the apt pool or to `release.yml`. Testers install it from artifacts.
  - CI jobs, all `ubuntu:26.04` in Docker:
    - `desktop-logic` (ubuntu-24.04 + macos-15: shell-core and bridge tests + clippy);
    - `desktop-ui` (`ui-run.sh npm ci && npx eslint src && npx playwright test`);
    - `desktop-session` (`rig-run.sh desktop/docker/session-tests/run.sh` all + `t_memory`);
    - `desktop-package` (matrix amd64/arm64: build, then `package-test.sh`, then upload).
- [ ] **Step 1: Failing tests:**
  - `summarize_groups_webkit_children_of_shell_only` (a WebKit process from another parent is Other);
  - `words_exact_sentence`;
  - `gate_fails_over_limit`.
  - Rig `t_memory.sh`: after `rig_up` + shell + agentd `--fake-system` and a 20 s settle, `pikko-mem --gate shell+compositor=300` exits 0 and prints the sentence.
  - `package-test.sh`:
    - install `pikko` + `pikko-desktop` debs into a clean `ubuntu:26.04`;
    - `desktop-file-validate` the session file;
    - `glib-compile-schemas --strict --dry-run /usr/share/glib-2.0/schemas`;
    - `systemd-analyze verify --user` the units;
    - `python3 -c` XML-parse `rc.xml`/`menu.xml`;
    - `strings /usr/bin/pikko-shell | grep -c ShellTest1` = 0;
    - no `/var/lib/dpkg/info/pikko-desktop.*` scripts exist;
    - start `(exec -a pikko-shell sleep 600) &` as user `tester`, reinstall, and the PID is still alive (nothing in the package kills or restarts a running shell);
    - purge leaves the sha256 of `/home/tester` unchanged and removes `/usr/bin/pikko-shell`;
    - `lintian` shows no errors.

    It prints `DESKTOP PACKAGE TEST OK`.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, `rig-run.sh … run.sh t_memory`, and `docker build -f desktop/docker/package.Dockerfile -t pikko-desktop-pkg . && docker run --rm pikko-desktop-pkg`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun all three, plus `shellcheck desktop/docker/*.sh desktop/docker/**/*.sh`. Expected: PASS, `DESKTOP PACKAGE TEST OK`, and a memory line ≤ 300 MB.
- [ ] **Step 5: Commit** `desktop: pikko-mem, the pikko-desktop package and CI with the 300 MB gate`.

### Task 16: M1 founder VM run (controller only, founder present)

- [ ] CI is green on the branch: core, desktop-logic, desktop-ui, desktop-session and desktop-package.
- [ ] On the founder's Ubuntu 26.04 VM, install the CI-artifact `pikko` and `pikko-desktop` debs for the VM's architecture. Show the exact `apt install ./…deb` command first. The founder runs it and types the sudo password.
- [ ] Log out. On the login screen, "Pikko (preview)" is listed. The founder signs in, typing his own password.
- [ ] Desktop checklist:
  - wallpaper, menu bar and dock appear with no white flash;
  - the indicator reads "AI on device";
  - a Super tap focuses the ask bar.
- [ ] Ask "free up space" → the card shows exact items and "Free up …" → approve → done card with Undo → Undo → "Put back: …".
- [ ] Log out from the Pikko menu. You're back on Ubuntu's login screen.
- [ ] `pikko-mem` reading, taken in the session before logging out: record it in the milestone tracking issue. The founder approves or rejects the goldens committed so far (menubar, dock-*).
- [ ] `systemctl --user list-units --state=running` inside the session: unexpected Ubuntu services go into the skip list (a follow-up commit to Task 6's data, with the tests rerun).

---

## Milestone M2 · Everyday controls

### Task 17: Wi-Fi and the native secret prompt (NetworkManager secret agent)

Covers 9.2.15 for Wi-Fi, part of 9.2.6.

**Files:**
- Create: `desktop/shell/src/services/{nm.rs,nm_agent.rs}`, `desktop/shell/src/native/secret_prompt.rs`.
- Modify: `bridge` (`NetWifiList`, `NetWifiSetEnabled { on: bool }`, `NetWifiConnect { ap_token: String }`; event `Wifi { enabled: bool, networks: Vec<WifiNet> }`, where `WifiNet { token: String, ssid: String, strength: u8, secure: bool, active: bool }`).
- Test: `desktop/docker/session-tests/t_wifi.sh`, `desktop/docker/rig/nm_agent_probe.py`.

**Interfaces:**
- **Produces:**
  - The SSID is decoded lossily from bytes, with control characters stripped and capped at 32 chars. Tokens are opaque, host-issued ids for `(device, AP object path)` and are valid only for the current list.
  - `nm_agent::register(conn: &zbus::Connection)`: exports `org.freedesktop.NetworkManager.SecretAgent` at `/org/freedesktop/NetworkManager/SecretAgent` and registers with `AgentManager.RegisterWithCapabilities(identifier = "org.pikkoos.shell", capabilities = 0)`.
    - `GetSecrets` for `802-11-wireless-security` shows the native prompt and returns `{psk}`.
    - **Cancel** returns `org.freedesktop.NetworkManager.SecretAgent.UserCanceled`.
    - `CancelGetSecrets` closes the prompt.
    - On shell exit, the agent unregisters (process exit drops the bus name, which NM treats as cancel).
  - `native::secret_prompt::ask(title: &str, network_name: &str) -> impl Future<Output = Option<glib::GString>>`: an overlay layer surface with keyboard `Exclusive`, a `gtk::PasswordEntry` with show-text toggle, and **Connect**/**Cancel**. It's labelled "Password for {name}". The text is cleared from the entry buffer right after reading.
- [ ] **Step 1: Failing rig tests** `t_wifi.sh` (dbusmock `networkmanager` with a secured AP named `"Home\x07-5G"` and a recording agent manager):
  - the list event shows `Home-5G`;
  - connect (`CallAs ControlCentre net_wifi_connect` with the listed token) → the native prompt exists (AT-SPI role `password text`) and no web view's DOM contains an `<input type=password>` (test hook dumps the DOM input types);
  - `rig_type "hunter22"` + Enter → `GetSecrets` returned `psk = hunter22` to the probe;
  - **Cancel** → `UserCanceled`;
  - `shell_exit_during_secret_prompt_cancels_request`: kill the shell with the prompt open → the probe sees the agent's bus name vanish and the pending call fail. A restarted shell re-registers within 3 s.
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_wifi`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: Wi-Fi list and the native password prompt as NetworkManager's secret agent`.

### Task 18: Control centre panel

Covers 9.2.6.

**Files:**
- Create: `desktop/ui/src/surfaces/control/*`, `desktop/ui/src/lib/components/{Tile.tsx,Slider.tsx,Segmented.tsx}`, `desktop/shell/src/surfaces/panel.rs`, `desktop/shell/src/services/{sound.rs,brightness.rs,bluez.rs}`, `desktop/shell/src/wl/gamma.rs`.
- Modify: `bridge` (`BtSetPowered { on }`, `SoundSetVolume { percent: u8 }`, `SoundSetOutput { node: u32 }`, `DisplaySetBrightness { percent: u8 }`, `DisplayNightLight { on }`, `FocusSet { on }`; event `Control { … }`), the gschema (`focus` b false, `night-light` b false, `night-light-temperature` u 4500), `dbus_shell.rs` (`ToggleControlCentre()`), `rc.xml` (Super+C).
- Test: `desktop/ui/tests/control.spec.ts`, `desktop/docker/session-tests/t_control.sh`.

**Interfaces:**
- **Consumes:** Task 17's Wi-Fi tile and list, `AgentClient` (`SetDeviceOnly`, `Tiers`, `Status`).
- **Produces:**
  - `panel::PanelHost` opens on the button or Super+C on the output where it was opened, in the overlay layer. It closes on Esc or a click outside, and frees its view 60 s after closing (`State().surfaces` `has_view=false`).
  - Tiles: Wi-Fi, Bluetooth (BlueZ `Adapter1.Powered`), Focus, Night light (`zwlr_gamma_control_manager_v1` per output; a ramp from the blackbody approximation at `night-light-temperature`).
  - Sliders:
    - Brightness: logind `Session.SetBrightness("backlight", name, value)` on `$XDG_SESSION_ID`, read from `/sys/class/backlight/*/{brightness,max_brightness}`. It's hidden when there's no backlight.
    - Sound: fixed argv `wpctl set-volume @DEFAULT_AUDIO_SINK@ <n>% -l 1.0` and `wpctl get-volume @DEFAULT_AUDIO_SINK@`. Outputs come from `pw-dump` JSON (`media.class == "Audio/Sink"`). `wpctl set-default <id>` accepts only ids from that list.
    - Slider changes are the user acting directly. They never go to agentd.
  - "Where the AI may run": **This device only** / **Device + cloud**, with the board's explanation text. It sends `AgentSetDeviceOnly`.
  - "What the AI does without asking": a read-only summary from `Tiers`, grouped as on the Control board ("Just does it", "Asks first", "Only you"). Under `test-hooks`, the sysfs root is overridable with `PIKKO_SYSFS_ROOT`.
- [ ] **Step 1: Failing tests:**
  - Playwright:
    - `sliders move by keyboard arrows in 5% steps`;
    - `device-only segmented sends agent_set_device_only`;
    - `tier summary is read-only` (no buttons inside);
    - `Esc closes`;
    - golden `control` at 1440×900;
    - axe clean.
  - Rig `t_control.sh`:
    - Super+C opens the panel;
    - the brightness slider writes through the logind mock (`SetBrightness` recorded with the expected value against a fake sysfs);
    - Night light on → gamma control bound on every output (test hook);
    - Bluetooth toggle → the mock `Powered=false`;
    - 65 s after closing, `has_view=false`;
    - `SoundSetOutput{node: 99999}` (not listed) is refused.
- [ ] **Step 2:** Run `ui-run.sh npx playwright test control` and `rig-run.sh … run.sh t_control`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: control centre with tiles, sliders and where-the-AI-runs`.

### Task 19: Notification server and store

Covers the logic half of 9.2.7.

**Files:**
- Create: `desktop/shell-core/src/notify.rs` and `desktop/shell/src/services/notifications.rs`.
- Test: `desktop/shell-core/tests/notify.rs`, `desktop/docker/session-tests/t_notify.sh`.

**Interfaces:**
- **Produces:**
  - `pub struct NotificationStore`:
    - `fn notify(&mut self, n: Incoming, now: Instant) -> u32` (honours `replaces_id`);
    - `fn close(&mut self, id: u32, reason: CloseReason)`;
    - `fn banners(&self) -> Vec<Shown>`, at most 3, oldest first; extras queue;
    - `fn history(&self) -> Vec<(String /*app*/, Vec<Shown>)>`, grouped by app, newest first, capped at 200 items in memory;
    - `fn set_hold(&mut self, reason: HoldReason, on: bool)`, where `pub enum HoldReason { Focus, Locked, Presenting, ComputerControl }`. While any hold is on, new items go to history only.
    - `fn tick(&mut self, now: Instant) -> Vec<(u32, CloseReason)>`: the default banner timeout is 5 s, `expire_timeout = 0` never expires, and `-1` means the default.
    - `fn clear_all(&mut self)`.
  - `Incoming { app_name, summary, body, actions: Vec<(String, String)>, expire_timeout: i32, replaces_id: u32, desktop_entry: Option<String> }` is stored as plain text: control characters stripped, summary ≤ 200 chars, body ≤ 1000 chars, no markup interpretation.
  - `org.freedesktop.Notifications` server:
    - `GetCapabilities` → `["actions", "body", "persistence"]` (no `body-markup`, `body-hyperlinks` or `body-images`);
    - `GetServerInformation` → `("Pikko", "Pikko OS", <version>, "1.2")`;
    - signals `NotificationClosed(id, reason)` and `ActionInvoked(id, key)`.
  - Locked hold comes from logind `LockedHint`. Focus comes from GSettings `focus`.
- [ ] **Step 1: Failing tests:**
  - `fourth_banner_queues`;
  - `replaces_id_updates_in_place`;
  - `focus_holds_banners_into_history`;
  - `locked_hold_same`;
  - `timeout_zero_never_expires`;
  - `closed_reason_codes` (expired 1, dismissed 2, closed by call 3);
  - `markup_and_img_in_body_stay_text_and_load_nothing` (store level: body `"<b>x</b><img src=http://e/x>"` is kept verbatim as text, and a 100 KB body is truncated to 1000 chars).
  - Rig `t_notify.sh`:
    - `notify-send -a Files "Done" "Copied"` → `State().banners == 1`;
    - `gdbus call … GetCapabilities` equals the list;
    - with Focus on, `held` increases and `banners` stays 0.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core` and `rig-run.sh … run.sh t_notify`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: freedesktop notification server with in-memory history and holds`.

### Task 20: Banners, notification history and the OSD

Covers the surfaces of 9.2.7.

**Files:**
- Create: `desktop/ui/src/surfaces/{banners,history,osd}/*` and `desktop/shell/src/surfaces/{banners.rs,history.rs,osd.rs}`.
- Modify: `bridge` (`NotifyDismiss { id }`, `NotifyAction { id, key }`, `NotifyClearAll`; events `Banners(Vec<NotificationView>)`, `History(Vec<AppGroup>)`, `Osd { kind: OsdKind, percent: u8 }`), `dbus_shell.rs` (`ToggleNotifications()`, `VolumeStep(i32)`, `BrightnessStep(i32)`, `MuteToggle()`), `rc.xml` (Super+N; `XF86AudioRaiseVolume`/`Lower`/`Mute` and `XF86MonBrightnessUp`/`Down` → `pikko-shellctl`).
- Test: `desktop/ui/tests/notifications.spec.ts`, `desktop/docker/session-tests/t_banners.sh`.

**Interfaces:**
- **Produces:**
  - Banners: top-right of the main output, overlay layer, `role="status"`, at most 3.
  - History panel: opened by the clock or Super+N, uses the Task 18 `PanelHost` lifetime rules, grouped by app, **Clear all**.
  - OSD: shown 1.5 s after a volume or brightness change made through the shell.
  - All text goes in as text nodes.
- [ ] **Step 1: Failing tests:**
  - Playwright:
    - `body markup renders literally` (the DOM text equals the raw string, and there are zero `img` elements);
    - `action buttons call notify_action with key`;
    - `clear all`;
    - goldens `banners-3`, `history`, `osd-volume`;
    - axe clean.
  - Rig `t_banners.sh`:
    - a `notify-send` body with `<img src="http://10.0.2.2/x">` makes no new socket (`ss`), and `refused_loads` doesn't grow;
    - `pikko-shellctl volume-up` shows the OSD surface (it appears in `State().surfaces`, then is gone after 2 s);
    - the clock click → history opens (via `ToggleNotifications`).
- [ ] **Step 2:** Run `ui-run.sh … notifications` and `rig-run.sh … run.sh t_banners`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: notification banners, history panel and volume/brightness OSD`.

### Task 21: Command bar: surface, All mode and calculator

Covers 9.2.8, part 1.

**Files:**
- Create: `desktop/shell-core/src/{launcher.rs,calc.rs,recent.rs}`, `desktop/ui/src/surfaces/cmdbar/*`, `desktop/shell/src/surfaces/cmdbar.rs`.
- Modify: `bridge` (`SearchQuery { text: String, mode: SearchMode }`, `SearchOpen { token: String }`, `SearchAction { token: String, action: ResultAction }`, with `pub enum SearchMode { All, Clipboard, Snippets, Windows, AiChat }` and `pub enum ResultAction { Open, OpenWith { desktop_id: String }, CopyPath, PinToDock }`; event `Results { query_id: u32, groups: Vec<ResultGroup> }`), `dbus_shell.rs` (`ToggleCommandBar()`), `rc.xml` (Super+Space), the dock's All apps button.
- Test: `desktop/shell-core/tests/{launcher.rs,calc.rs}`, `desktop/ui/tests/cmdbar.spec.ts`, `desktop/docker/session-tests/t_cmdbar.sh`.

**Interfaces:**
- **Produces:**
  - `launcher::rank(query: &str, items: &[Candidate], uses: &HashMap<String, u32>) -> Vec<Scored>`: prefix matches beat word-start matches, which beat subsequence matches; use count breaks ties, then the name. Launch counts live in `~/.local/state/pikko/launch-counts.json`.
  - `recent::recent_files(xbel: &Path, max: usize) -> Vec<PathBuf>` (GTK `recently-used.xbel`).
  - `recent::name_search(home: &Path, needle: &str, budget: SearchBudget) -> Vec<PathBuf>`: `SearchBudget { max_depth: 4, max_entries: 5000, max_time: Duration::from_millis(300) }`, skipping dot-folders. There's no indexer.
  - `calc::evaluate(input: &str, now: DateTime<Local>) -> Option<String>`: arithmetic, `%`/`% of`, units (length, mass, temperature, data size), `days until <date>`, and `<time> <tz> in <city>` (chrono-tz). **Ruling:** no currency until agentd publishes rates.
  - Groups: Apps, Files, Settings (control-centre items that open the panel), Commands (Lock, Sleep; Task 29 adds Log out, Restart, Shut down; Task 28 adds Empty Bin), Calculator. At most 8 per group.
  - `SearchOpen` takes only tokens issued by the latest `Results`.
  - Detail pane and the Actions menu: Open, Open with, Copy path, Pin to dock.
  - The overlay opens on the output under the pointer, with keyboard `Exclusive`. Its view is kept 5 min after first open, then freed.
- [ ] **Step 1: Failing tests:**
  - `calc("2+3*4") == Some("14")`;
  - `calc("15% of 2400") == Some("360")`;
  - `calc("5 km in miles") == Some("3.11 miles")`;
  - `calc("100 f in c") == Some("37.78 °C")`;
  - `days until 14 Jan` with now = 2026-11-30 → `Some("45 days")`;
  - `"10 am IST in London"` on 2026-11-30 → `Some("4:30 am GMT")`;
  - `calc("rm -rf /") == None`;
  - `prefix_beats_subsequence`;
  - `uses_break_ties`;
  - `name_search_respects_budget` (a 10,000-file tree returns within 400 ms with ≤ 5000 entries visited);
  - `open_rejects_unknown_token`.
  - Playwright:
    - `arrow keys move selection, Enter opens`;
    - `Esc closes and focus returns`;
    - `actions menu by keyboard`;
    - golden `cmdbar-all`;
    - axe clean.
  - Rig `t_cmdbar.sh`:
    - Super+Space opens; typing "Test" lists TestApp; Enter launches it (a new toplevel);
    - 5 min + 5 s after close (with `PIKKO_CMDBAR_KEEP_S=10` under test-hooks), `has_view=false`.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, `ui-run.sh … cmdbar` and `rig-run.sh … run.sh t_cmdbar`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: command bar with apps, files, commands and calculator`.

### Task 22: Command bar: Clipboard, Snippets, Windows and AI chat modes

Covers 9.2.8, part 2.

**Files:**
- Create: `desktop/shell-core/src/{clip.rs,snippets.rs}` and `desktop/shell/src/wl/clip.rs`.
- Modify: the cmdbar UI and host; `bridge` (`ClipList`, `ClipPin { id: u64, on: bool }`, `ClipCopy { id: u64 }`, `SnippetList`, `SnippetSave { id: Option<u64>, short: String, text: String }`, `SnippetDelete { id: u64 }`, `SnippetCopy { id: u64 }`, `WindowsList`).
- Test: `desktop/shell-core/tests/{clip.rs,snippets.rs}`, `desktop/ui/tests/cmdbar-modes.spec.ts`, `desktop/docker/session-tests/t_clip.sh`.

**Interfaces:**
- **Produces:**
  - `clip::History`:
    - `fn offer(&mut self, mimes: &[String], read: impl FnOnce(&str) -> Option<Vec<u8>>) -> bool`. If any mime is `x-kde-passwordManagerHint` it returns `false` before reading.
    - Text up to 64 KB is stored. Images (`image/png`) up to 2 MB are stored as bytes.
    - `const CAP: usize = 50`.
    - `fn pin(&mut self, id, on)`. Pins are saved to `~/.local/share/pikko/clipboard/pins.json` (text only; the folder its own, 0700, the file 0600; Task 22 review I3); everything else stays in memory.
  - `wl::clip` watches the selection through `ext_data_control_manager_v1`, falling back to `zwlr_data_control_manager_v1`, and sets the selection on `ClipCopy`/`SnippetCopy`.
  - `snippets::Store` is saved to `~/.config/pikko/snippets.json`. **Ruling:** "paste" copies the snippet to the clipboard and says "Copied. Press Ctrl+V to paste." Typing into apps needs the input-method design, which comes later.
  - Windows mode lists toplevels with switch, maximise, minimise and close (`WindowsAct`). Halves, thirds and next-screen wait for sub-project 2.
  - AI chat: a thread of `agent_ask` turns, with a where-tag on each reply, kept in memory and dropped when the view is freed.
- [ ] **Step 1: Failing tests:**
  - `password_manager_hint_never_stored` (the read closure is never called);
  - `cap_50_drops_oldest_unpinned`;
  - `pins_survive_reload_unpinned_do_not`;
  - `snippet_search_by_short_and_text`.
  - Playwright:
    - `clipboard mode shows "Don’t save from password managers" note`;
    - `windows mode close sends windows_act`;
    - `ai chat shows where tag per reply`;
    - goldens `cmdbar-clipboard`, `cmdbar-ai`.
  - Rig `t_clip.sh`: `wl-copy "hello"` (wl-clipboard in the rig) → `ClipList` has "hello"; `wl-copy` with the password hint mime offered (a small Python data-control source in rig) → not listed.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, `ui-run.sh … cmdbar-modes` and `rig-run.sh … run.sh t_clip`. Expected: FAIL.
- [ ] **Step 3:** Implement. Add `wl-clipboard` to `rig.Dockerfile`.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: command bar clipboard, snippets, windows and AI chat`.

### Task 23: Remaining shortcuts, Print, and the swaylock and lxpolkit stopgaps

Covers 9.2.14, 9.2.13 (Print) and 9.1.5 (stopgap).

**Files:**
- Create: `desktop/shell/src/wl/capture.rs` and `desktop/shell/src/services/lock.rs`.
- Modify: `dbus_shell.rs`, `pikko-shellctl.rs`, `rc.xml`, the menu bar (adds **Lock**), the command bar Commands (Lock, Sleep).
- Test: `desktop/docker/session-tests/{t_shortcuts.sh,t_print.sh}`.

**Interfaces:**
- **Produces:**
  - `Shell1` methods and `pikko-shellctl` verbs (one-to-one), with their bindings:
    - `FocusMenuBar` (Super+M);
    - `FocusDock` (Super+D: keyboard focus into the dock, per the 9.2.14 table; labwc's own show-desktop isn't bound);
    - `OpenHome` (Super+E: the default `inode/directory` handler via GIO, with the URI `file://$HOME` built by the host);
    - `OpenTerminal` (Ctrl+Alt+T: the first installed of `org.gnome.Ptyxis.desktop`, `org.gnome.Terminal.desktop`, `foot.desktop`);
    - `Screenshot` (Print);
    - `Lock` (Super+L);
    - `CloseTopSurface` (Esc is handled inside each surface; no global bind).
  - `wl::capture::screenshot(output: Option<&str>) -> Result<Vec<u8> /*PNG*/, CaptureError>` uses `zwlr_screencopy_manager_v1`. It saves to `~/Pictures/Screenshots/Screenshot from %Y-%m-%d %H-%M-%S.png` (creating the folder) and posts a notification "Screenshot saved" with action **Open**.
  - `services::lock::lock_now()` runs fixed argv `swaylock -f -c 0B1520 --inside-color 0B1520CC --ring-color 9FD3FF --key-hl-color FF8A66 --text-color EAF0F5 --font Inter`. It also runs on logind's `Lock` signal for the session. While locked, `HoldReason::Locked` is on.
  - **Ruling:** idle auto-lock and lock-before-sleep wait for sub-project 3's `pikko-lock`.
  - `pikko-polkit-stopgap.service` (Task 6) is started by `pikko-session.target`.
- [ ] **Step 1: Failing rig tests:**
  - `t_shortcuts.sh`:
    - each keybind produces its effect (Super+M focuses the menu bar per the AT-SPI focused node; Super+E launches the mocked handler, a test `.desktop` for `inode/directory` that writes a marker; Ctrl+Alt+T launches the test terminal `.desktop`);
    - Super+L runs swaylock (`pgrep -x swaylock`), and the banner hold is on;
    - `pikko-shellctl` rejects unknown verbs with exit 2.
  - `t_print.sh`: Print creates exactly one PNG under the test home's `Pictures/Screenshots` at 1440×900, and one notification.
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_shortcuts t_print`. Expected: FAIL.
- [ ] **Step 3:** Implement. Add `swaylock` to `rig.Dockerfile`.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: remaining shortcuts, Print screenshots, and swaylock/lxpolkit stopgaps`.

### Task 24: M2 founder VM run (controller only, founder present)

- [ ] CI is green. Install the new debs (show the commands; the founder types sudo).
- [ ] Control centre:
  - Wi-Fi: join a secured network. The founder types the password into the native prompt.
  - Bluetooth toggle; brightness and sound sliders with the OSD; output choice.
  - Night light visibly warms.
  - Where-the-AI-runs switch flips the indicator between "AI on device" and "AI: device + cloud" (only when a key is set).
- [ ] Notifications from Firefox or `notify-send`: banners, actions, Focus holds them, history and Clear all.
- [ ] Command bar:
  - apps, recent file, calculator;
  - clipboard: copying a password from a password manager that sets the hint doesn't appear;
  - snippets, windows, AI chat.
- [ ] Shortcuts from the 9.2.14 table on real hardware keys. Print saves a screenshot. Super+L locks (swaylock), and the founder unlocks. A polkit prompt (for example `pkexec true`) shows lxpolkit.
- [ ] `pikko-mem` reading recorded in the tracking issue. Goldens approved.

---

## Milestone M3 · Screens, Bin, power

### Task 25: Output profiles and per-screen surfaces

Covers 9.2.12, part 1.

**Files:**
- Create: `desktop/shell-core/src/outputs.rs`, `desktop/shell/src/wl/outputs.rs`, `desktop/ui/src/surfaces/dialog/firstplug.tsx`.
- Modify: the shell's surface manager (a menu bar and wallpaper per output; the dock and desktop icons on the main output), `bridge` (`DisplaysChoose { head: String, choice: PlugChoice }`, `DisplaysMakeMain { head: String }`, `DisplaysSide { head: String, side: Side }`, with `pub enum PlugChoice { Extend, Mirror, OnlyMonitor }` and `pub enum Side { Left, Right }`).
- Test: `desktop/shell-core/tests/outputs.rs`, `desktop/docker/session-tests/t_screens.sh`.

**Interfaces:**
- **Produces:**
  - `pub struct Head { pub name: String, pub make: String, pub model: String, pub serial: String, pub phys_mm: (u32, u32), pub modes: Vec<Mode>, pub internal: bool }`; the key is `"make|model|serial"`.
  - `pub struct Profiles` is saved to `~/.config/pikko/displays.json`. It's keyed by the sorted, `;`-joined head keys of a set. Per head: `enabled`, `x`, `y`, `scale`, `mode`, `main`, `mirror_of`.
  - `fn plan(&self, heads: &[Head]) -> Plan`, where `pub enum Plan { Apply(Layout), AskFirstPlug { head: String, default: Layout } }`. An unseen head means extend to the right of main and ask.
  - `fn suggest_scale(px_w: u32, mm_w: u32) -> f64` = `clamp(round_to_quarter(dpi / 110.0), 1.0, 3.0)`.
  - `wl::outputs` applies a `Layout` through `zwlr_output_manager_v1` (test + apply) and reports `WlEvent::Heads(Vec<Head>)`.
  - First-plug card on the new screen: "Extend, mirror or use only the monitor?" with three buttons. The choice is remembered for that monitor.
  - "Make monitor the main display" moves the dock and icons. "Monitor is on the left/right" swaps positions.
- [ ] **Step 1: Failing tests:**
  - `suggest_scale(1920, 344) == 1.25`;
  - `suggest_scale(2560, 597) == 1.0`;
  - `suggest_scale(3840, 597) == 1.5`;
  - `unseen_head_asks_and_defaults_extend_right`;
  - `remembered_set_applies_without_asking`;
  - `make_main_moves_flag`;
  - `left_right_swap_positions`;
  - `profiles_file_corrupt_is_ignored_not_fatal`.
  - Rig `t_screens.sh`:
    - `rig_output_add` shows the first-plug card on `HEADLESS-2` (AT-SPI);
    - choosing Extend gives two menu bars, one dock;
    - `DisplaysMakeMain HEADLESS-2` moves the dock surface's output to `HEADLESS-2`;
    - re-plugging after remove doesn't ask again.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core` and `rig-run.sh … run.sh t_screens`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: remembered display layouts with a menu bar on every screen`.

### Task 26: Mirror, present, lid, and the unplug toast

Covers 9.2.12, part 2.

**Files:**
- Modify: `outputs.rs` (logic), the shell surface manager, `services/upower.rs`.
- Create: `desktop/ui/src/surfaces/dialog/toast.tsx`.
- Test: `desktop/shell-core/tests/outputs.rs`, `desktop/docker/session-tests/t_screens2.sh`.

**Interfaces:**
- **Produces:**
  - Mirror runs fixed argv `wl-mirror --fullscreen-output <target> <source>`, where both names must be current heads. It runs only while mirroring.
  - Present = extend + `HoldReason::Presenting`. It's a command-bar command "Present on {monitor}", plus a menu bar item while two screens are extended; the same item turns it off. It isn't on the first-plug card.
  - Lid: UPower `LidIsClosed` with an external head enabled → disable the internal head. Opening the lid re-enables it.
  - `fn moved_windows(toplevels: &[Toplevel], removed: &str) -> usize` counts windows whose only output was the removed one. Toast: "{n} window(s) moved to the {laptop screen | <model>}". It has **Dismiss** only. Undo and window return wait for `pikko-labwc` (sub-project 2).
  - Main-output loss: the dock, icons and any open panel or command bar move to the new main. A panel that was open re-opens there with focus.
- [ ] **Step 1: Failing tests:**
  - `moved_windows_counts_only_sole_output`;
  - `toast_copy_singular_and_plural` ("1 window moved to the laptop screen", "3 windows moved to the laptop screen");
  - `lid_closed_with_external_disables_internal`;
  - `mirror_args_reject_unknown_output`.
  - Rig `t_screens2.sh`:
    - `unplug_main_moves_dock_and_open_panel`: make `HEADLESS-2` main, open the control centre there, `rig_output_remove`; the dock and panel are on `HEADLESS-1`, the panel is visible and focused, and the shell PID is unchanged;
    - the toast shows the count for two `testapp.py` windows;
    - Present on → `held` increases on `notify-send`.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core` and `rig-run.sh … run.sh t_screens2`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: mirroring, presenting, lid handling and the unplug toast`.

### Task 27: Desktop icons and the wallpaper picker

Covers 9.2.1.

**Files:**
- Create: `desktop/shell/src/native/icons.rs`, `desktop/ui/src/surfaces/wallpaper/*`.
- Modify: `bridge` (`WallpaperSet { name: String, output: Option<String> }`), the gschema (`pinned-files` as, default `[]`).
- Test: `desktop/docker/session-tests/t_icons.sh`, `desktop/ui/tests/wallpaper.spec.ts`.

**Interfaces:**
- **Produces:**
  - Native GTK icons on the main output's background surface, in this order: Home, Downloads, quick items (`pinned-files`; **ruling:** "made things" wait for agentd phase 2), Wallpaper, Bin ("Bin" or "Bin (n)"), then up to 24 entries from `~/Desktop` (name order; the rest aren't shown).
  - Double-click or Enter opens through GIO's default handler.
  - A drag source gives real file URIs. Dropping on Bin trashes with `gio::File::trash`.
  - Labels are plain text with ellipsis.
  - Keyboard: arrow keys move, Enter opens, Delete bins after "Move {name} to the Bin?". This is the one native confirm; nothing is undoable here beyond Restore in Bin.
  - The Wallpaper icon opens the picker (a panel listing the four bundled wallpapers per screen). Choosing one sets `wallpaper` or `wallpaper-per-output`.
- [ ] **Step 1: Failing tests:**
  - Rig `t_icons.sh`:
    - with 30 files in the test `~/Desktop`, the AT-SPI dump lists exactly 24 of them plus the 5 fixed items;
    - a file named `"<b>x</b>‮.txt"` shows literally;
    - drag-and-drop emulation (a test hook `DropOnBin(uri)`, the same code path as the GTK drop target) moves the file into `~/.local/share/Trash/files`;
    - the Bin label becomes "Bin (1)".
  - Playwright: `picker sets wallpaper for one screen`; golden `wallpaper-picker`; axe clean.
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_icons` and `ui-run.sh … wallpaper`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: desktop icons with drag to Bin, and the wallpaper picker`.

### Task 28: Bin window, the 30-day rule and "Moved by Pikko"

Covers 9.2.2.

**Files:**
- Create: `desktop/shell-core/src/bin.rs`, `desktop/shell/src/surfaces/binwin.rs`, `desktop/ui/src/surfaces/bin/*`.
- Modify: `bridge` (`BinList`, `BinRestore { token: String }`, `BinEmptyRequest`, `BinEmptyConfirm`; event `Bin { items: Vec<BinItem>, moved: Vec<MovedItem> }`), the command bar Commands (Empty Bin, asks first).
- Test: `desktop/shell-core/tests/bin.rs`, `desktop/ui/tests/bin.spec.ts`, `desktop/docker/session-tests/t_bin.sh`.

**Interfaces:**
- **Consumes:** `pikko_ipc::HistoryItem { change_id, kind: Some(ChangeKind::Files), undoable, at_unix, summary }` through `AgentHistory`; `AgentUndo { change_id }`.
- **Produces:**
  - `bin::first_start(state_dir: &Path, now: SystemTime) -> SystemTime`: written once to `~/.local/state/pikko/first-start`, then read.
  - `bin::expired(info: &TrashInfo, first_start: SystemTime, now: SystemTime) -> bool` is `deleted_at >= first_start && now - deleted_at > 30 days`. Items binned before Pikko started are never purged.
  - `bin::moved_by_pikko(history: &[HistoryItem], now_unix: u64) -> Vec<MovedItem>`: Files kind, undoable, and younger than 7 days.
  - Trash covers the home trash and mounted drives' `.Trash-$UID` (through `gio` `trash:///`). Restore uses the `.trashinfo` original path and refuses to overwrite ("Something with that name is already there.").
  - Empty copy: "Delete {n} items forever? Snapshots don't cover the bin, so this can't be undone." with **Delete forever** / **Keep them**.
  - The window is a normal toplevel ("Bin") holding a web view with `Surface::BinWindow`. The section "Moved by Pikko: undo works for 7 days" has **Put back** buttons (`AgentUndo { change_id }`).
  - The purge pass runs at shell start and daily.
- [ ] **Step 1: Failing tests:**
  - `items_before_first_start_never_expire`;
  - `item_31_days_after_first_start_expires`;
  - `moved_by_pikko_only_files_kind_within_7_days`;
  - `restore_refuses_overwrite`.
  - Playwright: `empty asks with exact copy`; `put back sends its change_id`; golden `bin`; axe clean.
  - Rig `t_bin.sh` (agentd `--fake-system`): ask "free up space" + approve → the Bin window shows a "Moved by Pikko" row → Put back → agentd's fake home has `Downloads/setup.deb` again.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, `ui-run.sh … bin` and `rig-run.sh … run.sh t_bin`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: Bin window with 30-day rule for Pikko-era items and Moved by Pikko`.

### Task 29: Shut down, restart, log out; the restart toast; "Pikko was updated"

Covers 9.5.3 and 9.5.2.

**Files:**
- Create: `desktop/shell-core/src/power.rs`, `desktop/shell/src/services/{logind.rs,packagekit.rs}`, `desktop/ui/src/surfaces/dialog/{power.tsx,restart.tsx}`.
- Modify: the menu bar (Restart, Shut down), command bar Commands, `bridge` (`PowerConfirm`, `PowerCancel`, `PowerUpdateAnd { action: PowerAction }`, `PowerRestartToast { choice: ToastChoice }` with `pub enum ToastChoice { Now, RemindMe }`).
- Test: `desktop/shell-core/tests/power.rs`, `desktop/ui/tests/power.spec.ts`, `desktop/docker/session-tests/t_power.sh`.

**Interfaces:**
- **Produces:**
  - `pub struct PowerFlow`:
    - `fn start(action: PowerAction, windows: &[Toplevel], now: Instant) -> (PowerFlow, Vec<u64> /*ask to close*/)`;
    - `fn on_closed(&mut self, id: u64)`;
    - `fn tick(&mut self, now: Instant) -> PowerStep`, where `pub enum PowerStep { Waiting, Proceed, ShowStillOpen(Vec<String> /*app names*/) }`. After 10 s it gives `ShowStillOpen`.
    - `fn force(&mut self) -> PowerStep::Proceed`, and `fn cancel(&mut self)`.
  - Dialog: the apps still open with **Shut down anyway** / **Cancel**. Inhibitors come from logind `ListInhibitors()` (what includes `shutdown`, mode `block`) and are shown as plain "{who} is {why}". When PackageKit `org.freedesktop.PackageKit.Offline.UpdatePrepared` is true, the dialog offers **Update and shut down** / **Update and restart** (`Offline.Trigger("power-off" | "reboot")`).
  - Proceeding calls logind `PowerOff(true)`/`Reboot(true)` (interactive, so polkit asks when inhibitors need it), or `TerminateSession` for Log out. This replaces Task 12's direct log out.
  - Restart toast: shown when `/run/reboot-required` appears (GIO file monitor). Copy: "Restart to finish updating", with **Now** (→ the Restart flow) and **Remind me** (snooze 4 h, in memory). It never forces anything. **Ruling:** "Tonight at 1 AM" is hidden until sub-project 6 provides scheduling.
  - Updated notice: when `/proc/self/exe` reads `(deleted)` (the package was upgraded), a banner shows once: "Pikko was updated. Log out and in to finish." The shell never restarts itself for this.
- [ ] **Step 1: Failing tests:**
  - `windows_closing_in_time_proceeds`;
  - `still_open_after_10s_lists_app_names`;
  - `cancel_stops_flow`;
  - `inhibitor_words` (`("Firefox", "downloading")` → "Firefox is downloading").
  - Playwright: `still-open dialog keyboard flow`; `restart toast has no Tonight button`; goldens `power-still-open`, `restart-toast`; axe clean.
  - Rig `t_power.sh` (dbusmock `logind` with an inhibitor):
    - Shut down with `testapp.py --refuse-close` open → after 10 s the dialog lists "TestApp" and "Firefox is downloading";
    - **Shut down anyway** → the mock recorded `PowerOff(true)`;
    - `touch /run/reboot-required` → the toast appears;
    - replacing the shell binary on disk → the updated banner appears once, with the shell PID unchanged.
- [ ] **Step 2:** Run `cargo test … -p pikko-shell-core`, `ui-run.sh … power` and `rig-run.sh … run.sh t_power`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: shut-down dialog, restart toast and the updated-notice`.

### Task 30: Safe desktop

Covers 9.5.6.

**Files:**
- Create: `desktop/shell/src/bin/pikko-safe.rs` (native GTK4 + gtk4-layer-shell, **no WebKit**) and `desktop/session/data/units/pikko-safe.service`.
- Modify: `pikko-shell.service` (`OnFailure=pikko-safe.service`), the package assets.
- Test: `desktop/docker/session-tests/t_safe.sh`, `desktop/docker/package-test.sh` (unit keys).

**Interfaces:**
- **Produces:**
  - Card copy: "Pikko's desktop keeps stopping. Your apps and files are safe."
  - Buttons:
    - **Try again**: systemd `ResetFailedUnit("pikko-shell.service")` + `StartUnit("pikko-shell.service", "replace")`, then exit.
    - **Open Terminal**: the same fixed preference list as `OpenTerminal`.
    - **Log out**: logind `TerminateSession($XDG_SESSION_ID)`.
  - "Go back to the Ubuntu desktop" is hidden in SP1 (no conversion).
  - labwc's root menu (Task 14) still offers Terminal and Log out.
- [ ] **Step 1: Failing tests:**
  - Rig `t_safe.sh` (`rig_mock_systemd`, logind mock): `pikko-safe` shows the exact copy (AT-SPI); its accessible names are the three buttons; activating Try again records `ResetFailedUnit` then `StartUnit` with exactly those arguments; Log out records `TerminateSession`.
  - `package-test.sh`: `pikko-shell.service` has `StartLimitBurst=3`, `StartLimitIntervalSec=60`, `OnFailure=pikko-safe.service`, and `pikko-safe` doesn't link `libwebkitgtk-6.0` (`ldd`).
- [ ] **Step 2:** Run `rig-run.sh … run.sh t_safe` and the package test. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS and `DESKTOP PACKAGE TEST OK`.
- [ ] **Step 5: Commit** `desktop: safe desktop after three shell crashes in a minute`.

### Task 31: Accessibility pass

Covers 9.2.16.

**Files:**
- Create: `desktop/shell/src/services/a11y.rs`, `desktop/ui/src/lib/hc.css`, `desktop/ui/tests/a11y.spec.ts`, `desktop/docker/rig/atspi_check.py`, `desktop/docker/session-tests/t_a11y.sh`.
- Modify: the surfaces as findings require.

**Interfaces:**
- **Produces:**
  - The host reads `org.gnome.desktop.a11y.interface high-contrast`, `org.gnome.desktop.interface enable-animations` and `text-scaling-factor`, and emits `Event::A11y` to every view on change. The UI sets `data-hc`, `data-reduce-motion` and the root font scale.
  - `atspi_check.py` walks the AT-SPI tree of `pikko-shell`. It fails on any focusable node with an empty name, or with a role outside `{push button, toggle button, menu item, menu, entry, password text, slider, list item, list, label, panel, frame, status bar, alert, check box, radio button, filler, section, landmark, document web, heading, image}`.
- [ ] **Step 1: Failing tests:**
  - Playwright `a11y.spec.ts` over every surface fixture:
    - axe zero serious/critical;
    - keyboard-only: each surface's primary flow is done with keys only (menu bar menu, dock ask and approve, control slider, banners action, command bar open, Bin restore, power dialog);
    - focus returns after Esc;
    - `data-hc` changes the computed contrast to ≥ 7:1 on body text;
    - `data-reduce-motion` sets every computed `transition-duration` to 0s.
  - Rig `t_a11y.sh`: open every surface in turn; `atspi_check.py` passes; the control-centre slider exposes value changes through AT-SPI.
- [ ] **Step 2:** Run `ui-run.sh npx playwright test a11y` and `rig-run.sh … run.sh t_a11y`. Expected: FAIL.
- [ ] **Step 3:** Fix what fails, and implement the setting listeners.
- [ ] **Step 4:** Rerun, plus the full `run.sh` and full Playwright suite. Expected: all PASS, and `ALL SESSION TESTS PASSED`.
- [ ] **Step 5: Commit** `desktop: accessibility pass with high contrast, reduced motion and AT-SPI checks`.

### Task 32: M3 founder VM run and the memory report (controller only, founder present)

- [ ] CI is green on everything, including the 300 MB gate with every surface built. Install the debs (show the commands; the founder types sudo).
- [ ] Screens per the Screens board with a second monitor (UTM display or a real one):
  - the first-plug card; make main; left/right;
  - mirror; present (banners held);
  - unplug toast;
  - lid closed with monitor and power, where hardware allows.
- [ ] Desktop icons, drag a file to the Bin, the Bin window, Restore, Empty with the exact warning, and a "Moved by Pikko" Put back after "free up space".
- [ ] Shut down with an unsaved editor open: the app's own save dialog, then the 10 s list. Restart toast: `sudo touch /run/reboot-required` (shown first; the founder runs it).
- [ ] Safe desktop: `systemctl --user kill pikko-shell` three times within a minute → the card; Try again recovers.
- [ ] Orca basic: turn it on and confirm it reads the focused names in the menu bar, dock and control centre.
- [ ] `pikko-mem` readings: fresh sign-in at rest, and again after opening and closing every surface plus 6 min.
  - Record both in the tracking issue.
  - Replace the estimates in spec section 8's table with measured numbers. This is a docs commit `docs: measured memory for sub-project 1`.
  - Final approval of every golden screenshot.

---

## Self-review notes

- **Spec coverage:**
  - 10.1 scope maps to tasks 6 (session), 14 (theme), 8 (bridge host), 7 (bridge), 2–5 (7.5), 10, 27 and 28 (wallpaper, icons, Bin), 12 (menu bar), 13 (dock, cards, 9.5.9), 18 (control centre), 19–20 (notifications), 21–22 (command bar), 25–26 (screens), 23 (shortcuts, Print, swaylock, lxpolkit), 14 (title bars), 29 (shut down, restart toast), 30 (safe desktop), 17 (Wi-Fi prompt), 15 (packaging and CI).
  - 7.6 services used in SP1: NM, BlueZ (power only), UPower, logind, GIO + scopes, Notifications, PipeWire, `org.pikkoos.Shell1`, GSettings, PackageKit offline flag.
  - 7.7 is covered by Task 6, with the SP1 limit stated.
  - Section 11's rig is Task 1, plus test hooks in Task 8 and the network watch in Tasks 8 and 20.
  - Section 8's gate is Task 15, with the report in Task 32.
  - Deliberately out of scope: idle lock and before-sleep lock (SP3), polkit/keyring native prompts (SP3), Overview (SP4), window actions and window return (SP2), Settings (SP4), crash notices (SP4), conversion (SP6).
- **Type names used across tasks:**
  - `Surface`, `Call`, `Namespace`, `Event`, `AgentCard` (Task 7);
  - `IndicatorModel`, `AgentClient`, `AgentSignal` (Task 9);
  - `Toplevel`, `WlEvent`, `WlCommand` (Task 11), extended in 18, 22, 23 and 25;
  - `PanelHost` (Task 18), reused in Tasks 20 and 27;
  - `PowerAction` (Task 12), consumed in Tasks 21, 23 and 29;
  - `HoldReason` (Task 19), used in Tasks 23 and 26;
  - `ShellTestState` (Task 8).
