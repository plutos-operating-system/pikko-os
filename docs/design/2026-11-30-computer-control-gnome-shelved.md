# Computer control on Ubuntu: design addendum

> **Shelved (29 November 2026), never built.** The founder decided Linux computer control is built for the Pikko desktop instead (see 2026-11-30-pikko-desktop-core.md, sub-project 2). Kept as design data only.

Status: approved direction; open questions decided by the founder on 29 November 2026 · 30 November 2026
Extends: `docs/design/2026-11-27-pikko-os-design.md` section 7.10, build-order step 2 ("Ubuntu through the portals").
Builds on: the Mac prototype (`docs/plans/2026-11-29-computer-control-mac.md`, rulings R1–R14) as merged. In particular:
- `computer/remote.rs` (R13): the helper is agentd's own child and talks to it over a socket pair passed as fd 3, with no socket on disk;
- `pikko-input-helper/src/walk.rs`: the fail-closed reading and window-matching rules.

## 1. Intent

On Ubuntu 26.04, `pikko look` and `pikko do "<goal>"` should behave exactly as they do on the Mac. Every rule in 7.10 still applies: typed actions only, ask-first risky clicks, hand-over at passwords, redaction, limits and instant takeover.

All decisions stay in agentd's shared code, which is already built and tested. The Ubuntu work is a second backend of the same `pikko-input-helper` binary behind the same request protocol, over the same fd-3 socket pair from agentd. Wherever Ubuntu can't give what the shared code assumes, the helper fails closed, as the Mac helper does.

## 2. What Ubuntu 26.04 gives us (checked, not assumed)

| Fact | Consequence |
|---|---|
| Ubuntu 26.04 ships GNOME 50 with **no X11 session**. Xorg was dropped in 25.10 and GNOME 50 removed the X11 session code. X11 apps run under Xwayland. | Only GNOME on Wayland needs support. X11 is refused (decision D6). |
| Apps can't capture the screen or inject input on their own. The portals (`ScreenCast`, `RemoteDesktop` with `ConnectToEIS`) ask the user in a GNOME dialog. Restore tokens let a later session skip the dialog. | Capture goes through PipeWire and input through libei, as the spec says. |
| **AT-SPI on Wayland gives window-relative positions only.** Apps don't know where their windows are. GTK4 reports every element at (0,0) in SCREEN coordinates, and other projects report the same; WINDOW coordinates are correct. | Without each window's position on screen, nothing can be clicked by element, hit-tested, or **redacted** (password boxes can't be found in the image). This is the central problem (section 3). |
| `org.gnome.Shell.Introspect.GetWindows` (the window list) is refused to ordinary callers ("GetWindows is not allowed"). | No supported global window list without code running inside GNOME Shell. |
| Mutter 50.6's keyboard monitor (`org.freedesktop.a11y.KeyboardMonitor`) only lets the sender `org.gnome.Orca.KeyboardMonitor` in. | Pikko can't hear a global Esc-Esc the way the Mac helper does. |
| `org.gnome.Mutter.IdleMonitor` `GetIdletime` on `/org/gnome/Mutter/IdleMonitor/Core` is open to session clients. It counts input from every device. | This is the main user-takeover signal. Pikko's own input may or may not reset it; the manual run measures which (section 6). |
| GNOME shows its own top-bar indicator, with a Stop, while a screen-sharing or remote-control portal session is open. | This gives a compositor-drawn "the screen is being looked at" light and Stop button for free (to be confirmed in the manual run). |

## 3. Approaches considered for "where is each window"

| | Approach | For | Against |
|---|---|---|---|
| A | **Portals only, whole-monitor capture** | Matches the approved direction word for word | Element positions are unknown, so there is no element clicking, no hit-test and no password redaction. Every click would be a raw point, which R6 turns into a question. Unusable and unsafe. |
| B | **Portals only, single-window capture** (the user picks one window in the portal dialog; stream and AT-SPI WINDOW coordinates line up) | No extra component | Pikko is blind to every other window: new dialogs ("Delete 5 files?"), apps it opens, and system prompts. R7's default-button check can't see a dialog that opens in its own window. Fails the safety rules. |
| C | **Portals plus a small Pikko GNOME Shell extension** that reports window rectangles, process ids and app ids, shell state (locked, system prompt open, other screen sharing, notification banners), and draws the session bar on every monitor | Element positions become exact (window origin plus WINDOW coordinates), so R12 works as it does on the Mac with no degradation. The bar is truly on top on every screen, notification banners can be hidden, and apps open the way the dock opens them. Capture and input still go through the portals, so GNOME still asks. | One more component (about 250 lines of GNOME Shell JavaScript) tied to GNOME 50, which is fixed for the life of 26.04. The user turns it on once and logs out and back in once after install. |
| D | Capture and inject from inside the extension | Simplest code | Skips GNOME's consent dialog and indicator, against the spec ("GNOME asks") and the approved direction. |
| E | Find windows in the screenshot by matching pixels | No extension | Breaks on overlapping windows and look-alike content. A wrong guess means a wrong click or a leaked password box. |

**Pick: C.** It is the only option that keeps every 7.10 rule on GNOME Wayland. The extension only reports and draws: it never captures, never injects, and answers only a `pikko-input-helper` whose parent is agentd. **Decided by the founder, 29 November 2026.**

## 4. Decisions

- **D1 · Shell extension (pick C).**
  - UUID `pikko@pikkoos.github.io`. It ships in the .deb under `/usr/share/gnome-shell/extensions/`.
  - D-Bus object `/io/github/pikkoos/Pikko/Shell`, interface `io.github.pikkoos.Pikko.Shell1`, served on GNOME Shell's own connection.
  - The helper reaches the extension over the session D-Bus. That is the only path between them: there is no Pikko socket or file.
  - Every method checks the caller and refuses anyone else. The caller's `/proc/<pid>/exe` file name must be `pikko-input-helper`, and its parent's (`PPid` in `/proc/<pid>/status`) must be `agentd`. This mirrors R13: a helper someone else started gets no answers.
  - Signals are trusted only when they come from the current owner of `org.gnome.Shell`.
  - Without the extension the helper refuses to run a session, with plain steps to turn it on. A session never runs on guesses.
- **D2 · Capture.**
  - One combined portal session (RemoteDesktop with ScreenCast sources: monitors, `multiple`, cursor mode *metadata*), opened when a Pikko session or `pikko look` starts and closed when the bar is hidden or after 60 s unused.
  - The PipeWire stream negotiates shared-memory frames only (no DMA-BUF) at 5 fps or less. The helper keeps just the latest frame in memory, overwriting it, and converts it to PNG on `capture`. Nothing is written to disk.
  - The Screenshot portal was rejected because it saves a file.
  - GNOME's sharing indicator is lit exactly while Pikko can see the screen, which is the "screen is being looked at" indicator 7.10.5 asks for.
- **D3 · Consent memory.**
  - The portal restore token is stored in `~/.local/share/pikko/portal-restore-token`: file 0600, folder 0700, never printed, never logged. The approved direction says so.
  - **Spec change, decided by the founder on 29 November 2026:** the spec's 7.10.7 table says "GNOME asks each session, which is good". Pikko now remembers GNOME's OK between sessions, so GNOME asks only the first time. Pikko's own start question (`AsksFirst`) still asks every session.
  - `pikko screen-access off` forgets the OK: agentd deletes the token file, and GNOME asks again next time. `pikko screen-access` (on) is the only Pikko path that opens GNOME's dialog (through `open_settings(ScreenShare)`). GNOME may also ask by itself when it no longer accepts the token.
- **D4 · Input.**
  - `ConnectToEIS` with libei (pure Rust `reis`). The pointer is absolute, in GNOME's logical layout coordinates. A point outside every EIS region is refused, never moved into one.
  - Keys are evdev codes. Letters in shortcuts and typed characters are looked up in the keymap the EIS keyboard sends (xkbcommon), so AZERTY and other layouts are right.
  - `cmd+…` in the allow-list means Ctrl on Ubuntu.
  - Characters the keymap can't produce (Tamil, emoji on a US layout) go in through AT-SPI `EditableText.InsertText` into the focused field. If that isn't possible, Pikko says so plainly and types nothing.
  - On Stop or any error, every key and button still held is released.
- **D5 · Elements.**
  - AT-SPI2 over D-Bus is read with `zbus` 6 and a handful of hand-written proxies. The `atspi` crates pin zbus 5, a second D-Bus stack.
  - AT-SPI roles are translated to the shared AX role words (`password text` becomes `AXSecureTextField`, `push button` becomes `AXButton`, …), so the shared rules, outline and hit-test logic work unchanged.
  - An element's screen frame is its window's origin plus its WINDOW extents. The origin is accepted only when the AT-SPI window size matches GNOME's frame or buffer rectangle within 2 px. Otherwise the whole window is blacked out and none of its elements can be targeted.
  - AT-SPI apps are matched to GNOME windows by process id, else by the app id read from the process's systemd scope (this covers Flatpak apps, whose AT-SPI traffic comes through a proxy process).
  - The reading itself reuses the Mac's `walk.rs`: an AT-SPI adapter implements its `Tree` trait, `read_app` reads each top-level window under the shared `Budget`, and `hide_unread_windows` hides every GNOME window not matched within `FRAME_SLACK` by a completely read surface. Only the origin choice and the role words are new.
- **D6 · R12 on Ubuntu.**
  - The extension supplies the global window list, so R12 does not degrade. Any window whose app doesn't answer AT-SPI in time (300 ms per call; an app that misses once is not asked again in that read; 3 s in all) is blacked out whole and can't be targeted. The same goes for a window that can't be placed, or one whose read was cut short by `walk.rs`'s budget; that is the same rule as on the Mac.
  - With no extension there is no session (D1). If the AT-SPI bus itself doesn't answer, the result is `PermissionMissing { Accessibility }`.
- **D7 · User takeover.**
  - The rule: the user is active if Mutter's idle time says the last input came after the step began and more than 50 ms after Pikko's own last event.
  - A second check: the cursor position in the stream metadata differs from where Pikko last put it.
  - Pikko types in bursts with gaps, so the user's keys between bursts are seen.
  - An unreadable idle time counts as active (pause), as on the Mac.
- **D8 · Bar and stop.**
  - The extension draws "Pikko is using your computer" with the step, Pause/Resume and Stop at the top of **every** monitor, always on top. Presses come back as `HelperEvent`s.
  - GNOME's own sharing-indicator Stop closes the portal session, which the helper turns into one `Stop`.
  - The bar area is reported as a never-show element, so it is blacked out and never clicked.
  - **Decided by the founder, 29 November 2026:** stopping on Ubuntu works like this:
    - any key or mouse use by the person pauses within 100 ms (D7);
    - Stop on Pikko's bar, or in GNOME's sharing indicator, ends the session;
    - Pikko does not grab Esc. Esc-Esc can't be heard on GNOME Wayland anyway (the keyboard monitor is Orca-only), and the first Esc already pauses.
- **D9 · System screens.**
  - The extension reports when the screen is locked, when a GNOME system prompt is open (polkit, keyring, mount) and when another screen-sharing session is running.
  - Locked or shared screen: capture and input are refused ("Your screen is locked, so I stopped." / "Your screen is being shared with someone else, so I stopped.").
  - A system prompt becomes a full-screen element owned by `org.gnome.Shell.Prompt`, which is blacked out and hands over ("This needs you: your computer is asking you to prove it's you.").
  - The portal's own consent window (`xdg-desktop-portal-gnome`) is handled the same way, because it is a permission dialog.
- **D10 · X11 refused.**
  - Ubuntu 26.04 has no GNOME on Xorg session, so XTest/XGetImage would be code for a desktop nobody can log into. It would also bypass consent, since X11 has no permission prompts.
  - `XDG_SESSION_TYPE` other than `wayland`, or a desktop other than GNOME, gets: "Computer control on Ubuntu needs the standard Ubuntu desktop (GNOME on Wayland). Choose Ubuntu at the login screen."
- **D11 · Never-show on Ubuntu.**
  - Bundle ids added: `1password`, `bitwarden`, `org.gnome.seahorse.Application`, `org.gnome.World.Secrets`, `io.github.pikkoos.Bar`.
  - App names added: "Passwords and Keys", "Secrets".
  - KeePassXC and Bitwarden's Flatpak id are already on the list; matching ignores capitals.
  - GNOME notification banners are blacked out using the rectangles the extension reports (owner `org.gnome.Shell.Notifications`).
- **D12 · Packaging and process model.**
  - The .deb gains `/usr/bin/pikko-input-helper`, beside agentd, where `ChildLauncher::beside_this_program` finds it.
  - It gains no service and no socket: as on the Mac (R13), agentd starts the helper as its child with `--fd 3` when computer control is first used, and the helper exits when agentd closes the pair.
  - agentd's user service can start before the desktop does, so on Linux the launcher gives the child the desktop's variables, read from `systemctl --user show-environment` at each start: `WAYLAND_DISPLAY`, `XDG_SESSION_TYPE`, `XDG_CURRENT_DESKTOP`, `DBUS_SESSION_BUS_ADDRESS` and `XDG_RUNTIME_DIR`. Nothing else is taken.
  - The .deb also gains the extension and a hidden `io.github.pikkoos.Pikko.desktop`, so GNOME's dialogs say "Pikko". The helper registers that id with `org.freedesktop.host.portal.Registry` before any portal call.
  - Linux has no per-app privacy grants like macOS TCC. Another program running as the same user could start its own copy of the helper and present the token. The extension's parent check and the 0600 token narrow this; they don't close it. That is the usual limit of a Linux desktop.
  - Linux-only crates sit under `cfg(target_os = "linux")`. Pure logic lives in a file every platform compiles and tests.

### Crates (versions read from crates.io on 29 November 2026)

| Crate | Version | Pin | Why |
|---|---|---|---|
| `ashpd` | 0.14.3 (zbus 6) | `~0.14`, default features off, `tokio`, `remote_desktop`, `screencast` | Portal sessions, restore tokens, `ConnectToEIS`, `open_pipe_wire_remote`, host-app registry |
| `pipewire` | 0.10.1 | `~0.10` | Pulling frames (needs `libpipewire-0.3-dev` and `libclang-dev` at build time) |
| `reis` | 0.7.1 | `~0.7`, feature `tokio` | libei client in pure Rust (`ei::Context::new`, `handshake_tokio`). The crate calls itself incomplete; pin it and cover our use in the manual run |
| `zbus` | 6.5.0 | `~6.5` | AT-SPI, IdleMonitor, ScreenSaver and extension proxies. It is already in `Cargo.lock` through `secret-service` |
| `xkbcommon` | 0.9.0 | `~0.9` | Reading the EIS keymap (needs `libxkbcommon-dev`; tests need `xkb-data`) |

Rejected: `atspi` 0.30.0 and `atspi-proxies` 0.14.0. Both require zbus 5 and zvariant 5, so the helper would carry two D-Bus stacks for about six method calls.

## 5. Decided by the founder (29 November 2026)
1. **Ship the GNOME Shell extension:** yes (D1).
2. **Remember GNOME's screen-sharing OK between sessions:** yes. Pikko's own start question still asks every session, and `pikko screen-access off` forgets the OK (D3). This changes the spec's 7.10.7 line "GNOME asks each session".
3. **Stopping on Ubuntu:** any key or mouse use pauses instantly, and Stop is on Pikko's bar and in GNOME's sharing indicator. Pikko does not grab Esc (D8).
4. **Extension id:** `pikko@pikkoos.github.io` until a domain is chosen (section 11, item 1). Changing it later means users turn it on once more.

No open questions remain for this addendum.

## 6. Left to the builder (decided by measurement, not by the founder)
- Whether Pikko's own libei input resets Mutter's idle time. The D7 rule is correct either way; the manual run records which, and the burst gap is tuned to it.
- Which rectangle (frame or buffer) each toolkit's WINDOW coordinates use (GTK4, GTK3, Firefox, Chromium, Qt, Xwayland). D5's size check picks per window, and the manual run lists the results.
- Whether `walk.rs`'s node budget is enough for large web pages in Firefox and Chromium on Ubuntu. Windows it can't finish are hidden whole (D6); the manual run notes how often.
- The exact layout of the bar and its wording beyond the fixed sentence.
- Main-monitor-only capture (the Mac helper's deferred minor). On Ubuntu the monitor holding the focused window is captured.
