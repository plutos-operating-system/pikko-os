# Pikko OS image, conversion, installer, migration, updates and recovery (sub-project 6) Implementation Plan

**Goal:** Everyone can get Pikko OS: convert an Ubuntu 26.04 install with a journalled, reversible step (M1, the first public path), or boot a Pikko install image (x86_64) to try it, check hardware, install beside or over Windows or another Linux with resume, migrate from Windows, get snapshot updates with automatic fallback, and recover from the boot menu.

**Architecture:** Pure logic (journals, planners, checks, state machines, bundle formats) lives in Rust crates under `os/` and `windows/` that test on macOS. Everything that touches disks, dpkg, systemd, GRUB or QEMU sits behind small traits and fixed-argv tool wrappers, tested in Docker (`--privileged` loop devices where the spike allows) and in QEMU (TCG, no KVM). Conversion and the installer share one step library. The image is built by CI from a package list, signed, and attached to the GitHub release. Updates integrate with the existing release workflow, apt drop-in and `updates.rs`; nothing needs a Pikko server.

**Tech Stack:**
- **Rust:** 1.93.1, edition 2024, `serde`, `zbus` 6, `tokio` 1.54 (as in sub-project 1); new: `sha2` 0.11.2, `minisign-verify` 0.3.0, and for the Windows app only `wry` 0.58.2, `tao` 0.38.0, `windows` 0.62.2 (all checked on crates.io, 29 Nov 2026).
- **UI:** the sub-project 1 stack (`desktop/ui`: Preact, esbuild, Playwright, axe).
- **Ubuntu 26.04 ("resolute") packages** (checked on packages.ubuntu.com, 29 Nov 2026):
  - main: casper 26.04.2, ntfs-3g 1:2022.10.3-5ubuntu1.1 (`ntfsresize` and `ntfsclone` in `/usr/sbin`, `ntfsfix` and `ntfsinfo` in `/usr/bin`), btrfs-progs 6.17.1-1build1, xorriso 1:1.5.6-1.1ubuntu4, squashfs-tools 1:4.7.5-1, shim-signed 1.59+15.8-0ubuntu2, grub-efi-amd64-signed 1.215+2.14-2ubuntu1, grub-pc-bin 2.14-2ubuntu2, efibootmgr 18-4ubuntu1, mokutil 0.7.2-2, os-prober 1.84ubuntu1, smartmontools 7.5-2, fwupd 2.1.1-1ubuntu3, ubuntu-drivers-common 1:0.10.9, systemd-oomd 259.5-0ubuntu3.4, ovmf 2025.11-3ubuntu7.3, qemu-system-x86 1:10.2.1+ds-1ubuntu3, linux-generic-hwe-26.04 7.0.0-42.42, gdm3 50.0-0ubuntu1, ubuntu-session 50.0-0ubuntu3, ubuntu-desktop-minimal 1.570.
  - universe: calamares 3.3.14-0ubuntu25, mmdebstrap 1.5.7-3, snapper 0.10.6-1.3, greetd 0.10.3-5, systemd-zram-generator 1.2.1-2.
  - **Not in resolute:** `grub-btrfs` (so the GRUB snapshot entries are Pikko's own, Task 40), and Ubuntu's own desktop installer as a deb (`ubuntu-desktop-bootstrap` is a snap only; so the fallback in Task 4 is a founder decision, not a task).
  - Every name added later is checked by `packages_exist_in_resolute` (Task 17), which runs `apt-cache policy` for every name in every package list inside `ubuntu:26.04`.

**Spec:** `docs/design/2026-11-30-pikko-desktop-core.md` sections 2, 3 (conversion, journal, undo), 5, 6.5, 7, 8, 9.5.1, 9.5.4, 9.5.7, 9.6, 10.6, 11, 12, 13, 14 (risks 9-11); main design `docs/design/2026-11-27-pikko-os-design.md` section 8 (installer, migration, updates), 5.7 and 7.8. Builds on `docs/plans/2026-11-30-pikko-shell-core.md` (sub-project 1) and the existing `.github/workflows/release.yml`, `core/pikko-agent/src/updates.rs`, `core/packaging/apt/52pikko-auto-updates` and `docs/design/2026-11-29-auto-updates.md`. Boards (design data only; never load their Google Fonts link): `prototype/interface/project/{Updates,Main}.dc.html`.

**Where commands run:**
- **macOS or any host:** `cargo test --manifest-path os/Cargo.toml --workspace` and `--manifest-path windows/Cargo.toml -p pikko-win-core` (pure logic only).
- **OS rig, two roles** (Task 1, both `ubuntu:26.04`; the founder's Mac is Apple silicon, so the roles differ there and are the same image on an amd64 CI runner):
  - **build role** (`linux/amd64`, emulated or Rosetta on the Mac): everything that needs amd64 packages or an amd64 root: `shim-signed`, `grub-efi-amd64-signed`, `mmdebstrap --arch=amd64`, squashfs, `xorriso`, chroots, `mkfs`, loop devices, the Windows-like disk, the Rust binaries that run in a chroot. `os/docker/os-run.sh [--privileged] <cmd…>` (the default role).
  - **run role** (native architecture, so QEMU's own emulation is the only emulation layer): `qemu-system-x86_64` TCG, OVMF, test initramfs. `os/docker/os-run.sh --role run <cmd…>`. **No script starts QEMU in the build role** (emulation inside emulation is far too slow).
  - A test that assembles a disk or image **and** boots it is one script taking a phase argument; `os/docker/os-run.sh [--privileged] --both SCRIPT` runs `SCRIPT build` in the build role, then `SCRIPT run` in the run role, sharing `$OS_WORK` (`os/target/work`, mounted at `/work` in both). Every `--privileged` command below that boots QEMU is run this way.
  - KVM is never required; TCG always passes (CI may add `QEMU_ALLOW_KVM=1` for speed). QEMU runs are slow (minutes to tens of minutes on the Mac); each task says so, and Task 3 records the real timings.
  - CI runs every `os/` Docker job on an amd64 runner only.
- **Desktop rig and UI image:** `desktop/docker/rig-run.sh` and `ui-run.sh` from sub-project 1 (Tasks 1 and 8 there).
- **Windows CI runner:** only the Windows app's own job (Task 36).
- **Founder-present runs:** the "M# founder run" tasks only. The controller runs them with the founder present. Hardware the founder has: the Mac (UTM: native arm64 Ubuntu for conversion, x86_64 emulation as a slow first look at the image), a spare Windows PC or laptop (real Windows, for M3 and M4), an 8 GB reference laptop (M5 and the memory gate) and a PC with a webcam (M2 hardware check). The Mac is a development machine only; **Mac as a target is out of scope** (no Mac image, no Mac Make-USB). Implementers never run founder runs. The founder types every password himself.

## Decisions applied (30 Nov)

Founder answers and controller rulings, and what each changed in this plan.

- **Shared computer-control code merges into main now; SP2 M0 starts immediately.** No SP6 task consumes it. SP6 still waits for SP2 M1 (the `pikko-labwc` deb) in Tasks 15 and 16 only.
- **On-device local AI model is later.** No SP6 package and no image content carries a model (also keeps the ISO small; Global Constraints). SP3's first-run copy says the model arrives in an update (Cross-plan request 5).
- **Office-fidelity check** uses Office for the web (free Microsoft account) plus OnlyOffice: Task 33 maps Microsoft Office to OnlyOffice plus the web editor; Task 38 runs the check.
- **Founder hardware** (spare Windows PC, 8 GB reference laptop, PC with a webcam): Task 22 gets the webcam PC for the Camera row; Tasks 32 and 38 get real Windows on the spare PC; Task 47 keeps the 8 GB laptop for the gate. **Mac is out of scope** as a target (Tasks 17, 35).
- **App Store** stays in SP7 (Ubuntu archive + Snap Store + Flathub in one search, plus made and web apps; snapd installed only on the first Snap install). Effect here: the image has no snapd but **nothing blocks installing it later**. The old "snapd pin -1" is gone; only Ubuntu's snap-shim `firefox` is pinned out (Task 17), and `@snapd` and `@varsnap` subvolumes exist from the first boot so A/B rollbacks do not desync snaps (R3). The imported-programs "Install" buttons wait for SP7 (Task 37).
- **Controller rulings applied:** ISO under 2 GB on GitHub releases (Task 17 has a pre-agreed trim order, then stops); phasing 10/25/50/100 over four days plus `Phasing: immediate` (R9, Task 14); Install beside Windows is UEFI/GPT only in the first release (R2); if the Calamares spike fails the plan stops and the choice goes to the founder, and snapd on the image is **not** pre-decided (Task 4); founder chores are listed below, not tasks.
- **Windows is shrunk inside Windows, never by the installer (founder decision after Spike D, 30 Nov).** Task 2 measured that `ntfsresize` is not power-cut safe (`RESIZE_RETRY_SAFE=no`: once the NTFS mirror is relocated, an interrupted run leaves a volume that ntfsresize, ntfsfix and ntfs-3g cannot open; see `os/spikes/d-ntfs-shrink/RESULT.md`). So Pikko makes room by shrinking the Windows partition **inside Windows** with Windows' own tool: the Windows migration assistant does it (Storage Management API, the engine behind `Resize-Partition`, with Windows' own checks for the smallest possible size) before the user reboots into the installer. **The installer never resizes NTFS and never edits an existing partition entry; it only uses free (unallocated) space that is already there.** If there is not enough free space, "Install beside" shows plain steps to shrink in Windows (or to run the assistant) and offers Replace. What changed: the removed work is marked "Removed (30 Nov)" in Tasks 23-26 (`ShrinkNtfs`, `ShrinkPartition`, the `ResizeFs` and `ResizePartition` stages, grow-back on rollback, `resize.rs`, `t_resize.sh`, the `own_resize_in_progress` exception and `RESIZE_RETRY_SAFE` handling); Task 2 stays as the evidence; Tasks 29-32 lose the shrink power-cut and "no second resize" cases; Task 34 gains the shrink rules and Task 36 a "make room" step (Task 38 and the Task 47 run do it on real Windows); Global Constraints, Review Focus 1 and 4, R1, R2 and R13 are reworded. Task numbers are unchanged. The Spike D open question (can Windows' chkdsk repair an interrupted `ntfsresize`) no longer matters.
- **The 11 builder-check gaps:**
  1. Architecture: the two-role rig above; the image is always built amd64 (Tasks 1, 3, 5).
  2. Root and profile: `Target::{Host, Root}` in every argv builder and the Executor; build-time-only `pikko-image-steps` binary; `pikko-convert-helper` stays root-less and fixed-subcommand (Tasks 6, 8, 9, 11, 17).
  3. No battery means "on power", one shared function (Tasks 7, 23, 24, 29, 42).
  4. Account and secrets: Calamares `users` is a view only; `account.rs` creates the account; secrets live in memory and are asked again on Resume (R11; Tasks 4, 25, 27, 30).
  5. Legacy BIOS: the image boots and runs live there, but **installing is refused in the first release** (R2; my call, controller to confirm; Tasks 23, 28, 30, 31).
  6. `plan_hash` covers the mode and the original disk facts only; checks are not re-run on resume except power and the medium (Tasks 24-26; the "own interrupted resize" exception is gone, see the 30 Nov decision below).
  7. Release image build uses the `deb-amd64` artifact as a local file repo, not Pages; one Pages concurrency group for `release.yml` and `phase.yml` (Tasks 14, 17, 18).
  8. One boot-theme mechanism: SP3's `pikko-boot-theme`, called by the step library for conversion and for the image (Task 8).
  9. `pikko-os` is an arch-all metapackage; programs ship in arch-specific `pikko-convert`, `pikko-system`, `pikko-live` (R14; Tasks 11, 15, 17).
  10. Each "can start now" task is re-checked and has a named stub-level test (table below).
  11. ISO over 2 GB: ordered trim steps, floor build with the real archive set from day one, then stop and ask the founder (Task 17).

## Dependencies and parallel start

"SP1 Task N" refers to `2026-11-30-pikko-shell-core.md`. **Already on branch `pikko-desktop`:** SP1 Task 1 (`desktop/docker/rig-run.sh`, `desktop/docker/rig/*`), Task 2 (`core/pikko-ipc`), and most of Task 3 (agentd where-tags, streamed Working, change ids, targeted undo). Nothing else of SP1, and nothing of SP2-5, is built; nothing under `os/` exists yet.

A task is **can start now** only if everything it consumes is on the branch today or is produced by an earlier task of this plan that can also start now. Sub-projects 2-5 have no plans yet, so their needs are named by milestone. Where a task needs another sub-project's package, it builds and tests against a **stub package** (a tiny deb with the final name and file paths, `os/docker/stubs/build-stubs.sh`, Task 1) and the real package is swapped in by the milestone's founder run. The "Stub-level test" column says what is accepted until then, so a guarantee is never "proven" by a test that does not exercise it.

| Task | Start | Stub-level test accepted until the real thing exists |
|---|---|---|
| 1 OS rig (two roles), QEMU helpers, stubs | can start now | none needed |
| 2 Spike D: NTFS shrink interruption | can start now (after 1) | none |
| 3 Spike A: casper image build | can start now (after 1) | spike package set, own `PIKKO LIVE READY` unit |
| 4 Spike B: Calamares | can start now (uses the finished SP1 Task 1 rig) | throwaway `module-probe/` |
| 5 Spike C: btrfs snapshot updates | can start now (after 1, 3) | spike rootfs |
| 6 Journal and `Target` | can start now | none |
| 7 Conversion preflight and power rule | can start now (after 6) | fixture trees |
| 8 Conversion step catalog | can start now (after 6, 7) | recorder `Runner` |
| 9 Executor, undo, crash safety, `pikko-image-steps` | can start now (after 1, 6-8) | offline `Target::Root` with fake unit files and the stub `pikko-boot-theme` |
| 10 Conversion end to end (3.2 table) | can start now (after 1, 9) | stub debs and the stub `pikko-boot-theme`; file and unit state only, no live session. The real-branding rerun (`t_table_real_branding.sh`) prints a skip reason until SP3 Task 8 is on the branch |
| 11 `pikko-convert` and `pikko-os` packages, helper, CLI | can start now (after 1, 6-10) | package, polkit and state tests only; `PIKKO_CONVERT_OFFLINE` test hook |
| 12 `pikko-convert` UI bundle | needs SP1 Task 8 and Task 11 | n/a |
| 13 Wire convert into `pikko-app`; safe-desktop button | needs SP5 M1 (`pikko-app` host) and SP1 Task 30 | n/a |
| 14 Phased roll-out scripts and site builder | can start now (after 1) | throwaway GPG key, local `http.server` |
| 15 Release publishes the whole package set | needs SP1 Task 15, SP2 M1, SP3 M2 and M4, SP5 M1, and Tasks 11, 17 | n/a |
| 16 M1 founder run | needs 9-11, 13-15, SP1 M3, SP3 M2 | n/a |
| 17 Image package set, SP6 packages, ISO build | can start now (after 1, 3, 9, 11) | `--stub-pikko` ISO boots to the `PIKKO LIVE READY` unit that `pikko-os-image` ships; real size floor with the real archive set |
| 18 Image CI, signing, release attach | can start now (after 1, 17); the real-set job run waits for Task 15 | stub ISO, throwaway minisign key |
| 19 Live session, Part A (medium rules, untouched-disk guarantee) | can start now (after 17, 20) | stub ISO plus `pikko-hwcheck` run by hand over serial, with a negative control (Task 19) |
| 19 Live session, Part B (note, auto sign-in, dock item) | needs SP1 Tasks 6, 8, 13 and SP3 M2 | n/a |
| 20 Hardware check core and probes | can start now | fixture `Sys` |
| 21 Hardware check UI and app | needs SP1 Task 8; wiring needs SP5 M1 | n/a |
| 22 M2 founder run | needs 17-21 | n/a |
| 23 Install planner and refusals | can start now (after 7) | pure |
| 24 Read-only checks | can start now (after 1, 2, 7, 23) | `mkntfs` images |
| 25 Stage engine, ESP journal, resume | can start now (after 6, 23) | fake stages |
| 26 Disk stages | can start now (after 1, 5, 23, 25) | loop or guest images |
| 27 Copy and configure stages | can start now (after 17, 25, 26) | the stub ISO's `filesystem.squashfs` |
| 28 Bootloader stage and `pikko-bootctl` | can start now (after 3, 5, 23, 25) | Windows-like disk with the stub `bootmgfw.efi` |
| 29 Installer hard cases | can start now (after 3, 25-28) | stub ISO, dbusmock |
| 30 Calamares wiring, branding, screens | wiring can start now (after 4, 23-29); golden screens need SP1 Task 8 tokens | `palette.toml` copy of the prototype colours; goldens skip with a printed reason |
| 30A `pikko-install` CLI and packaging | can start now (after 23-30) | loop files and `mkntfs` images in Docker; Task 30's stub stays only beside a contract test that runs the real binary |
| 31 Installer end to end (QEMU) | can start now (after 17, 26-30, 30A) | stub ISO |
| 32 M3 founder run | needs 31 | n/a |
| 33 Migration bundle and program mapping | can start now | pure |
| 34 Windows PC checks and guided actions | can start now | fake `WinProbe` |
| 35 Make-USB tool | can start now (after 1; throwaway test key; the real public key arrives with the founder chore) | `--allow-file` loop file |
| 36 Windows assistant app | Rust bridge can start now (after 33-35); UI needs SP1 Task 8 | mock bridge |
| 37 First-boot import | can start now (after 1, 33); the first-run step that hosts it needs SP3 M3 | dbusmock NetworkManager |
| 38 M4 founder run | needs 33-37 | n/a |
| 39 Snapshot-update core | can start now (after 5) | pure |
| 40 Btrfs backend | can start now (after 1, 5, 6, 39) | loop or guest images |
| 41 Boot confirmation and fallback | can start now (after 1, 5, 40) | QEMU with the spike rootfs |
| 42 Scheduling, modes, `updates.rs` | can start now (after 39-41), except the toast part, which needs SP1 Task 29 and Cross-plan request 1 | fake clocks |
| 43 Converted-machine safety and words | can start now (after 14, 39, 40) | local apt repo with three versions |
| 44 Boot report note | can start now (after 39) | dbusmock notifications |
| 45 Recovery menu | can start now (after 9, 28, 40) | QEMU with the spike rootfs |
| 46 Whole-system memory gate | needs SP1 Task 15 (`pikko-mem`) | n/a |
| 47 M5 founder run | needs everything above | n/a |
| 48 Package the SP6 programs (`pikko-system`, `pikko-live` file lists) | skeleton is Task 17; each file list line is added by the task that creates the file | `t_packages.sh` |

## Global Constraints

- **Repo hygiene:** no Claude attribution anywhere (no `Co-Authored-By` trailer, no credit in files); no `CLAUDE.md` or `.claude/` in the repository; never `--no-verify`.
- **Secrets only in native fields.** Every password, PIN or key box is native (Calamares Qt fields, the shell's GTK prompts, Ubuntu's own polkit prompt for conversion, Plymouth's prompt, the console's `login`). No web code, no log, no journal and no bundle ever holds one. Wi-Fi passwords leave Windows only if ticked; browser password stores are never exported.
- **No free-form commands.** Every external program is started from a fixed table of argv builders (one `tools.rs` per crate). Privileged helpers take only fixed subcommands (`apply|undo|status`, `stage <id>`) and never a path or command from a caller (`stage` may take one `--target DIR` that must be a mount point listed in `/proc/self/mountinfo`; Advanced only, Task 30). Polkit actions name those helpers. The one program that takes a root directory, the build-time `pikko-image-steps` (Task 9), is in **no** package, has no polkit action and refuses `/`.
- **No on-device AI model** in the image or in any package of this plan (it arrives in a later update).
- **Indicator honesty.** Nothing in this sub-project sets the AI indicator. The Try-mode note and update notes show only what the machine reports.
- **No network from shell/app UI.** Bundles keep CSP `default-src pikko:; connect-src 'none'`. Downloads (image, release check) happen in Rust backends with a fixed User-Agent `pikko-<tool>/<version>` and nothing else identifying. **No Pikko server:** no hardware report, no crash upload, no telemetry; phased updates have no automatic pausing.
- **Safety rules (spec 8.9, copied):** never delete or overwrite a partition without explicit, specific confirmation; never touch an encrypted (BitLocker) volume without the user unlocking or suspending it; a failed or interrupted install leaves the previous OS bootable; a failed or interrupted update leaves the previous version bootable. Windows Boot Manager is never removed.
- **Files are never touched:** no conversion, install-beside, update or rollback step changes a user's files. Tests hash `/home` (and the Windows file tree) before and after.
- **Conversion (spec 3.2, exact):** kernel, drivers, apt, snap, Flatpak, firmware kept; accounts and homes untouched; apps kept; Wi-Fi, VPN, printers, Bluetooth, keyring kept; GDM disabled and greetd enabled; GNOME session entries diverted; GNOME first-run, update notifier and Software not started in Pikko; boot splash and menu switched; GNOME packages kept 30 days then removal offered ("Remove the old Ubuntu desktop (frees ~1.5 GB)", asks first); `/etc/os-release` unchanged on converted machines; journal at `/var/lib/pikko/conversion.json`; a btrfs snapshot first when the root is btrfs. Three ways back: Settings › Updates & recovery, the boot menu's "Pikko recovery", `sudo pikko-convert --undo`.
- **Install image (spec 3.1, 5.6, 8.1):** x86_64 first, signed shim and kernel, Secure Boot on. The ISO boots and runs live on UEFI **and** legacy BIOS; **installing is UEFI only** in the first release (R2). `/etc/os-release` `ID=pikko`, `ID_LIKE=ubuntu`, `UBUNTU_CODENAME` kept. snapd is not installed and nothing blocks installing it on the first Snap install (SP7); Firefox from Mozilla's apt repository. **ISO ≤ 2,000,000,000 bytes**, because a GitHub release asset must be under 2 GiB (ruled; Task 17 has the trim order).
- **Installer (main design 8.5):** order is read-only checks → create our partitions in existing free space (**the installer never resizes NTFS**; Windows is shrunk inside Windows, 30 Nov decision) → copy with a progress journal → bootloader last. On battery: need the charger or more than 50% battery; **a computer with no battery counts as on power** (one shared function, R12). Lid and idle blocked while installing. Choices: Try / Install beside (recommended; uses the free space already on the disk, with a slider up to that space; if there is not enough, plain steps to shrink in Windows or run the assistant, and Replace is offered) / Replace (type the disk's name to enable) / Advanced.
- **Updates (spec 9.5.1, main design 8.7):** snapshot first → apply into a new snapshot while the running system is untouched → switch on next start → automatic fallback to the last good snapshot; previous kernel always kept; automatic installs 1-5 AM (adjustable), never forced restart while active; "Tonight" restarts only when idle and on power; modes Automatic / Tell me first / Manual; security fixes not pausable for more than 14 days without a warning; no big downloads on metered connections; firmware only on charger; phased roll-out through apt's `Phased-Update-Percentage`.
- **Memory (spec section 8):** ≤ 1 GB idle on the 8 GB reference laptop is release-blocking (Task 46); base system + compositor + shell ≤ 800 MB. Image: no GNOME, no file indexer, no snapd; zram (`systemd-zram-generator`) and `systemd-oomd` on. Converted machines are measured and reported, not gated.
- **Packaging:** no maintainer script touches a home folder; upgrades never restart a running session; purge removes package files only. Installing `pikko-os`, `pikko-convert` or `pikko-system` changes nothing about the running desktop; only **running** `pikko-convert` (journalled) switches it (R14).
- **Style:** Pikko palette and fonts from `desktop/ui/src/lib/tokens.css`; plain words, no jargon on any user screen (Task 30 lints this: `GPT`, `ESP`, `LUKS`, `subvolume`, `initramfs`, `grub`, `fsck` never appear in user copy).

## Review Focus

1. **Power cut while making room for Pikko.** The installer never resizes NTFS (Task 2 showed `ntfsresize` is not power-cut safe, so the founder moved the shrink into Windows, 30 Nov). The only shrink is Windows' own, run from the migration assistant with Windows' own size checks. Expected: Windows boots after any interruption (Windows' own tool is the one that handles it), nothing in the installer touches an NTFS size or an existing partition entry, and a power cut during our own partition creation leaves every Windows partition byte-identical and resumes or rolls back from the saved table dump. Pinned in Task 26 (`installer_never_runs_ntfsresize_or_edits_existing_entries`, `kill_during_create_partitions_then_resume_or_rollback`), Task 34 (`shrink_never_below_windows_reported_minimum`) and Task 31.
2. **Conversion on an unusual Ubuntu** (LightDM or SDDM as display manager, KDE or Xfce installed, a pending dpkg lock, no network). Expected: plain refusal before any change, never a half-converted machine. Pinned in Task 7 (`unusual_installs_are_refused_in_plain_words`).
3. **Converted machine loses power or crashes halfway through conversion.** Expected: next `pikko-convert --undo` (or re-run) completes or reverses from the journal; GDM and Ubuntu sessions are never both absent. Pinned in Task 9 (`crash_at_every_step_then_undo_restores_state`).
4. **Stick pulled or battery unplugged mid-install, then the user boots the stick again.** Expected: pause with plain words, then Resume offered from the journal; no completed stage runs again. Resume re-asks the account password (and disk passphrase) because none is ever stored (R11); there is no half-shrunk NTFS to handle because the installer never shrinks one. Pinned in Task 29 (`stick_removed_pauses_and_resume_skips_done_stages`), Task 25 (`resume_skips_completed_stages`, `resume_asks_for_secrets_and_never_stores_them`) and Task 26.
5. **A bad Pikko release already installed everywhere.** Expected: the fixed version can be marked to reach everyone at once and the previous two releases stay installable; a new snapshot that fails to boot falls back by itself. Pinned in Task 14 (`immediate_notes_line_gives_100`) and Task 41 (`unconfirmed_boot_falls_back_to_last_good`).
6. **A secret leaking to disk, a log or the journal** (account password, disk passphrase, Wi-Fi passwords, browser stores). Expected: none ever; Resume asks again. Pinned in Tasks 6, 25, 26, 27 (`no_password_text_anywhere_in_target_or_logs`) and 33.

---

## Rulings (my call) that the tasks rely on

- **R1 Installer disk work is Pikko's own.** `pikko-install` (Rust) does checks, partitioning (new partitions in existing free space only; **never an NTFS resize**), formatting, copy and bootloader with fixed-argv tools, so the order, the journal and resume are ours. Calamares supplies the frame, language, keyboard, time zone and (view-only, R11) users modules, our view modules and thin job shims. Calamares's own `partition` module (KPMcore) is used only for **Advanced**, which has no resume before the copy stage.
- **R2 Journal lives on the ESP** (`/EFI/pikko-install/journal.json`), not "on the new partition" (spec 8.5), because the new partition doesn't exist yet during the first stages. It is mirrored into the target at the end. **Install beside Windows needs UEFI + GPT** in the first release (controller ruling). **Installing at all needs the live system to have booted in UEFI** (my call, controller to confirm): on a legacy-BIOS boot the live session and hardware check work, and every install mode is refused in plain words ("This computer starts in an older way. Pikko OS can't be installed on it yet. You can still try it."). A UEFI-booted computer whose Windows is on an MBR disk is offered Replace or Advanced, not Beside. There is no `grub-pc` install path, no BIOS-boot partition and no BIOS e2e test; Task 3 still proves the live ISO boots under BIOS.
- **R3 Layout on the image:** GPT; ESP (reused if present, never reformatted); `/boot` ext4 1 GiB (shared by all snapshots, GRUB can write its environment there); root btrfs (optionally inside LUKS2) with subvolumes `@` (root), `@home`, `@log` (`/var/log`), `@flatpak` (`/var/lib/flatpak`), `@snapshots` (`/.snapshots`, snapper's), `@roots` (`/.pikko-roots`, the A/B update roots), `@snapd` (`/var/lib/snapd`) and `@varsnap` (`/var/snap`) (empty until SP7 installs snapd on the first Snap install; they exist so a root rollback never desyncs snap state), eight subvolumes in all. Ubuntu defaults to ext4, so the installer's default is btrfs (main design 5.2) and Advanced can pick ext4 (then updates are "package safety only", Task 43).
- **R4 snapper stays** (agentd's `core/pikko-agent/src/undo.rs` already calls `snapper create` and `snapper undochange` on btrfs roots) for "asks first" undo. **A/B update roots are separate** (`@roots`), so the two never share a directory. Task 5 proves snapper still works after a switch.
- **R5 A/B updates are image-only.** Converted machines keep apt and (on btrfs) get one snapshot before conversion; converted ext4 or btrfs machines get "Pikko packages only" rollback from the apt pool, which keeps the previous two releases.
- **R6 One version.** A release tag `vX.Y.Z` versions every Pikko package (`cargo deb --deb-version`), so `apt install pikko=<v> pikko-desktop=<v> …` always works for rollback.
- **R7 Recovery is a plain numbered console menu** on tty1 (no desktop, no WebKit), because recovery must work when the desktop it repairs doesn't. "Open a terminal" starts `login` for a chosen user (the console asks the password), never a root shell.
- **R8 Live-note:** the Try-mode note is a small native GTK layer-shell pill (`pikko-live-note`), top centre, not a change to the menu bar.
- **R9 Phase schedule** (age of the release in hours → `Phased-Update-Percentage`): under 24 → 10, under 48 → 25, under 96 → 50, else 100. A release whose notes' first line is `Phasing: immediate` is 100 from the start. A daily workflow republishes the site so the numbers grow.
- **R10 Out of scope:** "Removing the old OS later" (main design 8.6) has no screen in spec 9.6, so it is not in SP6. `do-release-upgrade` integration waits for the next LTS; the snapshot kind `Major` (kept 30 days) exists but nothing creates it yet.
- **R11 Account and secrets.** Calamares's `users` module is used as a **view only** (it is in `show`, never in `exec`); it fills global storage with login, full name, hostname and password. Pikko's `account.rs` creates the account in the target (`chroot <target> useradd …`, then `chpasswd` with `login:password` on **stdin**, never argv, env or a file). Secrets (account password, disk passphrase) live only in the memory of the running `pikko-install` and its Calamares shim, arrive over stdin or an inherited descriptor and are zeroized. The ESP journal holds only non-secret `answers` (locale, keyboard, time zone, hostname, login, full name, picture name, encrypt yes/no). After a pulled stick or a power cut the live session starts fresh: Calamares shows its screens again pre-filled from `answers`, asks for the password (and passphrase) again, and the engine continues; a stage that needs a secret that isn't there returns `Paused(NeedSecrets)`.
- **R12 Power rule, one function.** `pikko_os_core::power::power_ok(&PowerFacts)` is true when the machine has no real battery, or is on mains, or the battery is above 50%. "Has a battery" means a `power_supply` entry of type `Battery` whose `scope` is not `Device` (mice and headsets don't count). Tasks 7, 24, 29 and 42 all call it (or `on_power`, its mains-or-no-battery half). A desktop, a Docker container and a UTM VM are "on power".
- **R13 Resume and the plan hash.** `plan_hash` is the sha256 of canonical JSON of the mode and the **original** disk facts saved when the plan was made (never the current disk). Resume recomputes the plan from the journal's own saved facts and compares the hash, checks that the disk is the same disk (id and size), and that the partition table is consistent with the stages marked done. The read-only checks are **not** re-run on resume except power and the live medium. (Removed 30 Nov: the marked-for-check exception for an interrupted `ResizeFs`, and the resize idempotence rule, because the installer has no resize stage.) `CreatePartitions` is idempotent by observation: if the planned partitions already exist in the table it is marked done without creating them again.
- **R14 Packages.** `pikko-os` is a pure arch-all metapackage. Programs ship in arch-specific packages: `pikko-convert` (conversion helper, CLI, polkit action), `pikko-system` (snapshot updates, recovery menu, boot report, import, `pikko-bootctl`), `pikko-live` (installer, Calamares config, hardware check, live-session files, image-only), plus arch-all `pikko-os-image` (identity, apt preferences, `PIKKO LIVE READY` unit). All share one version (R6).
- **R15 Boot look has one owner.** SP3's `pikko-boot-theme enable|disable` switches Plymouth and GRUB. The conversion step library calls it (`Step::BootTheme`) and never edits those files itself; the image build calls the same step inside the image chroot.

## Founder chores (not tasks for implementers)

Mentioned in chat by the controller, no tickets, not Blocked cards:

- **Trademark and identity check** for the name "Pikko OS" and its logo, **before M2 ships** (before any image is attached to a public release).
- **The minisign key pair**: create it, keep the secret, store it as the repository secret `PIKKO_IMAGE_SIGNING_KEY` and commit only the public half as `os/keys/pikko-image.pub` (Task 18).
- **Windows code signing decision** (buy a certificate, use a signing service, or ship unsigned with the SmartScreen warning) before M4 ships to the public (Task 36).
- **Calamares spike failure:** if Task 4 fails, the choice is the founder's (see Task 4).

---

## Milestone M0 · Harness and spikes

### Task 1: OS rig (two roles), QEMU helpers and stub packages

The founder's Mac is Apple silicon (arm64) and the image is x86_64. `shim-signed` and `grub-efi-amd64-signed` exist only for amd64, and a QEMU x86_64 guest needs an amd64 kernel. So the rig has two roles (see "Where commands run"): a **build** role that is `linux/amd64` for everything that installs amd64 packages or builds an amd64 root, and a **run** role in the native architecture for QEMU, so that QEMU TCG is the only emulation layer. On an amd64 CI runner both roles are the same image.

**Files:**
- Create: `os/Cargo.toml` (workspace, empty `members = []`, `[workspace.package] version = "0.1.0"`, edition 2024, rust-version 1.93, Apache-2.0).
- Create: `os/docker/{os.Dockerfile,os-run.sh,qemu.sh,selftest.sh,make-windows-like-disk.sh}`, `os/docker/stubs/build-stubs.sh`.

**Interfaces:**
- **Consumes:** the pattern of `desktop/docker/rig-run.sh` (on the branch: image built once, labelled with its Dockerfile hash).
- **Produces:**
  - `os/docker/os.Dockerfile`, multi-stage, `ubuntu:26.04`:
    - stage `kernel` (`--platform=linux/amd64`): installs `linux-image-virtual` and `busybox-static`; keeps `/opt/pikko-test/{vmlinuz,busybox}` (a known amd64 kernel and a static busybox for the self-test and QEMU smoke tests; no `mkinitramfs`, no use of the container's own `/boot`);
    - stage `build` (`--platform=linux/amd64`), image `pikko-os-rig-build`: mmdebstrap, squashfs-tools, xorriso, ntfs-3g, btrfs-progs, dosfstools, e2fsprogs, cryptsetup, efibootmgr, grub-efi-amd64-bin, grub-pc-bin, shim-signed, grub-efi-amd64-signed, snapper, parted, fdisk, minisign, apt-utils, dpkg-dev, shellcheck, rust 1.93.1 with `cargo-deb`;
    - stage `run` (native platform), image `pikko-os-rig-run`: qemu-system-x86, ovmf, ntfs-3g, dosfstools, parted, socat, python3-dbusmock, shellcheck, rust 1.93.1, plus `COPY --from=kernel /opt/pikko-test`.
    - Each image is labelled with the Dockerfile hash; repo at `/src`; named volumes for `os/target` per role; shared work directory `$OS_WORK` = `os/target/work` mounted at `/work` in both roles.
  - `os/docker/os-run.sh [--privileged] [--role build|run] <cmd…>` (default role `build`) and `os/docker/os-run.sh [--privileged] --both SCRIPT [args]`, which runs `SCRIPT build` then `SCRIPT run`. On an amd64 host both roles use one image.
  - `qemu.sh` (sourced, run role): `qemu_disk_new PATH SIZE`, `qemu_start --name N [--iso P] [--disk P]… [--uefi|--bios] [--secureboot] [--mem MB] [--usb-disk P]`, `qemu_serial_wait PATTERN TIMEOUT_S`, `qemu_serial_send TEXT`, `qemu_screenshot PNG` (QMP `screendump`), `qemu_hard_kill` (power cut), `qemu_usb_remove ID` (QMP `device_del`), `qemu_stop`. TCG (`-accel tcg`) always; `-accel kvm` only if `QEMU_ALLOW_KVM=1` and `/dev/kvm` exists. `-display none`, serial to a file in `$QEMU_OUT`.
  - `make-windows-like-disk.sh PATH` (build role; writes into `/work`): a GPT disk image with an ESP holding a stub `/EFI/Microsoft/Boot/bootmgfw.efi` (a tiny GRUB standalone image that prints `WINDOWS STUB BOOTED`), an NTFS "C:" with files of known sha256 and a Recovery partition after it (`mkntfs`, `ntfscp`); used by Tasks 19, 22, 24, 26, 28, 31 and 32.
  - `stubs/build-stubs.sh OUTDIR` (build role): empty debs named `pikko-greeter`, `pikko-branding`, `pikko-apps`, `pikko-desktop`, `pikko-labwc` carrying only the final file paths (greetd config, session files, theme dirs, SP1 Task 6's skip drop-ins) from later sub-projects' specs. The stub `pikko-branding` also ships a **test-double** `/usr/sbin/pikko-boot-theme` that implements SP3 Task 8's documented `enable|disable|status` behaviour (alternative, `/etc/default/grub.d/90-pikko.cfg`, regeneration skipped), so Tasks 9, 10 and 11 can prove undo without SP3. It is replaced by the real script when SP3 Task 8 is on the branch.
- [ ] **Step 1: Write `selftest.sh` first** (phase-split: `build` then `run`). Build phase: asserts `dpkg --print-architecture` is `amd64`, `dpkg -s shim-signed grub-efi-amd64-signed` succeed, and makes a cpio initramfs in `/work` from `/opt/pikko-test/busybox` whose init prints `QEMU SELFTEST OK` to the serial console. Run phase: asserts `file /opt/pikko-test/vmlinuz` is an x86 boot executable; boots it; asserts `qemu_serial_wait 'QEMU SELFTEST OK' 120`; `qemu_screenshot` writes a non-empty PNG; `qemu_hard_kill` ends the process within 2 s; `/usr/share/OVMF/OVMF_CODE_4M.fd` and a Secure-Boot-enrolled vars file exist (`ls /usr/share/OVMF/`; record the real names in `qemu.sh`). It records wall-clock times in `/work/selftest-timing.txt` and prints `OS RIG SELFTEST OK`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --both os/docker/selftest.sh`. Expected: FAIL (image and helpers missing).
- [ ] **Step 3:** Implement the Dockerfile, wrapper and helpers. Add `qemu_usb_remove` using `-device usb-storage,id=…` plus QMP `device_del`. `build-stubs.sh` uses `dpkg-deb --build`.
- [ ] **Step 4:** Rerun. Expected: `OS RIG SELFTEST OK`. Run `shellcheck os/docker/*.sh os/docker/stubs/*.sh`. Expected: clean.
- [ ] **Step 5: Commit** `os: two-role Docker rig with QEMU helpers and stub packages for the image work`.

### Task 2: Spike D, how an interrupted NTFS shrink really behaves

Settles Review Focus 1. Runs in the build role (image files, no loop devices, no QEMU).

**Files:**
- Create: `os/spikes/d-ntfs-shrink/{run.sh,RESULT.md}`.

**Interfaces:**
- **Consumes:** Task 1 (`os-run.sh`, build role).
- **Produces:** `RESULT.md` with these exact keys (`HIBERNATED_PROBE` and `MARKED_FOR_CHECK_RULE` are consumed by Task 24; `RESIZE_INTERRUPT_STATES` and `RESIZE_RETRY_SAFE` are the evidence behind the 30 Nov decision that the installer never resizes NTFS, and no task consumes them any more):
  - `RESIZE_INTERRUPT_STATES`: for each kill point (before the first write; mid data move; after metadata, before the volume size field), whether `ntfsresize --info -f` still succeeds, whether `ntfsfix -n` reports the volume marked for a Windows check, and whether file contents (`ntfscat` of known files) are intact;
  - `RESIZE_RETRY_SAFE=yes|no`: may `ntfsresize --size` simply be run again after each interruption;
  - `HIBERNATED_PROBE`: the exact `ntfs-3g.probe --readwrite` exit codes for a clean, hibernated and marked-for-check volume;
  - `MARKED_FOR_CHECK_RULE`: what the installer must say and do (tell the user to start Windows once, or continue with `-ff`).
- [ ] **Step 1:** Write `run.sh`: `mkntfs -F` a 2 GiB image, fill it with files of known sha256 (`ntfscp`), run `ntfsresize --no-action` then the real `ntfsresize --size 1G`, `SIGKILL` it at three points (poll the image's modification count; no sleeps tuned by hand), then run the checks above after each kill and after a plain rerun. The script exits non-zero if any file's sha256 differs after a *completed* retry.
- [ ] **Step 2:** Run `os/docker/os-run.sh os/spikes/d-ntfs-shrink/run.sh`. Expected: FAIL until the script prints a filled results table.
- [ ] **Step 3:** Make it run; write `RESULT.md` from the output. **If a retry ever loses a file, stop and report to the controller**: Install beside is then Replace-only until the founder decides. (Outcome, 30 Nov: `RESIZE_RETRY_SAFE=no`; the founder decided Windows is shrunk inside Windows and the installer only uses existing free space; see "Decisions applied".)
- [ ] **Step 4:** Rerun twice. Expected: identical results both times.
- [ ] **Step 5: Commit** `os: spike D result for interrupted NTFS shrinks`.

### Task 3: Spike A, casper image build

The rootfs, squashfs and ISO are always built in the **build role** (amd64), so results do not depend on the Mac. The boots run in the **run role** (QEMU TCG). Both phases are one script run with `--both`.

**Files:**
- Create: `os/spikes/a-casper/{build.sh,boot-test.sh,RESULT.md}`.

**Interfaces:**
- **Consumes:** Task 1 (both roles, `qemu.sh`).
- **Produces:** `RESULT.md` keys consumed by Tasks 17-19, 28:
  - `BUILD_TOOL=mmdebstrap|debootstrap` (and the exact invocation that produced an **amd64** rootfs in the build role under `--privileged`, natively with `--arch=amd64`; no qemu-user or binfmt);
  - `ISO_LAYOUT`: the paths in the ISO (`casper/vmlinuz`, `casper/initrd`, `casper/filesystem.squashfs`, GRUB EFI via shim-signed and grub-efi-amd64-signed, BIOS via grub-pc-bin) and the `xorriso` command;
  - `SQUASHFS_COMP`: compressor and block size, with the size each gives for the spike package set, and the extrapolation to the full set against the 2,000,000,000-byte gate;
  - `KERNEL`: `linux-generic` or `linux-generic-hwe-26.04` (what `apt-cache policy` shows installable in resolute) and how the HWE kernel is chosen on the ISO;
  - `STICK_PULL=toram|reattach|none`: what happens to a live session when the boot medium disappears (QMP `device_del` on the USB disk), with and without `toram`, and which of the two the installer uses (Task 29);
  - `CMDLINE`: the kernel command line (`boot=casper`, `quiet splash`, `panic=…`, the live user name casper creates);
  - `HOST_TIMINGS`: wall-clock for the build and for each of the three boots, on the Mac and (once CI has run it) on an amd64 runner, so later task estimates are honest;
  - `TRIM_SAVINGS`: the megabytes saved by each trim step of Task 17's ordered list, measured on the spike set (compressor and block size; excluding docs, man and info pages and locales the installer does not offer; `linux-generic` instead of the HWE kernel; dropping `fwupd`), consumed by Task 17.
- [ ] **Step 1: Write `boot-test.sh` first.** For each of UEFI + Secure Boot (OVMF secure-boot vars), UEFI without it, and legacy BIOS: boot the spike ISO from a USB-storage device and assert `qemu_serial_wait 'PIKKO LIVE READY' 600` (a systemd unit in the spike rootfs prints it on the serial console). For the Secure Boot run also assert `mokutil --sb-state` output over serial says enabled. Then pull the USB with `qemu_usb_remove` and record what the serial log shows.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/spikes/a-casper/boot-test.sh`. Expected: FAIL (no ISO).
- [ ] **Step 3:** Write `build.sh` (rootfs → `mksquashfs` → `xorriso` hybrid image). Use the spike package set `ubuntu-minimal casper linux-generic shim-signed grub-efi-amd64-signed grub-pc-bin systemd-oomd systemd-zram-generator`. No snapd (`apt-get -s install snapd` must not be pulled in; record the check).
- [ ] **Step 4:** Rerun (slow: TCG; expect tens of minutes). Expected: all three boots pass. Write `RESULT.md`. **If Secure Boot with the signed chain cannot boot the ISO, stop and report.**
- [ ] **Step 5: Commit** `os: spike A result, casper ISO that boots under UEFI, Secure Boot and BIOS`.

### Task 4: Spike B, Calamares as the installer frame

**Files:**
- Create: `os/spikes/b-calamares/{run.sh,RESULT.md,module-probe/}`.

**Interfaces:**
- **Consumes:** SP1 Task 1's `desktop/docker/rig-run.sh` and `desktop/docker/rig/rig.sh` (labwc headless, `rig_up`, `rig_shot`, `rig_atspi_dump`; **finished and on the branch**), calamares from universe. The rig runs natively on the Mac (arm64); Calamares's UI behaviour does not depend on the CPU architecture.
- **Produces:** `RESULT.md` with pass/fail and notes for each criterion, consumed by Tasks 29-30:
  - **P1** calamares 3.3.14 starts under the rig with a custom `branding.desc`, and a screenshot shows our colours;
  - **P2** a Python job module can run one fixed-argv program and report progress (`libcalamares.job.setprogress`) and failure;
  - **P3** a custom view step renders (QML view module, or Qt widgets if QML is unavailable); record which and how it receives data (global storage JSON) and sets "Next" enabled/disabled;
  - **P4** Calamares runs the sequence welcome → language → keyboard → locale → `users` **view** → our views, with **only our job modules in `exec`** (no `partition`, no `mount`, no `users` job); record the exact global-storage keys the `users` view fills (login, full name, hostname, password), prove a Python job shim can read them and pipe them to a child process's stdin without writing a file, and prove `rootMountPoint` is unset and unused (our jobs use a fixed `/target`, R11);
  - **P4b** the same sequence for Advanced, with Calamares's `partition` and `mount` modules in `exec` before our jobs: record where `rootMountPoint` points so Task 30 can pass it as `--target`;
  - **P5** how to drive the sequence without a human for tests (`calamares -d` options or the test-module tool, or `wtype` in the rig), exact command;
  - **P6** Qt exposes accessible names in the AT-SPI dump.
- [ ] **Step 1:** Write `run.sh`: it installs calamares in the rig image layer (`os-run.sh` extra layer or `apt-get` at run time in the container), runs each probe, and prints `P1 PASS`… lines.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh os/spikes/b-calamares/run.sh`. Expected: FAIL.
- [ ] **Step 3:** Build the probes (a throwaway `module-probe/` job and view module). Write `RESULT.md`.
- [ ] **Step 4:** Rerun. Expected: P1-P5 PASS (P6 recorded either way). **If P1, P2 or P4 fails, the plan stops** and the controller brings the choice to the founder; this plan does not pre-decide it. Spec risk 11's fallback is Ubuntu's own installer, which is a snap in 26.04 and would need snapd on the image (the founder's snapd-on-demand decision says no snapd preinstalled), so the options for him include that, a different installer frame, or Pikko's own installer screens, each with its cost. Tasks 27, 29-31 wait for his answer.
- [ ] **Step 5: Commit** `os: spike B result, Calamares as installer frame`.

### Task 5: Spike C, btrfs snapshot updates with automatic fallback

Settles the "Left to the builder" snapshot mechanics (spec 16). Ruling R3 and R4 are the hypothesis; the spike proves or replaces them.

**Files:**
- Create: `os/spikes/c-btrfs-ab/{assemble.sh,run.sh,RESULT.md}`, `os/docker/disk.sh`.

**Interfaces:**
- **Consumes:** Task 1 (the script is phase-split: `run.sh build` assembles with `disk.sh` in the build role, `run.sh run` boots in the run role), Task 3's rootfs recipe.
- **Produces:**
  - `RESULT.md` keys consumed by Tasks 26, 28, 39-41:
    - `DISK_ASSEMBLY=docker|guest`: step 0 tries `mkfs.btrfs` and `mount` on a loop device under `os-run.sh --privileged`; if the Docker VM kernel can't, the assembly script runs inside a QEMU guest booted from Task 3's ISO;
    - `ROOT_FLAGS`: the kernel `rootflags=subvol=…` form that boots a snapshot root;
    - `GRUBENV`: the `grub-editenv` variables and the exact `grub.cfg` fragment for try-once and fallback (below);
    - `CHROOT_BINDS`: the bind-mount list for updating a snapshot (`/proc /sys /dev /run /boot`, resolv.conf) and what must not run inside (`grub-install`, `update-grub`);
    - `KERNEL_KEEP`: how versioned kernels in the shared `/boot` stay for every referenced snapshot;
    - `SNAPPER_AFTER_SWITCH=ok|broken`: `snapper create` then `snapper undochange` work after booting into an `@roots` snapshot with `@snapshots` mounted at `/.snapshots`;
    - `STALE_RULE`: the cheap test that a prepared snapshot is stale (sha256 of `/var/lib/dpkg/status` at snapshot time).
  - `os/docker/disk.sh`: `disk_make_image PATH LAYOUT.json` (partitions, filesystems, subvolumes per R3) and `disk_mount_target DIR`, hiding the `DISK_ASSEMBLY` choice from later tasks.
- [ ] **Step 1: Write `run.sh` first.** Assemble a disk (ESP, ext4 `/boot`, btrfs with the R3 subvolumes), install a rootfs and GRUB (removable path, no NVRAM), then in QEMU UEFI:
  1. boot `@`; create root snapshot A in `@roots`, update it in a chroot (a marker package version bump), write the try-once variables; reboot; assert `UPDATED-ROOT` marker over serial and that `@` is unchanged;
  2. boot-confirm the good root; assert the fallback variable is cleared;
  3. create snapshot B that breaks boot (empty initramfs entry, `panic=5`); reboot; assert two automatic resets later the serial log shows the previous good root;
  4. `qemu_hard_kill` during step 1's chroot update; assert the next boot is the old root and `/var/lib/pikko/snapup` has no confirmed update;
  5. `SNAPPER_AFTER_SWITCH` check.
  Expected assertions print `SPIKE C OK`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/spikes/c-btrfs-ab/run.sh`. Expected: FAIL.
- [ ] **Step 3:** Make it pass; write `RESULT.md` and `disk.sh`.
- [ ] **Step 4:** Rerun twice (slow). Expected: `SPIKE C OK` both times. **If the fallback cannot be made reliable, stop and report.**
- [ ] **Step 5: Commit** `os: spike C result, A/B snapshot roots with try-once fallback`.

---

## Milestone M1 · Conversion and rollback (the first public path)

### Task 6: `os/core` crate and the conversion journal

**Files:**
- Create: `os/core/{Cargo.toml,src/lib.rs,src/journal.rs,src/tools.rs}` (crate `pikko-os-core`, added to the workspace).
- Test: `os/core/tests/journal.rs`.

**Interfaces:**
- **Produces** (all `serde`; macOS-testable):
  - `tools.rs`: `pub trait Runner { fn run(&self, argv: &[&str]) -> io::Result<Output>; }`, a recorder implementation for tests, and `pub enum Target { Host, Root(PathBuf) }` with `Target::root(path) -> Result<Target, TargetError>` (absolute, exists, no `..`, no shell metacharacters; `/` is allowed only through the library, never through a binary's command line). `Host` is the running system (online `systemctl`); `Root(r)` is an offline root (a chroot directory, or `/` in Docker tests where systemd is not PID 1). Task 8's argv builders and Task 9's Executor take a `Target`.
  - `pub const JOURNAL_PATH: &str = "/var/lib/pikko/conversion.json";`
  - `pub struct Journal { pub version: u32, pub started_unix: u64, pub profile: Profile, pub snapshot: Option<SnapshotRef>, pub steps: Vec<Entry>, pub state: JournalState, pub gnome_unused_since_unix: Option<u64> }`
  - `pub enum Profile { Converted, Image }`, `pub enum JournalState { Applying, Applied, Undoing, Undone, GnomeRemoved }`
  - `pub struct Entry { pub step: Step, pub status: StepStatus }`, `pub enum StepStatus { Intent, Done, Reverted }` (an entry is written as `Intent` **before** the action and flipped to `Done` after, so a crash is always visible)
  - `pub enum Step` (defined in Task 8; this task uses a placeholder `Step::Test(String)` behind `#[cfg(test)]` only)
  - `impl Journal { pub fn load(path: &Path) -> io::Result<Option<Journal>>; pub fn save(&self, path: &Path) -> io::Result<()> }`: write to `path.tmp`, `fsync`, rename, `fsync` the directory; reject unknown `version`.
  - `pub fn pending_undo(&self) -> Vec<usize>`: indexes of `Intent` and `Done` entries in reverse order.
- [ ] **Step 1: Failing tests:**
  - `save_is_atomic_and_fsynced` (a failing rename leaves the old file intact; use a trait object for the filesystem ops);
  - `intent_entries_are_undone_too` (`pending_undo` includes `Intent` entries);
  - `unknown_version_is_refused`;
  - `journal_never_stores_secrets` (serialising a journal containing only typed steps has no field named `password`, `secret`, `key` or `token`, checked over `serde_json::to_value`);
  - `target_rejects_relative_and_dotdot_and_metachar_paths`.
- [ ] **Step 2:** Run `cargo test --manifest-path os/Cargo.toml -p pikko-os-core`. Expected: FAIL.
- [ ] **Step 3:** Implement. `tools.rs` holds `Runner`, the recorder and `Target`.
- [ ] **Step 4:** Rerun (macOS too). Expected: PASS.
- [ ] **Step 5: Commit** `os: pikko-os-core with the crash-safe conversion journal`.

### Task 7: Conversion preflight and refusals

**Files:**
- Create: `os/core/src/{preflight.rs,power.rs}`.
- Test: `os/core/tests/{preflight.rs,power.rs}`.

**Interfaces:**
- **Consumes:** Task 6's crate.
- **Produces:**
  - `power.rs` (R12, shared by Tasks 7, 23, 24, 29, 42): `pub struct PowerFacts { pub has_battery: bool, pub on_ac: bool, pub battery_percent: Option<u8> }`; `pub fn power_ok(p: &PowerFacts) -> bool` = `!p.has_battery || p.on_ac || p.battery_percent > Some(50)`; `pub fn on_power(p: &PowerFacts) -> bool` = `!p.has_battery || p.on_ac`; `pub fn power_facts_from(root: &Path) -> PowerFacts` reading `/sys/class/power_supply/*/{type,online,capacity,scope}` (a `Battery` entry with `scope` `Device` is a peripheral and does not count; no directory at all means no battery).
  - `pub struct SystemFacts { pub os_id: String, pub version_id: String, pub display_manager: Option<String> /* target of /etc/X11/default-display-manager */, pub installed: BTreeSet<String> /* package names */, pub free_mb_root: u64, pub power: PowerFacts, pub root_fstype: String, pub dpkg_locked: bool, pub apt_working: bool, pub existing_journal: Option<JournalState>, pub in_gnome_session: bool }`
  - `pub enum Refusal { NotUbuntu2604, OtherDisplayManager(String), OtherDesktopInstalled(String), NotEnoughSpace { need_mb: u64, have_mb: u64 }, NeedPower, PackageManagerBusy, AlreadyConverted, UndoInProgress }`
  - `impl Refusal { pub fn words(&self) -> String }`
  - `pub fn preflight(f: &SystemFacts) -> Vec<Refusal>` (empty means go) and `pub const NEED_FREE_MB: u64 = 2048;` (my call: Pikko's packages and Plymouth/GRUB rebuilds need about 1.5 GB); `NeedPower` is `!power_ok(&f.power)`.
  - `pub const OTHER_DESKTOPS: &[&str] = &["plasma-desktop", "xfce4-session", "cinnamon", "mate-session-manager", "lxqt-session", "budgie-desktop"];` and `OTHER_DISPLAY_MANAGERS` (`lightdm`, `sddm`, `lxdm`; anything but `gdm3` is refused).
  - `pub fn facts_from_root(root: &Path, r: &dyn Runner) -> io::Result<SystemFacts>`: reads `/etc/os-release`, `/etc/X11/default-display-manager`, `dpkg-query -W -f='${Package}\n'` output, `statvfs`, `/sys/class/power_supply`, lock files.
- [ ] **Step 1: Failing tests:** `ubuntu_2604_gdm_passes`; `unusual_installs_are_refused_in_plain_words` (lightdm, `plasma-desktop` installed, `os_id = "linuxmint"`, `version_id = "24.04"`: each gives its `Refusal` and `words()` has no jargon from the Global Constraints list and mentions what to do next); `battery_49_unplugged_refused_51_passes`; `no_battery_counts_as_power` (no `power_supply` directory, as in a desktop, a Docker container and a UTM VM, gives no `NeedPower`); `peripheral_battery_is_not_the_computers_battery`; `refuses_while_dpkg_locked`; `second_run_after_applied_says_already_converted`; `facts_from_fixture_tree` (a fixture root directory).
- [ ] **Step 2:** Run the crate tests. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (macOS). Expected: PASS.
- [ ] **Step 5: Commit** `os: conversion preflight with plain-words refusals`.

### Task 8: Conversion step catalog (what changes, as typed reversible steps)

**Files:**
- Create: `os/core/src/steps.rs`, `os/core/data/diverted-sessions.list`.
- Test: `os/core/tests/steps.rs`.

**Interfaces:**
- **Consumes:** Tasks 6 (`Target`, `Runner`) and 7 (`SystemFacts`); SP3 Task 8's `pikko-boot-theme` (R15) by its documented command line only.
- **Produces:**
  - `pub enum Step { Divert { path: String }, UnitDisable { unit: String, was_enabled: bool }, UnitEnable { unit: String }, BootTheme, SnapshotTaken { id: String } }` (replaces Task 6's placeholder). There are **no** steps that write Plymouth, initramfs or GRUB files: `BootTheme` calls SP3's `pikko-boot-theme enable`, whose own `disable` is its undo, so only one mechanism edits the boot files (R15).
  - `pub fn plan(profile: Profile, f: &SystemFacts) -> Vec<Step>`, in this exact order for `Converted`:
    1. `SnapshotTaken` is added by the runner, not planned here;
    2. `UnitDisable gdm.service` (only if enabled), then `UnitEnable greetd.service`;
    3. one `Divert` per file in `diverted-sessions.list` that exists: `/usr/share/wayland-sessions/{ubuntu,ubuntu-wayland,gnome,gnome-wayland}.desktop`, `/usr/share/xsessions/{ubuntu,ubuntu-xorg,gnome,gnome-xorg,gnome-classic,gnome-classic-xorg}.desktop` (the list is data; the implementer reads the real files from `ubuntu-session`, `gnome-session-common` and `gnome-session-bin`, checked in the Docker image of Task 10);
    4. `BootTheme`.
  - GNOME first-run, update notifier and GNOME Software are kept out of Pikko by SP1 Task 6's skip drop-ins (`ExecCondition=/usr/libexec/pikko/pikko-not-in-pikko`) shipped in `pikko-desktop`. This catalog writes none of them (they are not steps and there is no `skip-units.list`).
  - For `Image`: `UnitEnable greetd.service` and `BootTheme`; steps for targets that are absent from the rootfs (GDM, GNOME session files) are dropped, so the image build reuses the same code and the same single boot-theme mechanism.
  - `pub enum Direction { Apply, Undo }` and `pub fn argv(step: &Step, direction: Direction, target: &Target) -> Vec<Vec<String>>`, the fixed argv lists:
    - `Host`: `dpkg-divert --local --rename --divert <path>.pikko-diverted --add <path>` (and `--rename --remove`); `systemctl disable|enable <unit>`; `/usr/sbin/pikko-boot-theme enable|disable`.
    - `Root(r)`: the same, each with the root made explicit: `systemctl --root=<r> …`, `dpkg-divert --admindir <r>/var/lib/dpkg --instdir <r> …` (if Task 9's Docker test shows resolute's `dpkg-divert` cannot do this, the builder uses `chroot <r> dpkg-divert …` and records why), and `chroot <r> /usr/sbin/pikko-boot-theme enable|disable`. A `chroot` argv needs `/proc`, `/sys` and `/dev` bound inside the root; Task 9's Executor owns those mounts and unmounts.
- [ ] **Step 1: Failing tests:** `plan_order_is_dm_then_sessions_then_boot_theme`; `every_step_has_an_undo_argv`; `argv_never_contains_shell_metacharacters_or_home_paths` (no `;|&$` and no `/home` or `~` in any argv); `absent_session_files_are_not_planned`; `image_profile_has_greetd_and_boot_theme_but_no_gnome_steps`; `root_target_makes_every_argv_name_its_root` (every argv under `Root(r)` carries `--root=<r>`, `--instdir <r>` or starts `chroot <r>`, and names no path outside `<r>`); `boot_theme_is_the_only_boot_file_writer` (no argv names `update-grub`, `update-initramfs`, `update-alternatives` or `/etc/default/grub.d`).
- [ ] **Step 2-4:** Run `cargo test … -p pikko-os-core steps`. Expected: FAIL, then PASS (macOS).
- [ ] **Step 5: Commit** `os: typed reversible conversion steps`.

### Task 9: Executor, undo, crash safety and the image-steps binary

**Files:**
- Create: `os/core/src/executor.rs`, `os/core/src/bin/pikko-image-steps.rs`, `os/docker/convert-tests/{run.sh,t_crash.sh}`.
- Test: `os/core/tests/executor.rs`.

**Interfaces:**
- **Consumes:** Tasks 1 (rig, stubs), 6-8.
- **Produces:**
  - `pub struct Executor<'a> { pub runner: &'a dyn Runner, pub target: Target, pub journal_path: PathBuf, pub progress: &'a dyn Fn(Progress) }`, `pub struct Progress { pub done: usize, pub total: usize, pub words: String }`. The journal path is inside the target for `Root` (`<root>/var/lib/pikko/conversion.json`).
  - `fn apply(&self, steps: Vec<Step>) -> Result<(), ConvertError>`: journal `Intent`, run the argv for `self.target`, flip to `Done`, `fsync` each time; stops at the first failure, then **undoes what it did** and returns the error. For a `Root` target whose argv use `chroot`, it binds `/proc`, `/sys`, `/dev` into the root first (fixed `mount --bind` argv) and always unmounts afterwards, also on failure.
  - `fn undo(&self) -> Result<(), ConvertError>`: replays `pending_undo()`, idempotently (a divert already removed, a unit already enabled, are not errors); ends `Undone`.
  - Fault injection: env `PIKKO_CONVERT_FAIL_AT=<n>` exits the process hard (`std::process::exit(137)`) before step `n`'s flip to `Done`, compiled only with feature `fault-injection`.
  - `pub enum ConvertError { Step { index: usize, words: String }, Journal(io::Error) }`.
  - **`pikko-image-steps apply --root DIR`**, the image-only entry point (a binary of `pikko-os-core`, **in no package, no polkit action**, run by `build-iso.sh` as root inside the build container): profile is fixed to `Image`; it refuses `/`, a path that is not a directory, a path without `etc/os-release` under it, and any other argument. This is the only root-taking program in the plan; `pikko-convert-helper` (Task 11) stays root-less.
- [ ] **Step 1: Failing tests** with a recorder `Runner`:
  - `apply_then_undo_replays_backwards` (argv order reversed, all `Reverted`);
  - `failing_step_triggers_automatic_undo_of_done_steps`;
  - `undo_is_idempotent_after_a_crash`;
  - `journal_hash_of_home_is_irrelevant` (executor never receives a path under `/home`; assert by scanning recorded argv);
  - `chroot_binds_are_unmounted_even_on_failure`;
  - `image_steps_refuses_slash_and_extra_args`.
  - Docker `t_crash.sh` (build role, `--privileged`): a throwaway root directory (a `mmdebstrap --variant=minbase` tree plus **fake** `gdm.service` and `greetd.service` unit files that each declare `Alias=display-manager.service`, fake session files, and the stub `pikko-branding` with its test-double `pikko-boot-theme`), with `Target::Root(<dir>)`. **There is no systemd as PID 1 in Docker, so every test uses the offline forms**: real `systemctl --root=<dir> enable|disable` symlinks, real `dpkg-divert` (`--admindir`/`--instdir` or chroot, per Task 8), real `update-alternatives` as run by the test double. For every step index `n`, run `apply` with `PIKKO_CONVERT_FAIL_AT=n`, then `undo`; assert `crash_at_every_step_then_undo_restores_state`: a tree hash of `<dir>/etc/systemd`, `<dir>/usr/share/wayland-sessions`, `<dir>/usr/share/xsessions`, `<dir>/etc/alternatives`, `<dir>/etc/default/grub.d` and `dpkg-divert --list` equals the pre-state, and at no point are both gdm and greetd absent from `<dir>/etc/systemd/system/display-manager.service`'s target.
- [ ] **Step 2:** Run `cargo test … -p pikko-os-core executor` and `os/docker/os-run.sh --privileged os/docker/convert-tests/run.sh t_crash`. Expected: FAIL.
- [ ] **Step 3:** Implement. `display-manager.service` can alias only one display manager, so keep the plan's order (disable GDM, then enable greetd) and make undo the exact reverse; the `Intent` entry in the journal covers the window in between.
- [ ] **Step 4:** Rerun. Expected: PASS and `CONVERT CRASH TESTS OK`.
- [ ] **Step 5: Commit** `os: journalled executor with undo, crash injection and the image-steps binary`.

### Task 10: Conversion end to end against a real Ubuntu desktop install, and the GNOME-removal simulation

The 3.2 table, item by item. Slow (a large image); CI runs it on tags and nightly, not on every push.

**Files:**
- Create: `os/docker/convert-tests/{ubuntu-desktop.Dockerfile,t_table.sh,t_table_real_branding.sh,t_removal.sh}`.
- Create: `os/core/data/gnome-remove.list` and `os/core/src/removal.rs`.
- Test: `os/core/tests/removal.rs`.

**Interfaces:**
- **Produces:**
  - Image `pikko-ubuntu-desktop` = `ubuntu:26.04` + `ubuntu-desktop-minimal` + the stub debs of Task 1 + two users with files.
  - `removal.rs`: `pub fn removal_offer(j: &Journal, now_unix: u64, free_mb: u64) -> Option<RemovalOffer>` with `pub struct RemovalOffer { pub size_mb: u64, pub words: String }`; offered only when `state == Applied` and `now - gnome_unused_since_unix >= 30 * 86_400`. Copy: "Remove the old Ubuntu desktop (frees ~1.5 GB)". `pub fn removal_argv() -> Vec<String>`: `apt-get -y remove` plus the packages in `gnome-remove.list` (`gdm3 gnome-shell ubuntu-session gnome-session-bin gnome-session-common` and what `apt-get -s remove` shows is only reachable through them, derived in this task and kept as data). After removal the journal state is `GnomeRemoved` and undo is refused with "The old Ubuntu desktop was removed. To go back, install ubuntu-desktop-minimal first." (my call).
- [ ] **Step 1: Failing tests:**
  - `t_table.sh` (`os-run.sh --privileged`, build role; uses Task 9's executor with `Target::Root("/")`, the offline forms, because Docker has no systemd as PID 1; the boot-theme step runs the stub `pikko-branding`'s test-double): assert each 3.2 row: home checksums unchanged (`find /home -type f | sort | xargs sha256sum | sha256sum`); `gdm.service` disabled and `greetd.service` enabled (`systemctl --root=/ is-enabled`); the Ubuntu splash alternative and `/etc/default/grub.d` return to the pre-state after `--undo`; the stub `pikko-desktop` ships SP1 Task 6's skip drop-ins at their final paths (GNOME first-run, update notifier and GNOME Software are kept out of a Pikko session by `pikko-not-in-pikko`; the real behaviour is checked by eye at Task 16); the Ubuntu and GNOME session files are no longer at their paths and are in `dpkg-divert --list`; `/etc/os-release` byte-identical; `dpkg -s gnome-shell` still installed; `gnome-keyring` and `firefox`/`libreoffice-*` (if installed) untouched; after `--undo` the whole pre-state tree hash returns.
  - `removal_not_offered_before_30_days` and `removal_offered_at_30_days` (Rust).
  - `t_table_real_branding.sh`: the same boot-theme checks with SP3 Task 8's real `pikko-boot-theme`; it prints a skip reason and exits 0 until `os/branding/pikko-boot-theme` exists on the branch.
  - `t_removal.sh`: `removal_never_takes_pikko_keyring_or_user_apps`: `apt-get -s remove $(cat gnome-remove.list)` simulation never lists `pikko-*`, `gnome-keyring`, `firefox`, `libreoffice-*`, `gsettings-desktop-schemas`, `nautilus`/`gnome-text-editor`.
- [ ] **Step 2:** Run both scripts. Expected: FAIL.
- [ ] **Step 3:** Implement `removal.rs`; derive `gnome-remove.list` from the simulation; fix the step catalog data if a session file name differs.
- [ ] **Step 4:** Rerun. Expected: `CONVERT TABLE OK`, `REMOVAL SIM OK`.
- [ ] **Step 5: Commit** `os: conversion tested against a real Ubuntu desktop install, with the 30-day removal offer`.

### Task 11: `pikko-convert` and `pikko-os` packages, privileged helper, polkit action and CLI

**Files:**
- Create: `os/convert/{Cargo.toml,src/main.rs,src/bin/pikko-convert-helper.rs,src/ui_backend.rs}` (crate `pikko-convert`, workspace member).
- Create: `os/packaging/pikko-convert/{control.in,org.pikkoos.convert.policy,README}` (arch-specific package), `os/packaging/pikko-os/{control.in,README}` (arch-all metapackage); `os/docker/convert-tests/package-test.sh`.
- Test: `os/convert/tests/cli.rs`.

**Interfaces:**
- **Consumes:** Tasks 6-10, Task 1's stubs.
- **Produces:**
  - `/usr/libexec/pikko/pikko-convert-helper {apply|undo|status [--json]|remove-gnome}`: fixed subcommands only, **no root or path argument**, runs as root on the live system (`Target::Host`), refuses any other argument. `apply` runs `preflight`, takes a btrfs snapshot when `root_fstype == "btrfs"` (`btrfs subvolume snapshot -r / /.snapshots/pikko-pre-convert`; `Journal.snapshot`), then `Executor::apply(plan(Converted, …))`, sets `gnome_unused_since_unix`, and streams `Progress` as NDJSON lines to `/run/pikko/convert-progress` (0644, no secrets). Cargo feature `test-hooks` (never in a release build; a package test greps the shipped binary for the hook's name) makes env `PIKKO_CONVERT_OFFLINE=1` use `Target::Root("/")` so Docker tests can run the real helper without systemd.
  - `/usr/bin/pikko-convert`: no arguments starts the guided app (Task 13); `--undo` runs `pkexec /usr/libexec/pikko/pikko-convert-helper undo` (or the helper directly when already root, so `sudo pikko-convert --undo` works); `--status [--json]` prints `ConvertStatus { state: JournalState, can_undo: bool, removal_offer: Option<RemovalOffer>, snapshot: Option<String> }`.
  - Polkit action `org.pikkoos.convert` (`auth_admin_keep`, `org.freedesktop.policykit.exec.path` = the helper) so Ubuntu's own prompt asks for the password.
  - `ui_backend.rs`: `pub enum ConvertCall { Preflight, Start, Status, Undo, RemoveOldDesktop, Restart }` and `fn handle(&self, c: ConvertCall) -> Result<serde_json::Value, String>`; `Restart` calls logind `Reboot(true)`; nothing takes a path.
  - Package **`pikko-convert`** (`Architecture: any`, built per architecture with `cargo-deb`): ships the helper, the CLI, the polkit policy and `pikko-convert.desktop`; **no maintainer scripts**.
  - Package **`pikko-os`** (`Architecture: all`, a pure metapackage, `dpkg-deb`, **no files except a README and no maintainer scripts**): `Depends: pikko (= @VERSION@), pikko-convert (= @VERSION@), pikko-system (= @VERSION@), pikko-desktop (= @VERSION@), pikko-labwc, pikko-greeter, pikko-branding, pikko-apps, greetd, plymouth, snapper | btrfs-progs`; `Recommends: unattended-upgrades`. `@VERSION@` is filled from the release tag (R6; an arch-all package cannot use `${binary:Version}` for arch-specific dependencies). Installing it changes nothing about the running desktop.
- [ ] **Step 1: Failing tests:** `helper_rejects_unknown_subcommand_and_extra_args` (including any `--root` or path); `status_json_round_trips`; `undo_without_journal_says_nothing_to_undo`; `cli_undo_as_root_does_not_call_pkexec`; `release_helper_has_no_test_hooks`; Docker `package-test.sh` (build role):
  - `dpkg -I` shows `Architecture: all` for `pikko-os` and the build architecture for `pikko-convert`;
  - install `pikko-os` and `pikko-convert` with the stub dependencies into a clean `ubuntu:26.04`; assert `systemctl --root=/ is-enabled gdm.service` is unchanged and no file under the session directories moved (installing is inert);
  - no `/var/lib/dpkg/info/pikko-{os,convert}.{pre,post}{inst,rm}` exist;
  - `pkaction --action-id org.pikkoos.convert --verbose` shows the helper path;
  - purge removes package files and leaves `/var/lib/pikko/conversion.json` and `/home` hashes unchanged;
  - with `PIKKO_CONVERT_OFFLINE=1`, `helper apply` on the Task 10 image, then `pikko-convert --undo`, returns the pre-state.
- [ ] **Step 2:** Run `cargo test … -p pikko-convert` and `os/docker/os-run.sh --privileged os/docker/convert-tests/package-test.sh`. Expected: FAIL.
- [ ] **Step 3:** Implement. Build the `pikko-convert` deb with `cargo-deb` and the metapackage with `dpkg-deb`; Task 17's `build-debs.sh` wraps both.
- [ ] **Step 4:** Rerun. Expected: PASS and `PIKKO-OS PACKAGE TEST OK`; `shellcheck` clean.
- [ ] **Step 5: Commit** `os: pikko-convert and pikko-os packages, convert helper with polkit action, and CLI undo`.

### Task 12: `pikko-convert` UI bundle ("Make Pikko your desktop")

**Files:**
- Create: `desktop/apps/convert/ui/{index.tsx,screens/*.tsx}` plus Playwright tests `desktop/apps/convert/ui/tests/convert.spec.ts` and goldens.

**Interfaces:**
- **Consumes:** SP1 Task 8 (`desktop/ui` build, `tokens.css`, `bridge.ts` `call()`/`on()`), Task 11's `ConvertCall`. Generated types come from ts-rs on `ConvertCall` and `ConvertStatus` into `desktop/apps/convert/ui/src/gen/`.
- **Produces:** six screens, in spec 9.6.7 order: what changes and what stays (the 3.2 table in plain words, two columns); checks (each `Refusal::words()` shown with the fix, **Convert** disabled while any refusal exists); snapshot status ("A snapshot was taken" or "This computer has no snapshots, so undo uses the saved list of changes"); **Convert** (starts the helper; Ubuntu's own prompt asks for the password; the page never shows a password field); progress (reads `Progress` events); done with **Restart into Pikko**. A failure screen says what was undone.
- [ ] **Step 1: Failing Playwright tests** (mock bridge): `refusal_blocks_convert_and_shows_next_step`; `keyboard_only_walkthrough_reaches_restart`; `no_password_field_exists` (no `input[type=password]` anywhere in the DOM at any step); `failed_apply_shows_it_was_undone`; axe clean on all six; goldens `convert-changes`, `convert-checks`, `convert-progress`, `convert-done` at 1440×900.
- [ ] **Step 2:** Run `desktop/docker/ui-run.sh npx playwright test desktop/apps/convert`. Expected: FAIL.
- [ ] **Step 3:** Implement with the shared components; text goes in as text nodes only (the lint rule applies).
- [ ] **Step 4:** Rerun plus eslint. Expected: PASS. Goldens are queued for founder approval at Task 16.
- [ ] **Step 5: Commit** `desktop: Make Pikko your desktop screens`.

### Task 13: Wire convert into `pikko-app`; safe-desktop "Go back to the Ubuntu desktop"

**Files:**
- Modify: SP5's app host registration (a `convert` app entry whose backend is `pikko_convert::ui_backend`, permission list = `ConvertCall` only); `desktop/shell/src/bin/pikko-safe.rs` and its unit; `os/packaging/pikko-convert` (its `pikko-convert.desktop` entry, which also runs under GNOME).
- Test: `desktop/docker/session-tests/t_safe_back.sh`; the host's own permission test.

**Interfaces:**
- **Consumes:** SP5 M1 `pikko-app` host; SP1 Task 30 `pikko-safe`; Task 11's `pikko-convert --status --json`.
- **Produces:** `pikko-safe` shows a fourth button **Go back to the Ubuntu desktop** only when `ConvertStatus.can_undo` is true; it runs `pkexec` on the helper's `undo` (polkit prompt), never a shell string. The app host refuses any call outside `ConvertCall` from the convert bundle.
- [ ] **Step 1: Failing tests:** `t_safe_back.sh` (rig, a fixture `conversion.json` Applied): the button exists with that exact accessible name and activating it records `pkexec /usr/libexec/pikko/pikko-convert-helper undo`; without the journal the button is absent; host test `convert_bundle_cannot_call_other_namespaces`.
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh desktop/docker/session-tests/run.sh t_safe_back`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: go back to the Ubuntu desktop from the safe desktop and the convert app`.

### Task 14: Phased roll-out scripts and a shared apt-site builder

Integrates with `release.yml`; does not duplicate it.

**Files:**
- Create: `core/packaging/release/{phase-percent.sh,phase-percent-test.sh,phase-packages.sh,phase-packages-test.sh,build-apt-site.sh,build-apt-site-test.sh}`, `.github/workflows/phase.yml`.
- Modify: `.github/workflows/release.yml` (the "Build the signed apt repository" step calls `build-apt-site.sh`), `core/packaging/release/workflow-test.sh` (keeps its fail-closed checks; adds `phase.yml`).

**Interfaces:**
- **Produces:**
  - `phase-percent.sh AGE_HOURS [immediate]` prints 10, 25, 50 or 100 per R9 (`immediate` prints 100).
  - `phase-packages.sh PACKAGES_FILE PERCENT_TABLE` injects a `Phased-Update-Percentage: N` field into each stanza of an `apt-ftparchive` Packages file; `PERCENT_TABLE` lines are `<package> <version> <percent>`. (An override-file route is not relied on: injection after generation is deterministic and testable.)
  - `build-apt-site.sh SITE_DIR POOL_DIR PERCENT_TABLE` does what the current release step does (Packages for amd64 and arm64, phase injection, Release with `Origin: Pikko`, `Codename: stable`, signing from `PIKKO_APT_SIGNING_KEY`), so `release.yml` and `phase.yml` share it.
  - `phase.yml`: `schedule` daily 03:30 UTC plus `workflow_dispatch`; downloads the current and previous-two release debs (the same `gh release download` logic as `release.yml`'s pool step), computes each version's age from the release's `publishedAt` and a first notes line `Phasing: immediate`, rebuilds and deploys Pages. It never runs on pre-releases and never builds code.
  - **One Pages writer at a time.** `release.yml`'s deploy job and `phase.yml` both declare `concurrency: { group: pikko-pages, cancel-in-progress: false }`, so a daily rebuild never overlaps a release deploy. Before deploying, both verify the built site **fail closed**: `InRelease` verifies against the public key, every `Packages` stanza names a file present in the pool with the right sha256, and (for `phase.yml`) the newest full release's version is in the pool; otherwise nothing is deployed. `phase.yml` skips a release whose debs are not all attached yet.
- [ ] **Step 1: Failing tests** (shell, in the style of `check-tag-test.sh`): `phase_percent_boundaries` (0, 23, 24, 47, 48, 95, 96, 500 hours → 10,10,25,25,50,50,100,100); `immediate_notes_line_gives_100`; `injects_field_into_every_stanza_once`; `site_has_phased_field_and_signed_release` (using a throwaway test key in a temp `GNUPGHOME`); `workflow_test_still_fails_closed`; `workflow_test_pages_jobs_share_one_concurrency_group` (`workflow-test.sh` asserts the same group name in `release.yml` and `phase.yml`, with `cancel-in-progress: false`); `phase_refuses_unsigned_site_or_missing_latest_release`; and a Docker `apt_honours_phasing` test: serve the built site from a local `python3 -m http.server`, set `APT::Machine-ID`, and `apt-get -s upgrade` keeps the package back at a percentage that excludes this machine and installs it at 100.
- [ ] **Step 2:** Run each `*-test.sh` and `os/docker/os-run.sh core/packaging/release/apt-phasing-test.sh` (build role, apt only). Expected: FAIL.
- [ ] **Step 3:** Implement. **Ruling:** the field's presence in `apt-ftparchive` output is not assumed; the test proves apt reads our injected value, otherwise stop and report.
- [ ] **Step 4:** Rerun, plus `sh core/packaging/release/workflow-test.sh`. Expected: PASS; `shellcheck` clean.
- [ ] **Step 5: Commit** `release: phased roll-out through apt's Phased-Update-Percentage, shared site builder`. Do not push a tag.

### Task 15: The release publishes the whole package set

**Files:**
- Modify: `.github/workflows/release.yml` (the `build` job), `core/docker/package.Dockerfile` or a new `os/docker/release-package.Dockerfile`, `core/packaging/release/check-tag.sh` is **not** changed.
- Create: `os/docker/release-package-test.sh`.

**Interfaces:**
- **Consumes:** SP1 Task 15's `desktop/docker/package.Dockerfile`; the debs of SP2 (`pikko-labwc`), SP3 (`pikko-greeter`, `pikko-branding`), SP5 (`pikko-apps`) (see Cross-plan request 3); Tasks 11 and 17's `build-debs.sh` (`pikko-convert`, `pikko-os`, `pikko-system`, `pikko-live`, `pikko-os-image`).
- **Produces:** the `build` job (amd64 and arm64) now builds `pikko`, `pikko-desktop`, `pikko-labwc`, `pikko-greeter`, `pikko-branding`, `pikko-apps`, `pikko-convert`, `pikko-system`, `pikko-live`, `pikko-os` and `pikko-os-image` (eleven), all with `--deb-version` taken from the tag (R6), installs them in a clean `ubuntu:26.04` (native architecture per matrix leg), runs every package test, and uploads `deb-<arch>`. `pikko-os`, `pikko-branding` and `pikko-os-image` are `Architecture: all` and uploaded once; the rest are per-architecture. The pool step keeps this release plus the previous two for every package, as it does now for `pikko`. Release notes gain one sentence on `pikko-os`. SP1's ruling ("not in the apt pool") ends here.
- [ ] **Step 1: Failing test:** `release-package-test.sh` installs the converted-machine set (the first ten, without `pikko-os-image`) into a clean container, asserts all are installed with the **same** version and that `/etc/os-release` is byte-identical to Ubuntu's; a second case installs `pikko-os-image` too and asserts `ID=pikko`; `dpkg -I` `Architecture` is `all` for the three arch-all packages and the build architecture for the rest on both matrix legs; then asserts `apt-get -s install pikko=<prev> pikko-desktop=<prev> …` is satisfiable when the previous release's debs are in a local repo, and that `dpkg -L` of every package contains no path under `/home`.
- [ ] **Step 2:** Run it in Docker. Expected: FAIL.
- [ ] **Step 3:** Implement. Keep the fail-closed rules: nothing publishes unless every test job and both builds pass.
- [ ] **Step 4:** Rerun and `sh core/packaging/release/workflow-test.sh`. Expected: PASS.
- [ ] **Step 5: Commit** `release: build, test and publish every Pikko package at one version`.

### Task 16: M1 founder run (controller only, founder present)

- [ ] CI is green on the branch (core, desktop jobs, os jobs, Task 10's table test).
- [ ] Founder's UTM Ubuntu 26.04 **arm64** desktop VM, GNOME session. Show the exact `apt install ./…deb` command for the CI-artifact debs first. The founder runs it and types the sudo password. Nothing changes yet (installing `pikko-os` is inert): confirm GDM still shows.
- [ ] Open "Make Pikko your desktop". Walk the six screens. The founder presses **Convert** and types his own password in Ubuntu's prompt. Restart into Pikko: the Pikko greeter appears (needs SP3 M2), no Ubuntu session is listed, the founder signs in and runs first-run once.
- [ ] Check by eye: Wi-Fi, printers, files, Firefox and a GNOME app (Text Editor) still work; About says "Pikko OS 1.0 on Ubuntu 26.04 LTS"; GNOME first-run, the update notifier and GNOME Software do not appear in the Pikko session (SP1 Task 6's skip drop-ins); the boot splash and menu are Pikko's (SP3's `pikko-boot-theme`) and Ubuntu's again after undo.
- [ ] Undo three ways, restoring between each: the safe-desktop button (kill the shell three times), `sudo pikko-convert --undo` from a terminal, and the Settings button (when SP4 has landed; otherwise record "not yet"). Each ends on GDM with the Ubuntu session and Ubuntu's splash.
- [ ] Record the `pikko-mem` reading (reported, not gated). The founder approves or rejects the `convert-*` goldens.

---

## Milestone M2 · Live image and hardware check

### Task 17: Image package set, the SP6 packages and the ISO build

This task owns the packaging skeleton for every SP6 program, so nothing built in Tasks 19-45 is left out of the image or of apt (Task 48 describes the contents).

**Files:**
- Create: `os/image/{packages.list,floor-extra.list,build-iso.sh,trim-steps.list,grub-live.cfg,apt/{pikko-firefox-from-mozilla.pref,mozilla.sources}}`.
- Create: `os/packaging/{pikko-os-image,pikko-system,pikko-live}/{control.in,install.list,README}`, `os/packaging/pikko-os-image/os-release`, `os/packaging/build-debs.sh`.
- Create: `os/docker/image-tests/{run.sh,t_packages.sh,t_identity.sh,t_size.sh,t_trim.sh}`.

**Interfaces:**
- **Consumes:** Task 3's `RESULT.md` (`BUILD_TOOL`, `ISO_LAYOUT`, `SQUASHFS_COMP`, `KERNEL`, `CMDLINE`, `TRIM_SAVINGS`), Task 1 stubs, Task 9's `pikko-image-steps`, Task 11's `pikko-convert` and `pikko-os`.
- **Produces:**
  - `os/packaging/build-debs.sh [--arch amd64|arm64] OUTDIR` (build role, `PIKKO_VERSION` from the release tag, default `0.0.0~dev`): builds `pikko-convert`, `pikko-system`, `pikko-live` (per-architecture, `cargo-deb`), `pikko-os` and `pikko-os-image` (arch-all, `dpkg-deb`), all at one version (R6, R14). Each of `pikko-system` and `pikko-live` has an `install.list` (`<built path> <installed path> <mode>`); **every later task that creates a program, unit or data file for the image or for apt appends its lines** (Task 48).
  - `build-iso.sh (--stub-pikko | --local-debs DIR) --out DIR --version V [--trim-upto K]` (build role, `--privileged`) writes `DIR/pikko-os-V-amd64.iso` and `SHA256SUMS`. Order: (1) Task 3's recipe makes an **amd64** rootfs; (2) packages come from a flat local file repository made with `apt-ftparchive` and used as `deb [trusted=yes] file:///localdebs ./` **only during the build**, removed before squashing; (3) `pikko-image-steps apply --root <rootfs>` (Task 9; this is how the image shares the conversion step library); (4) the trim steps up to K; (5) squashfs and `xorriso`. `--stub-pikko` uses Task 1's stubs for the SP1-5 packages and the real SP6 debs from `build-debs.sh`. `--local-debs DIR` takes a flat directory of the real amd64 `.deb`s (the release workflow's `deb-amd64` artifact); **the apt site is never used at image-build time**, so Pages propagation cannot make the image stale.
  - `trim-steps.list`, the pre-agreed order to shrink an ISO that is over 2,000,000,000 bytes, each step named, applied in order up to K, with Task 3's measured saving recorded beside it: 1 `squashfs-tuning` (compressor and block size from `SQUASHFS_COMP`); 2 `exclude-docs-man-locales` (dpkg `path-exclude` for `/usr/share/doc`, man and info pages and locales the installer does not offer); 3 `kernel-generic-not-hwe` (the `NewerKernel` fix in the hardware check then says plainly it is not available from this image); 4 `drop-fwupd` (the Firmware row says it cannot be checked from the live system). **If the ISO is still over after step 4, the build fails with a message that the hosting choice (a split asset or another host) is the founder's, and the plan stops there.** CI uses the smallest K that fits and prints it in the release notes' image line.
  - `packages.list`: `pikko-os pikko-os-image pikko-system pikko-live casper linux-generic (or the HWE meta chosen in Task 3) shim-signed grub-efi-amd64-signed grub-pc-bin plymouth greetd calamares snapper btrfs-progs ntfs-3g cryptsetup efibootmgr mokutil smartmontools fwupd network-manager systemd-oomd systemd-zram-generator flatpak ubuntu-drivers-common unattended-upgrades pciutils avahi-utils libinput-tools` plus Firefox from Mozilla's repository. No GNOME, no indexer (`localsearch`, `tracker-miner-fs`), no on-device AI model. snapd is **not installed** and **not blocked**. `floor-extra.list` names the archive libraries the SP1-5 debs depend on (read from SP1 Task 15's `Depends` and the specs for SP2-5, for example `libwebkitgtk-6.0-4`, `labwc`, `libgtk4-layer-shell0`) so the floor build carries their weight.
  - Package `pikko-os-image` (arch-all): diverts `/usr/lib/os-release` so `/etc/os-release` reads `ID=pikko`, `ID_LIKE=ubuntu`, `NAME="Pikko OS"`, `UBUNTU_CODENAME` kept; ships `/etc/apt/preferences.d/pikko-firefox-from-mozilla` (Ubuntu's snap-shim `firefox` package pinned `-1`, Mozilla's origin pinned high; **no pin on snapd**, so SP7 can install it on the first Snap install), the Mozilla source and key, an unattended-upgrades origin drop-in for Mozilla (its exact `Origin` and `Codename` are read from the repository's `Release` file and recorded in a test), zram and oomd configuration, the Pikko apt site's source line and key as `core/packaging/apt` and `docs/design/2026-11-29-auto-updates.md` define them (so an installed system updates from the signed site), and `pikko-live-ready.service` (`ConditionKernelCommandLine=boot=casper`, prints `PIKKO LIVE READY` on `/dev/console` once `multi-user.target` is reached). The Mozilla repository URL, key fingerprint and pin priority are taken from Mozilla's Linux install page at implementation time; the fingerprint is pinned in the repo and the build verifies it.
- [ ] **Step 1: Failing tests:** `packages_exist_in_resolute` (`apt-cache policy` for every name in every `*.list` and `Depends` in `os/packaging/**`, inside `ubuntu:26.04` with universe on); `no_snapd_in_the_image` (`chroot` of the built rootfs has no `snapd` and `apt-get -s install firefox` pulls no snapd); `snapd_is_installable_on_demand` (`apt-get -s install snapd` in that chroot succeeds and removes nothing); `firefox_comes_from_mozilla_not_snap`; `os_release_has_pikko_identity` (`ID=pikko`, `ID_LIKE=ubuntu`, `UBUNTU_CODENAME` equals Ubuntu's); `converted_machine_os_release_is_untouched` (installing `pikko-os` without `pikko-os-image` leaves `/etc/os-release` byte-identical); `no_trusted_yes_in_final_rootfs`; `image_has_pikko_apt_source_with_signed_by`; `install_lists_match_built_files` (every `install.list` source exists after `build-debs.sh`, every binary the workspace builds for the image is listed) and `packages_have_no_maintainer_scripts_and_installing_changes_nothing` (Task 48); `no_ai_model_in_the_image` (no package name matching `llama|ollama|onnx|gguf|whisper`); `idle_services_are_lean` (no `gdm3`, `gnome-shell`, `snapd`, `cups-browsed` autostarting; list recorded); `trim_steps_apply_in_order_and_report_savings`; `iso_fits_github_asset_limit` (size < 2,000,000,000 bytes; here the **floor** build with the real archive set of `packages.list` plus `floor-extra.list`, the real SP6 debs and stubs for SP1-5 must be under **1,900,000,000** bytes, leaving 100 MB for Pikko's own SP1-5 debs; the real set is gated at 2,000,000,000 in CI by Task 18, so a size problem shows on day one, not at release).
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged os/docker/image-tests/run.sh` (build role only; it inspects the rootfs and the ISO and does not boot). Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (slow). Expected: `IMAGE TESTS OK`.
- [ ] **Step 5: Commit** `os: image package set, SP6 packages, Pikko identity package and ISO build`.

### Task 18: Image CI, signing and release attachment

**Files:**
- Create: `.github/workflows/image.yml`, `os/image/{sign.sh,sign-test.sh}`, `os/docker/image-tests/t_boot.sh`. `os/keys/pikko-image.pub` is committed after the founder's key chore (tests use a throwaway pair).
- Modify: `.github/workflows/release.yml` (a `publish-image` job), `core/packaging/release/workflow-test.sh`.

**Interfaces:**
- **Consumes:** Task 17, Task 1's `qemu.sh`.
- **Produces:**
  - `image.yml` on pull requests touching `os/image/**`: builds with `--stub-pikko`, runs `t_boot.sh` (UEFI + Secure Boot boot to `PIKKO LIVE READY` on serial), uploads nothing.
  - `sign.sh ISO_DIR`: writes `SHA256SUMS.minisig` with minisign from the secret `PIKKO_IMAGE_SIGNING_KEY` (never printed). The public key is `os/keys/pikko-image.pub` and is verified by `sign-test.sh` with a throwaway keypair.
  - `release.yml` job `publish-image` (`needs: [version, build, publish]`, runs only for full releases and only when the repository variable `PIKKO_IMAGE_PUBLISH` is `true`, which the founder sets after the identity check and the signing key chores): downloads the **`deb-amd64` artifact of this run's `build` job** (not the Pages site, so there is no propagation lag and no stale or unsigned site), runs `build-iso.sh --local-debs <dir> --out … --version <tag>` with the smallest `--trim-upto` that fits (fails if the ISO is still over 2,000,000,000 bytes after step 4 of Task 17's list), boots the result in QEMU to the greeter and takes a screenshot artifact, signs, and `gh release upload` attaches `pikko-os-<ver>-amd64.iso`, `SHA256SUMS`, `SHA256SUMS.minisig` to the release `publish` created (`needs: publish` is for that release, not for the debs). **Ruling:** an image failure doesn't block apt fixes, so `publish` does not need `publish-image`. The job runs on an amd64 runner.
- [ ] **Step 1: Failing tests:** `sign_test_detects_flipped_byte` (verify passes on the ISO, fails after one byte changes); `t_boot.sh` as above; `workflow_test_image_job_cannot_block_publish_but_needs_it` (`workflow-test.sh` asserts `publish-image` needs `build` and `publish`, `publish` does not need `publish-image`, the job downloads artifact `deb-amd64`, passes `--local-debs`, never fetches from the Pages site, and is gated on `vars.PIKKO_IMAGE_PUBLISH`).
- [ ] **Step 2:** Run `sh os/image/sign-test.sh`, `sh core/packaging/release/workflow-test.sh`, `os/docker/os-run.sh --privileged --both os/docker/image-tests/t_boot.sh` (the stub ISO boots to the `PIKKO LIVE READY` unit that `pikko-os-image` ships). Expected: FAIL.
- [ ] **Step 3:** Implement. Founder chores, mentioned in chat and not tickets: create the minisign key pair and store the secret as the repository secret.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `release: signed Pikko OS image attached to each release`.

### Task 19: Live session (Try mode)

Two parts, because Part A needs nothing but the stub ISO and Task 20's CLI, while Part B needs the real shell and greeter.

**Files:**
- Part A: `os/live/udev/90-pikko-live-no-automount.rules`, `os/live/pikko-live-no-swap.conf`, `os/docker/image-tests/t_live_untouched.sh`.
- Part B: `os/live/{pikko-live-note/(Cargo.toml,src/main.rs),greetd-live.toml,pikko-live-config.service,dconf/pikko.d/00-live,pikko-install.desktop}`, `os/docker/image-tests/t_live_note.sh`.
- Every file above is added to `os/packaging/pikko-live/install.list` by this task.

**Interfaces:**
- **Consumes:** Part A: Task 17's stub ISO, Task 20's `pikko-hwcheck` binary (CLI only), Task 1's Windows-like NTFS disk. Part B: SP1 session files and the dock's `pinned-apps` GSettings key, SP3's greetd (`greetd.service`, default config `/etc/greetd/config.toml`, Cross-plan request 4).
- **Produces:**
  - Part A, live medium rules: no automount of internal disks (udev `UDISKS_IGNORE`), swap partitions never activated, no `fsck` of foreign disks (udev rules and casper options recorded in Task 3's notes).
  - Part B: `pikko-live-config.service` (`ConditionKernelCommandLine=boot=casper`, `Before=greetd.service`) bind-mounts `/usr/share/pikko-live/greetd-live.toml` over `/etc/greetd/config.toml` (fixed argv), so greetd's `initial_session` signs in the live user straight into the Pikko session; the same image installed to disk is unchanged. `pikko-live-note`: native GTK4 + gtk4-layer-shell, top layer, top centre, text exactly "Trying Pikko OS. Nothing on this computer is touched." (R8), started by a live-only user unit. dconf default adds `pikko-install.desktop` to `pinned-apps`. The hardware check autostarts once on first live login (Task 21's wiring).
- [ ] **Step 1: Failing tests.**
  - Part A `t_live_untouched.sh` (`--both`): boots the **stub ISO** with a Windows-like NTFS disk attached, waits for `PIKKO LIVE READY`, runs `pikko-hwcheck --json` by hand over serial (this exercises the real disk probes: `lsblk`, `smartctl`, `ntfs` signatures), then asserts over serial `/proc/mounts` has no entry for the NTFS disk and `swapon --show` is empty, and after clean power-off the disk image's sha256 equals the pre-boot sha256. **Negative control in the same script:** a second boot with `PIKKO_TEST_MOUNT_DISK=1` (a test-only kernel argument that makes a test unit mount the disk read-write and touch a file) must make the same checks **fail**; if it does not, the script fails, so the guarantee is never "proven" by a test that cannot detect a violation. This is the accepted stub-level proof; Task 22 reruns it with the real session and the real UI-run hardware check.
  - Part B rig test `t_live_note.sh` (`rig-run.sh`): AT-SPI shows the exact note text; `pikko-install.desktop` is in the dock's pinned list. Until SP1 Tasks 6, 8, 13 are on the branch it prints a skip reason and exits 0.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/docker/image-tests/t_live_untouched.sh` and `t_live_note.sh`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (slow). Expected: PASS (Part B per the skip rule).
- [ ] **Step 5: Commit** `os: live session with the Try-mode note and an untouched-disk guarantee`.

### Task 20: Hardware check, core and probes

**Files:**
- Create: `os/hwcheck/{Cargo.toml,src/lib.rs,src/verdict.rs,src/probes.rs,src/tools.rs,src/main.rs}`, `os/hwcheck/tests/{verdict.rs,probes.rs,fixtures/}`.

**Interfaces:**
- **Produces:**
  - `pub enum Part { Cpu, Memory, Storage, Wifi, Bluetooth, Sound, Camera, Touchpad, Displays, Graphics, SleepWake, Fingerprint, NetworkPrinters, SecureBoot, FirmwareUpdates }` (exactly the list in spec 9.6.2).
  - `pub enum Verdict { Works, WorksAfterFix(Fix), WontWorkYet }`, `pub enum Fix { NvidiaDriver, NewerKernel }` (the only fixes the installer applies: `ubuntu-drivers install`, the HWE kernel from Task 3's `KERNEL`).
  - `pub struct PartResult { pub part: Part, pub verdict: Verdict, pub words: String }`
  - `pub trait Sys { fn read(&self, path: &str) -> Option<String>; fn run(&self, argv: &[&str]) -> Option<String>; }` (fixture implementation for tests).
  - `pub fn check(s: &dyn Sys) -> Vec<PartResult>`, one probe per `Part` using fixed argv (`lscpu`-free: `/proc/cpuinfo`, `/proc/meminfo`, `lsblk -J`, `smartctl -H -j`, `/sys/class/net/*/wireless`, `/sys/class/bluetooth`, `/proc/asound/cards`, `/sys/class/video4linux`, `libinput list-devices`, `/sys/class/drm`, `lspci -nn` for vendor `10de`, `mokutil --sb-state`, `fwupdmgr get-updates --json`, `avahi-browse -t -r _ipp._tcp` limited to 5 s). Fingerprint readers are matched against the libfprint udev id list shipped by the libfprint package (the implementer finds the path with `dpkg -L` in the image; the test fixture carries a copy). Sleep and wake runs **only on request** (`rtcwake -m mem -s 10`, fixed argv).
  - `pub fn results_text(r: &[PartResult]) -> String` (plain text for "Save results"); `main` prints JSON or text (binary `pikko-hwcheck`, shipped in `pikko-live`, line added to its `install.list`). **Results never leave the computer; there is no upload code and no network call in the crate** (a test greps the crate's dependency list for `reqwest`, `hyper`, `ureq`).
- [ ] **Step 1: Failing tests:** `eight_gb_boundary` (7.9 GB → memory WontWorkYet with words naming 8 GB; 8 GB works); `nvidia_gpu_is_works_after_fix`; `no_wifi_device_wont_work_yet_in_plain_words`; `secure_boot_off_is_reported_not_failed`; `every_part_has_a_result_even_when_probes_fail` (a `Sys` that returns `None` for everything gives 15 results, none panics, each "couldn't check"); `results_text_has_no_jargon_list_words`; `crate_has_no_network_dependency`.
- [ ] **Step 2:** Run `cargo test --manifest-path os/Cargo.toml -p pikko-hwcheck`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Rerun (macOS). Expected: PASS.
- [ ] **Step 5: Commit** `os: hardware check with plain-words verdicts`.

### Task 21: Hardware check UI and app wiring

**Files:**
- Create: `desktop/apps/hwcheck/ui/…`, tests `desktop/apps/hwcheck/ui/tests/hwcheck.spec.ts`; backend adapter `os/hwcheck/src/ui_backend.rs`.

**Interfaces:**
- **Consumes:** Task 20; SP1 Task 8 UI stack; SP5 M1 host for wiring.
- **Produces:** `pub enum HwCall { Run, RunSleepTest, SaveResults }` with `SaveResults` writing a text file chosen through the host's save token (no path from the page). A list of 15 rows with the three verdict styles, "Save results", "Test sleep and wake" (asks first), and the note "Results stay on this computer."
- [ ] **Step 1: Failing Playwright tests:** `all_fifteen_parts_render_with_verdict_words`; `save_results_sends_no_path` (the bridge call carries no `path`/`url` field); `keyboard_only_and_axe`; golden `hwcheck-list`.
- [ ] **Step 2:** Run `desktop/docker/ui-run.sh npx playwright test desktop/apps/hwcheck`. Expected: FAIL.
- [ ] **Step 3:** Implement; autostart in the live session (Task 19's user unit) once on first live login.
- [ ] **Step 4:** Rerun. Expected: PASS.
- [ ] **Step 5: Commit** `desktop: hardware check screen`.

### Task 22: M2 founder run (controller only, founder present)

- [ ] CI image job green; ISO under the size gate; signature verifies with `os/keys/pikko-image.pub`. The founder's trademark and identity check chore is done before any image is attached to a public release.
- [ ] Founder's Mac, UTM x86_64 **emulation** (slow; expect minutes to boot): boot the ISO under UEFI with Secure Boot. The greeter or live desktop appears with the Try-mode note and the dock "Install" item.
- [ ] The hardware check runs by itself; every part has a verdict; "Save results" writes a text file.
- [ ] Repeat on the founder's PC with a webcam (real hardware): Camera shows as works, the other rows match what he knows of the machine. If that PC is legacy-BIOS only, the live session still works and the installer says plainly it cannot install there yet (R2).
- [ ] Rerun `t_live_untouched.sh` against the real-set ISO, now with the real session up (Part A's stub-level proof becomes the full-stack proof).
- [ ] Attach the Windows-like NTFS disk made by `os/docker/make-windows-like-disk.sh` (Task 1): after the session, it was never mounted. Power off; its sha256 is unchanged.
- [ ] Record `pikko-mem` in the live session (reported only; live uses RAM for the medium). The founder approves or rejects the `hwcheck-list` golden and the live-note position.

---

## Milestone M3 · Installer

Crate `os/install` (`pikko-install`, library + CLI). Calamares job modules are thin shims that call it with fixed arguments (R1).

### Task 23: Install planner and plain-words refusals

**Files:**
- Create: `os/install/{Cargo.toml,src/lib.rs,src/plan.rs,src/refusal.rs}`, `os/install/tests/plan.rs`.

**Interfaces:**
- **Consumes:** Task 7's `PowerFacts` and `power_ok` (crate `pikko-os-core`; the shared power rule, R12).
- **Produces** (pure, macOS-testable):
  - `pub struct DiskFacts { pub id: String, pub name: String, pub size_mb: u64, pub table: Table /* Gpt|Mbr|None */, pub partitions: Vec<PartFacts>, pub free: Vec<FreeExtent> /* unallocated space: `FreeExtent { start_mb, size_mb }`, from `sfdisk -F` */, pub removable: bool, pub uefi_boot: bool /* the live system itself booted via UEFI */ }`; `pub struct PartFacts { pub node: String, pub start_mb: u64, pub size_mb: u64, pub kind: PartKind /* Esp|WindowsNtfs{used_mb}|WindowsRecovery|Linux{fs}|Other */, pub encrypted: Encrypted /* No|BitLocker|Luks */ }`.
  - `pub enum Mode { Beside { windows_node: String, linux_mb: u64 /* must fit in one existing free extent */ }, Replace { disk_id: String, typed_name: String }, Advanced }`.
  - `pub struct PartitionPlan { pub ops: Vec<DiskOp>, pub layout: Layout }` with `pub enum DiskOp { SavePtable, Create { role: Role, size_mb: Option<u64> }, Format { role: Role }, … }` (**Removed 30 Nov:** `ShrinkNtfs` and `ShrinkPartition`; no `DiskOp` can change an existing partition, and a test pins that), `pub enum Role { Esp, Boot, Root }`, and `Layout` = R3 (subvolume names as constants `SUBVOLS: [&str; 8]`, including `@snapd` and `@varsnap`).
  - `pub fn plan(mode: &Mode, disk: &DiskFacts) -> Result<PartitionPlan, Refusal>`; `pub const MIN_LINUX_MB: u64 = 40 * 1024;` (main design: 40 GB needed), `pub const BOOT_MB: u64 = 1024;`.
  - `pub enum Refusal { BitLocker, IntelRst, DiskErrors, WindowsHibernated, WindowsMarkedForCheck, NeedPower { percent: Option<u8> }, NotEnoughSpace { need_mb: u64, have_mb: u64 /* the largest existing free extent */ }, BiosBoot, NoUefiWindows, DiskNameMismatch, UnsupportedLayout(String) }` and `words()`. `plan` returns `BiosBoot` for **every** mode when `!uefi_boot` (R2: the live session works on BIOS, installing does not); `NoUefiWindows` is for a UEFI-booted computer whose Windows is on an MBR disk (Beside refused; Replace and Advanced allowed). `NeedPower` is produced by Task 24 from `power_ok`, not here. For Beside, `plan` uses only an existing free extent of at least `linux_mb` (and `MIN_LINUX_MB`); otherwise it returns `NotEnoughSpace`, whose `words()` give the plain steps to shrink C: in Windows (or to run the Pikko Windows assistant, Task 36) and say that Replace is available.
- [ ] **Step 1: Failing tests:** `beside_never_touches_esp_format_or_windows_boot_files` (no `Format { role: Esp }` when an ESP exists; ESP only reused); `beside_creates_only_in_existing_free_space_and_never_resizes` (replaces the removed `beside_shrinks_filesystem_before_partition_and_creates_after`; no op touches an existing partition; every `Create` lies inside a free extent); `not_enough_free_space_gives_shrink_steps_and_offers_replace` (`NotEnoughSpace`; the words mention Windows and the assistant, and Replace still plans); `replace_needs_exact_typed_name` (`DiskNameMismatch` for case or whitespace differences); `bitlocker_refuses_with_steps` (words mention suspending in Windows); `mbr_windows_is_not_offered_beside` (`NoUefiWindows`, R2, but Replace works on a UEFI boot); `bios_boot_refuses_every_mode_in_plain_words` (`BiosBoot`; the words say Try still works); `below_min_linux_refused`; `plan_is_deterministic`; `windows_recovery_partition_is_left_alone`.
- [ ] **Step 2-4:** `cargo test --manifest-path os/Cargo.toml -p pikko-install plan`: FAIL, implement, PASS (macOS).
- [ ] **Step 5: Commit** `os: installer planner with safe-order disk operations and refusals`.

### Task 24: Read-only checks

**Files:**
- Create: `os/install/src/checks.rs`, `os/install/tests/{checks.rs,fixtures/}`.

**Interfaces:**
- **Consumes:** Task 2's `RESULT.md` (`HIBERNATED_PROBE`, `MARKED_FOR_CHECK_RULE`), Task 23's `DiskFacts` and `Refusal`, Task 7's `PowerFacts` and `power_ok`.
- **Produces:** `pub fn probe_disks(r: &dyn Runner) -> io::Result<Vec<DiskFacts>>` (`lsblk -J -b`, `blkid -p`, `sfdisk -J`), `pub struct CheckContext { pub power: PowerFacts }`, `pub fn checks(d: &DiskFacts, r: &dyn Runner, ctx: &CheckContext) -> CheckReport { pub refusals: Vec<Refusal>, pub notes: Vec<String> }`. `probe_disks` fills `uefi_boot` from `/sys/firmware/efi`; `checks` reports `BiosBoot` first, and `NeedPower` from `!power_ok(&ctx.power)`. A volume "marked for check" is always `WindowsMarkedForCheck` (words per `MARKED_FOR_CHECK_RULE`: start Windows once); **Removed 30 Nov:** the exception for our own interrupted resize, because the installer never resizes. `probe_disks` also fills `DiskFacts.free` from `sfdisk -F` (read-only). Order is fixed and **every probe is read-only** (`smartctl -H -j`, `ntfsfix -n`, `ntfs-3g.probe --readwrite`, `blkid` for the `BitLocker` type, the `-FVE-FS-` OEM id check, `lspci -nn` class 0104 with vendor 8086 for RST). A `Runner` wrapper `ReadOnly` panics in tests if argv names a writing tool (`mkfs*`, `ntfsresize` in any form, `sfdisk` without `-J`/`-d`/`-F`).
- [ ] **Step 1: Failing tests:** `checks_never_write` (recorded argv all in the read-only set); `bitlocker_signature_fixture_detected` (a 512-byte fixture with the OEM id); `rst_fixture_detected`; `hibernated_ntfs_refused_with_start_windows_steps` (per `HIBERNATED_PROBE`); `smart_failing_stops_before_anything` (`DiskErrors`); `power_rule_is_the_shared_one` (charger or more than 50%); `no_battery_counts_as_power`; `bios_boot_reports_bios_boot_first`; `marked_for_check_is_always_refused_with_start_windows_steps` (replaces the removed own-resize exception); `free_extents_are_read_from_sfdisk_f`.
- [ ] **Step 2-4:** Run `cargo test … -p pikko-install checks`; plus Docker `os-run.sh os/install/tests/t_checks.sh` against `mkntfs` images. FAIL then PASS.
- [ ] **Step 5: Commit** `os: read-only installer checks`.

### Task 25: Stage engine, ESP journal, secrets and resume

**Files:**
- Create: `os/install/src/{stages.rs,journal.rs,progress.rs,secrets.rs}`, `os/install/tests/stages.rs`.

**Interfaces:**
- **Consumes:** Task 6's journal write discipline and `Runner`, Task 23's `Mode`, `DiskFacts` and `plan`.
- **Produces:**
  - `pub enum StageId { Checks, SavePtable, CreatePartitions, Format, MountTarget, CopySystem, Configure, Bootloader, Finish }` (exact order; **Removed 30 Nov:** `ResizeFs` and `ResizePartition`).
  - `pub struct Answers { pub locale: String, pub keyboard: String, pub timezone: String, pub hostname: String, pub login: String, pub full_name: String, pub picture: Option<String>, pub encrypt: bool }` (`deny_unknown_fields`; **no secrets**, R11).
  - `pub struct OriginalFacts { pub disk_id: String, pub disk_size_mb: u64, pub ptable_dump: String /* sfdisk -d as it was before any change */ }` (**Removed 30 Nov:** `ntfs_node`, `ntfs_used_mb`).
  - `pub struct InstallJournal { pub version: u32, pub plan_hash: String, pub mode: Mode, pub original: OriginalFacts, pub answers: Answers, pub done: Vec<StageId>, pub current: Option<(StageId, u64 /*units done*/)>, pub started_unix: u64 }` stored at `/EFI/pikko-install/journal.json` on the ESP (R2); mirrored to `/var/log/pikko-install/` on the target at `Finish`. **`plan_hash`** (R13) is the sha256 of the canonical JSON of `{version, mode, original, layout_version}`; it never includes current disk facts or answers.
  - `pub struct Secrets { account_password: Option<..>, luks_passphrase: Option<..> }` (zeroizing; `Debug` prints `Secrets(..)`; **no `Serialize`**), `pub enum SecretKind { AccountPassword, LuksPassphrase }`. Secrets arrive from the Calamares shim over stdin or an inherited descriptor and are never written anywhere (R11).
  - `pub trait Stage { fn id(&self) -> StageId; fn needs(&self, j: &InstallJournal) -> &'static [SecretKind]; fn run(&self, ctx: &mut Ctx, resume_from: u64) -> Result<(), StageError>; fn safe_point(&self) -> bool; }`, `pub struct Engine { stages: Vec<Box<dyn Stage>> }` with `fn run(&mut self, journal: &mut InstallJournal, p: &dyn Fn(Progress)) -> Result<(), StageError>` and `fn resume_detect(esps: &[PathBuf]) -> Option<InstallJournal>`. Before each stage the engine compares `needs()` with `ctx.secrets` and returns `Paused(NeedSecrets(kinds))` if any is missing.
  - `fn resume_verdict(j: &InstallJournal, now: &DiskFacts) -> Resume { Continue, Refuse(words) }`: (1) the disk is the same disk (id and size); (2) the plan recomputed from `j.original` and `j.mode` hashes to `j.plan_hash`; (3) the current table is consistent with the stages marked done (every existing Windows partition's start and size unchanged; no partition we did not plan); (4) the read-only checks are **not** re-run, except power and the medium.
  - `StageError::Paused(PauseReason)` with `pub enum PauseReason { PlugIn, PutStickBack, NeedSecrets(Vec<SecretKind>) }` (Task 29 emits the first two).
  - Fault injection (feature `fault-injection`): `PIKKO_INSTALL_KILL_AT=<StageId>[:<units>]` exits 137.
- [ ] **Step 1: Failing tests** (fake stages): `resume_skips_completed_stages`; `plan_hash_mismatch_refuses_resume` (a changed mode or edited original facts never resumes into a different layout); `resume_does_not_hash_current_disk_facts` (a disk that already carries our created partitions still resumes); `kill_at_each_stage_boundary_then_resume_completes`; `journal_written_before_stage_starts`; `no_secrets_in_install_journal` (greps the serialised journal and a run's logs for a known test password and passphrase); `resume_asks_for_secrets_and_never_stores_them` (fresh engine after a kill returns `Paused(NeedSecrets)` until secrets are supplied, then completes); `secrets_type_cannot_serialize` (compile-fail doctest); `answers_round_trip_without_secrets`; `paused_stage_resumes_from_units`.
- [ ] **Step 2-4:** `cargo test … -p pikko-install stages`: FAIL then PASS (macOS).
- [ ] **Step 5: Commit** `os: installer stage engine with an ESP progress journal, secrets handling and resume`.

### Task 26: Disk stages

**Files:**
- Create: `os/install/src/disk/{save_ptable.rs,create.rs,format.rs,mount.rs}`, `os/docker/install-tests/{run.sh,t_no_resize.sh,t_layout.sh,t_rollback.sh}`. (**Removed 30 Nov:** `resize.rs` and `t_resize.sh`; `t_no_resize.sh` replaces it.)

**Interfaces:**
- **Consumes:** Tasks 5, 23, 25; `os/docker/disk.sh`. (Task 2 is no longer consumed; its result is why there is no resize stage.)
- **Produces:** the stages `SavePtable` (`sfdisk -d` dump to the ESP next to the journal, plus a copy offered for another drive), `CreatePartitions` (adds our new partitions **only inside an existing free extent** with `sfdisk`; it never changes, moves or deletes an existing partition entry, and refuses (`NotEnoughSpace`) if the planned partitions do not fit; idempotent by observation, R13), `Format` (`mkfs.ext4` for `/boot`, `cryptsetup luksFormat --type luks2` when asked (passphrase from `Ctx.secrets` through a pipe, never argv, env or a file; asked again on Resume), `mkfs.btrfs` and the eight subvolumes of R3), `MountTarget` (fstab mount options from Task 5; mounts at the fixed `/target`, or at Calamares's `rootMountPoint` passed as `--target` for Advanced, R1 and Task 30; opens LUKS again on Resume). **Removed 30 Nov:** the `ResizeFs` and `ResizePartition` stages and every `ntfsresize` call; the installer never opens an NTFS volume for writing (Windows is shrunk inside Windows, Task 36). `pub fn rollback_to_windows(ctx) -> Result<(), StageError>`: delete our new partitions and restore the saved dump (only before the `Bootloader` stage). **Removed 30 Nov:** growing the NTFS back, because it was never shrunk by us.
- [ ] **Step 1: Failing tests** (`os-run.sh --privileged`, loop images, a Windows-like disk with ESP + NTFS + recovery and unallocated space after C:, made as Windows' own shrink leaves it; if Task 1's generator has no option for it, this task adds `--free-mb N`): `installer_never_runs_ntfsresize_or_edits_existing_entries` (recorded argv over a whole run has no `ntfsresize`; the existing partition entries and the NTFS image's sha256 are identical before and after); `create_refuses_when_free_space_is_not_enough` (`NotEnoughSpace`, table unchanged); `kill_during_create_partitions_then_resume_or_rollback` (power cut at the `CreatePartitions` stage: every Windows partition's sha256 is unchanged; resume completes by observation, and rollback restores the saved dump); `layout_has_r3_subvolumes_and_esp_unformatted` (the ESP's Windows files hash-equal before and after); `luks_passphrase_never_in_argv_or_journal`; `rollback_restores_table` (`t_rollback.sh`: fail at `CopySystem`, roll back, partition dump equals the saved one, the NTFS partition's sha256 unchanged). (**Removed 30 Nov:** `kill_mid_shrink_then_resume_or_refuse`, `resize_not_run_when_volume_already_at_target`.)
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged os/docker/install-tests/run.sh`. Expected: FAIL.
- [ ] **Step 3:** Implement. If `DISK_ASSEMBLY=guest` (Task 5), the same tests run through `disk.sh`'s guest mode (slow).
- [ ] **Step 4:** Rerun. Expected: `INSTALL DISK TESTS OK`.
- [ ] **Step 5: Commit** `os: disk stages that only use free space, Windows-intact tests and rollback`.

### Task 27: Copy and configure stages

**Files:**
- Create: `os/install/src/system/{copy.rs,configure.rs,account.rs}`, `os/docker/install-tests/t_configure.sh`.

**Interfaces:**
- **Consumes:** Task 17's image (`filesystem.squashfs`; the stub ISO's is enough), Task 25's `Answers` and `Secrets`, Task 26's mounted target. Calamares's `users` module is a view only (R11): the account password comes in memory from the Calamares shim over stdin, never as a file.
- **Produces:** `CopySystem` (`unsquashfs -d` into the target, progress in MB so resume can restart a partial copy from a clean file list), `Configure`: fstab and crypttab by UUID, hostname, locale, keyboard and time zone, the account (`account.rs`: `chroot <target> useradd …`, then `chpasswd` with `login:password` on **stdin**, never argv, env or a file; it is Pikko's code, not a Calamares job), AccountsService icon from the chosen picture, copy of the live session's NetworkManager connections with mode `0600`, `snapper -c root create-config /` (R4), `update-initramfs`, and `/etc/pikko/first-run` pending marker for SP3's per-user first-run, and, on a btrfs install with the R3 layout, the marker `/var/lib/pikko/snapup/enabled` (Task 39's `Safety`). Wi-Fi passwords are copied only as NetworkManager already stores them (root-owned files), never read into the process.
- [ ] **Step 1: Failing tests:** `copy_interrupted_at_half_then_resume_has_identical_tree` (tree hash equals a clean copy); `fstab_uses_uuids_and_r3_options`; `no_password_text_anywhere_in_target_or_logs` (grep a known test password over the target tree and logs after a run with a throwaway hash and password); `network_connections_keep_mode_0600`; `snapper_root_config_exists_after_configure`; `password_reaches_chpasswd_only_on_stdin` (recorded argv, environment and open files contain no password); `account_is_created_by_pikko_not_calamares`; `configure_after_resume_with_new_password_succeeds`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged os/docker/install-tests/t_configure.sh`. Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: copy and configure stages with resumable copy`.

### Task 28: Bootloader stage and `pikko-bootctl`

**Files:**
- Create: `os/install/src/boot/{grub.rs,efi.rs}`, `os/bootctl/{Cargo.toml,src/main.rs}`, `os/packaging/pikko-os/org.pikkoos.bootctl.policy`, `os/docker/install-tests/t_boot.sh`.

**Interfaces:**
- **Consumes:** Task 3 (`ISO_LAYOUT`), Task 5 (`GRUBENV`, `ROOT_FLAGS`), Tasks 23 and 25.
- **Produces:**
  - Stage `Bootloader` (UEFI only, R2; there is no `grub-pc` path and no BIOS-boot partition): `grub-install --target=x86_64-efi` with the signed shim and GRUB copied to `/EFI/pikko/` on the ESP, a new NVRAM entry via `efibootmgr --create` placed **first in BootOrder but never deleting or renaming any existing entry**, a GRUB menu with Pikko OS, the explicit Windows entry (`chainloader /EFI/Microsoft/Boot/bootmgfw.efi` found on the ESP, no `os-prober` run), "Pikko recovery" (Task 45) and the fallback; and `pikko-install verify-boot` which asserts `/EFI/Microsoft/Boot/bootmgfw.efi` and the Windows NVRAM entry still exist.
  - `pikko-bootctl restart-into-windows` (UEFI `efibootmgr --bootnext <Windows entry>`; `grub-reboot` fallback), run through polkit action `org.pikkoos.bootctl`; `pikko-bootctl status --json`. Fixed subcommands only. Settings (SP4) calls it for "restart into Windows".
- [ ] **Step 1: Failing tests:** `windows_boot_manager_never_removed` (before/after `efibootmgr -v` of the QEMU OVMF vars and the ESP file list; every previous entry still present, only additions); `restart_into_windows_sets_bootnext_once` (`bootctl status` shows `next=windows`, cleared after one boot in QEMU with a stub `bootmgfw.efi` that prints `WINDOWS STUB BOOTED`); `menu_lists_pikko_windows_recovery`; `bootctl_rejects_unknown_subcommands`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/docker/install-tests/t_boot.sh` (QEMU, slow). Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: bootloader stage that never removes Windows, and restart-into-Windows`.

### Task 29: Installer hard cases

**Files:**
- Create: `os/install/src/guard/{power.rs,inhibit.rs,medium.rs,failure.rs}`, `os/docker/install-tests/t_hard.sh`.

**Interfaces:**
- **Consumes:** Tasks 3 (`STICK_PULL`), 7 (`power_ok`), 25, 26.
- **Produces:** `PowerWatch` (reads `/sys/class/power_supply` through Task 7's `power_facts_from`; at the next `safe_point()` returns `Paused(PlugIn)` when `!power_ok`, that is on a real battery, unplugged, at 50% or less; **a machine with no battery never pauses**, R12), `Inhibit` (logind `Inhibit("sleep:idle:handle-lid-switch", …, "block")` held for the whole run), `MediumWatch` (the live medium's block device; returns `Paused(PutStickBack)`; per `STICK_PULL`, the installer copies `filesystem.squashfs` into tmpfs first when free RAM allows, else relies on "reattach"), `failure_report()` (rolls back with Task 26's function where allowed, then saves the log to the ESP and offers "Save log" to any writable drive; **ruling:** the live USB is read-only, so "saves a log to the USB stick" means the ESP plus a user-picked drive).
- [ ] **Step 1: Failing tests:** `unplugged_below_50_pauses_at_next_safe_point` (dbusmock UPower plus fake sysfs); `no_battery_never_pauses`; `inhibit_blocks_sleep_idle_and_lid` (dbusmock logind records the `what` string); `stick_removed_pauses_and_resume_skips_done_stages` (QEMU `qemu_usb_remove`, then re-boot the ISO and resume from the ESP journal); `failure_before_bootloader_rolls_back_and_saves_log`; `no_completed_stage_runs_twice` (journal-based; replaces the removed `no_resize_runs_twice`).
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/docker/install-tests/t_hard.sh`. Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: installer hard cases (power, sleep, stick, failure)`.

### Task 30: Calamares wiring, Pikko branding and the plain-words screens

**Files:**
- Create: `os/calamares/{settings.conf,branding/pikko/{branding.desc,show.qml,stylesheet.qss,palette.toml},modules/{pikko-preflight,pikko-choices,pikko-progress,pikko-job}/…,copy/screens.toml}`, `os/calamares/tests/{t_screens.sh,lint-copy.py}`.

**Interfaces:**
- **Consumes:** Task 4's `RESULT.md` (P2, P3, P4, P4b, P5), Tasks 23-29. Colours come from `palette.toml`, first copied from the prototype boards and replaced by a generated copy of `desktop/ui/src/lib/tokens.css` once SP1 Task 8 is on the branch.
- **Produces:** the sequence: welcome, `pikko-preflight` (runs `pikko-install check --json`; one screen per `Refusal` id with title, body and a primary action), language, keyboard, time zone, users (the Calamares `users` module as a **view only**: native Qt password fields, account name, picture, password; Wi-Fi uses the shell's native prompt in the live session; on Resume it is shown again, pre-filled from the journal's `answers`, and the password is asked again, R11), `pikko-choices` (Try / Install beside with a slider limited to the free space already on the disk, shown in plain words; when there is not enough, the `not_enough_space` screen with the plain steps to shrink in Windows or run the assistant, and Replace offered / Replace with typed disk name / Advanced), `pikko-progress` (stages in plain words, **Resume** when `resume_detect` finds a journal), finish ("Restart into Pikko OS. Remove the USB stick when the screen goes dark."). Job shims run `pikko-install stage <id>` with fixed argv and hand secrets over on stdin (never a file or argv); **`exec` contains no `users` job**. Advanced uses Calamares's `partition` and `mount` modules (R1) and says so; our disk stages are skipped and `MountTarget` adopts the `rootMountPoint` passed as `--target` (P4b). On a legacy-BIOS boot `pikko-preflight` shows the `bios_boot` screen, the install choices are disabled and Try stays available. `copy/screens.toml` holds the exact words for the screens: on battery, BitLocker, Intel RST, disk errors, stick pulled out, generic failure, Windows hibernated, not enough free space (`not_enough_space`), legacy BIOS (`bios_boot`).
- [ ] **Step 1: Failing tests:** `every_hard_case_has_its_own_screen` (each id in `screens.toml` has `title`, `body`, `action`); `copy_has_no_jargon` (`lint-copy.py`: none of `GPT ESP LUKS subvolume initramfs grub fsck` in any value); `replace_is_disabled_until_exact_name_typed` (rig, AT-SPI); `beside_without_room_shows_shrink_steps_and_offers_replace` (rig; the slider never exceeds the free space); `password_fields_are_native_qt` (no web view exists in the installer); `exec_sequence_has_no_users_job`; `palette_matches_tokens` (skips with a printed reason until `tokens.css` exists); golden `installer-beside` and `installer-battery` (queued for founder approval; they skip with a printed reason until SP1 Task 8 tokens exist).
- [ ] **Step 2:** Run `desktop/docker/rig-run.sh os/calamares/tests/t_screens.sh`. Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: Calamares branding, screens and job shims for pikko-install`.

### Task 30A: `pikko-install` CLI and packaging

Added 3 Dec: no task built the program that Task 30's shims call (Task 30 concern 1, Task 31 NEEDS_CONTEXT). The contract below is the one the callers already use (`os/calamares/modules/pikko-job/main.py`, `pikko-preflight/prep.py`, the stub in `os/calamares/tests/t_screens.sh`) plus what Task 31 drives.

**Files:**
- Create: `os/install/src/cli/{mod.rs,args.rs,payload.rs,run.rs}` (logic, testable on macOS), `os/install/src/bin/pikko-install.rs` (thin `main`), `os/install/tests/cli.rs`, `os/docker/install-tests/t_cli.sh`, `os/calamares/tests/t_contract.py`.
- Modify: `os/install/Cargo.toml` (`[[bin]] pikko-install`, no required feature), `os/packaging/pikko-live/install.list` (`target/release/pikko-install usr/bin/pikko-install 755`; the installer belongs to `pikko-live`, Task 48), `os/calamares/modules/pikko-job/main.py` (exit 22) and `os/calamares/copy/screens.toml` (`needs_secrets`, `refused` and `unfinished_install` screens), `os/calamares/modules/pikko-preflight/prep.py` (`UnfinishedInstall`), `os/docker/install-tests/run.sh`.

**Interfaces:**
- **Consumes:** Task 23 (`plan`, `Refusal::words`), Task 24 (`probe_disks`, `checks`, `ReadOnly`), Task 25 (`Engine`, journal, `Secrets`, `resume_detect`, `resume_verdict`), Tasks 26-29 (the stages, guards, `failure_report`, `verify_boot`), Task 30 (the callers).
- **Produces:** `/usr/bin/pikko-install`, fixed argv only, run as root by the Calamares launcher and job. Nothing is read from the environment in a package build (test builds with feature `fault-injection` read `PIKKO_INSTALL_TEST_ROOT`, `PIKKO_INSTALL_TEST_SETTLE` and `PIKKO_INSTALL_KILL_AT`).
  - `pikko-install check --json`: read-only. Prints one JSON object and exits 0: `{"refusals": [Refusal], "disk": DiskFacts | null, "resume": null | {"done": [StageId], "answers": Answers}, "notes": [String]}`. `refusals` are serde's external tagging of `Refusal` (Task 23): the `checks()` refusals of the chosen disk (through `ReadOnly`, the P25 probes only) plus the planner's `NotEnoughSpace` or `NoUefiWindows` for Install beside, plus `UnfinishedInstall { leftover_mb, replace_started }` when an unfinished journal cannot carry on (`resume_verdict` says Refuse) and partitions that attempt made are still on the disk (soft: Beside is off, Replace stays; the words say how to remove them in Windows' Disk Management or to choose Replace). When it left nothing, a note says it is set aside when a new install starts; an unfinished install is never a silent dead end. The chosen disk is the largest non-removable whole disk that is not the live medium, a disk with Windows first. Exit 1 (no output) when the probe itself fails. The only other action is a read-only mount of that disk's ESP to read an unfinished journal (any unfinished journal on that disk's own ESP counts, whatever disk name it recorded: kernel names change between boots, so a journal's disk is the disk whose ESP holds it, checked by `resume_verdict`'s size and table rules, and the names are translated).
  - `pikko-install stage <StageId> [--target DIR]`: runs exactly one stage of the Task 25 engine, in the fixed order (`Checks`, `SavePtable`, `CreatePartitions`, `Format`, `MountTarget`, `CopySystem`, `Configure`, `Bootloader`, `Finish`), with the journal on the ESP and resume by units. `--target` only with `MountTarget` in Advanced, absolute and a mount point in `/proc/self/mountinfo`. Stdin: one JSON document, unknown keys refused: `{"mode": "beside"|"replace"|"advanced", "linux_mb": N, "disk_id": S, "typed_name": S, "answers": Answers, "secrets": {"account_password"?: S, "luks_passphrase"?: S}}`. Secrets are held in `Secrets` (zeroized) and the stdin buffer is wiped; no secret is ever in argv, the environment, the journal, stdout or a log. `Checks` with no journal is the only way to start: the disk must be the chosen disk of `check`, the checks must pass and `plan(mode, facts)` must accept (Beside: the disk's Windows partition and `linux_mb`; Replace: the exact typed name); then the journal is written. Every later stage needs the journal; the payload's mode and disk must match it and `resume_verdict` must say `Continue`. A journal is only ever this request's if it is on the request's disk's own ESP (or, kept in /run this boot, names that disk). A found ESP is mounted read-only (FAT's dirty flag untouched) until the request has passed every check; only then is it made writable. At `Checks`, an earlier journal that will not carry on (finished, other choices, or refused by `resume_verdict`) is set aside (renamed, never deleted) only after the new request passed the checks and the plan, and only on the chosen disk; for Install beside only when nothing that attempt made is still on the disk: a partition is the attempt's only if it is not in the table the attempt saved (by start and size) and either carries Pikko's own partition name or lies in the free space the attempt was planned into and is not a Windows or start-up kind (a recovery partition a Windows update adds never blocks). An unfinished journal at the new journal's place that was not checked this way stops the install; there is no silent set-aside (R13 is not bent: nothing is resumed). The failure log is written next to the journal (in `/run/pikko-install` until the install has an ESP, then moved onto the ESP with the journal). Exit codes: `0` done (or already done), `20` paused for the charger (`PlugIn`, also `NeedPower` at `Checks`), `21` paused for the stick (`PutStickBack`), `22` needs secrets (`NeedSecrets`), `2` bad argv or stdin, `3` refused in plain words (a check, the planner, or a resume that may not carry on), `1` failed (Task 29's `failure_report` rolls back where allowed and saves the log on the ESP). Stdout: one JSON line `{"stage", "result": "done"|"skipped"|"paused"|"refused"|"failed", "refusal"?, "words"?}`.
  - `pikko-install verify-boot`: Task 28's `verify_boot` on the install's ESP (`/target/boot/efi`, else `/boot/efi`); exit 0 when Windows' loader and its firmware entry are both still there, else 1 with words.
  - `pikko-install resume`: read-only. Prints `null` (exit 1) when no unfinished install is on the chosen disk's ESP, else `{"done", "answers", "mode", "disk_id", "verdict": "continue"|"refuse", "words"?}` (exit 0 to carry on, 3 when it may not).
  - pikko-job reads the CLI's JSON line (plain words and a refusal id; never a secret) and maps 20, 21 and 22 to the `on_battery`, `stick_removed` and `needs_secrets` screens; 3 (refused, nothing changed) to the refusal's own screen title (or `refused`) with the CLI's own words; 1 and anything else to `generic_failure` with the CLI's words, which say whether the drive was put back (the generic body itself claims nothing).
- [ ] **Step 1: Failing tests:** `os/install/tests/cli.rs`: `argv_is_fixed_and_unknown_words_are_refused`, `target_only_for_mount_target`, `payload_refuses_unknown_keys_and_argv_secrets`, `exit_codes_match_the_job`, `password_never_in_output_and_buffer_wiped`, `chosen_disk_skips_the_stick_and_removable`, `payload_must_match_the_journal`, `binary_usage_errors_exit_2` (the real binary), `old_attempt_leftovers_are_only_partitions_it_made`, `finish_mirrors_the_finished_journal_into_the_target`; `t_cli.sh` (Docker, `--privileged`, loop files only): `check_json_reports_refusals_on_mkntfs_images`, `check_never_writes` (image sha256 unchanged), `stages_in_order_on_a_loop_disk`, `stage_without_password_exits_22_then_completes`, `kill_then_resume_skips_done_stages`, `password_not_in_journal_esp_or_logs` (stdout and stderr included), `refusal_shows_the_planners_own_words`, `refused_replace_leaves_an_unfinished_beside_byte_identical`, `refused_request_never_sets_the_dirty_flag`, `unfinished_install_is_never_a_silent_dead_end`; `t_unit.py`: `exit_3_shows_the_planners_own_words`; `t_contract.py`: the exact `payload_for` and `argv_for` of pikko-job against the real binary, `exit_22_shows_needs_secrets` and `a_refusal_shows_the_clis_own_words`.
- [ ] **Step 2:** `cargo test --manifest-path os/Cargo.toml -p pikko-install --test cli` and `os/docker/os-run.sh --privileged os/docker/install-tests/run.sh t_cli`. Expected: FAIL.
- [ ] **Step 3:** Implement; add the `install.list` line; check `build-debs.sh` builds it and `install_lists_match_built_files` sees it.
- [ ] **Step 4:** Rerun. Expected: PASS and `INSTALL DISK TESTS OK`.
- [ ] **Step 5: Commit** `os: pikko-install command-line program for the installer shims, packaged in pikko-live`.

### Task 31: Installer end to end (QEMU) and the Windows-like disk

Slow: run nightly and on tags, not every push.

**Files:**
- Create: `os/docker/install-tests/t_e2e.sh`; the disk generator `os/docker/make-windows-like-disk.sh` already exists from Task 1.

**Interfaces:**
- **Consumes:** Tasks 17, 26-30; test-module driving from Task 4's P5.
- **Produces:** `INSTALLER E2E OK` after: clean Install beside into free space that is already there (the Windows-like disk is built as Windows' own shrink leaves it; create partitions, copy, bootloader; reboot; GRUB lists Pikko and Windows; Pikko reaches the greeter or serial marker; stub Windows boots from the menu); and power cuts (`qemu_hard_kill`) at three points (during partition creation, at half of the copy, just before the bootloader), each followed by booting the ISO again and **Resume** to the same final state. On every Resume the test supplies the account password again through the test hook (stdin), and after each run greps the ESP, the journal, the target and the logs for the test password (R11). A **legacy-BIOS** boot of the same ISO reaches `PIKKO LIVE READY`, `pikko-install check --json` reports `BiosBoot`, and no install mode runs (R2). A disk with **no** free space: Install beside shows the shrink-in-Windows steps and offers Replace, and the disk image's sha256 is unchanged.
- [ ] **Step 1: Failing test:** `t_e2e.sh` asserts the above plus `no_free_space_changes_nothing_and_offers_replace`, `windows_files_hash_unchanged_after_every_run`, `esp_windows_entries_present_after_every_run`, `resume_after_power_cut_asks_password_again_and_stores_nothing` and `bios_live_boot_refuses_install_in_plain_words`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/docker/install-tests/t_e2e.sh`. Expected: FAIL.
- [ ] **Step 3-4:** Fix what it finds; rerun. Expected: `INSTALLER E2E OK`.
- [ ] **Step 5: Commit** `os: installer end-to-end test with power cuts at three stages`.

### Task 32: M3 founder run (controller only, founder present)

- [ ] CI nightly e2e green. UTM x86_64 emulation (slow). Attach the Windows-like disk and the ISO.
- [ ] Walk the installer: preflight, choices. Try the "Replace" box: it stays disabled until the founder types the exact disk name. Choose Install beside with the slider (the Windows-like disk already has the free space). The founder types the account password himself.
- [ ] Cut the power (UTM force stop) during the copy. Boot the ISO again: **Resume** appears; finish.
- [ ] Restart: the menu shows Pikko and the Windows stub; choose each. Check first-run starts once for the new account.
- [ ] Try the hard-case screens through the test hooks (battery low, stick pulled in the UTM settings). The founder approves or rejects the installer goldens.
- [ ] Repeat **Install beside** on the founder's spare Windows PC (real Windows, UEFI/GPT). He backs up what he cares about first and first makes room with the Pikko Windows assistant (Task 36, made on Windows with Windows' own tool; if the assistant is not ready, with Disk Management's Shrink Volume), agrees to the exact slider size before anything runs, and sees Install beside refuse with plain steps if he skips the shrink; he types his passwords and the typed disk name himself. Boot Windows and Pikko from the menu, then "Restart into Windows" once and back.

---

## Milestone M4 · Windows

Workspace `windows/` (`pikko-win-core`, platform-neutral, macOS-testable; `pikko-win-app`, Windows-only) and shared crates `os/migrate` and `os/usbtool`.

### Task 33: Migration bundle and program mapping

**Files:**
- Create: `os/migrate/{Cargo.toml,src/lib.rs,src/manifest.rs,src/programs.rs,data/programs.toml}`, `os/migrate/tests/*`.

**Interfaces:**
- **Produces:**
  - `pub struct Manifest { pub version: u32, pub created_unix: u64, pub windows_user: String, pub items: Vec<Item>, pub programs: Vec<Program> }`, `pub enum Item { Folder { kind: FolderKind, rel: String, bytes: u64, files: u64 }, Bookmarks { browser: Browser, rel: String }, Wallpaper { rel: String }, Fonts { rel: String }, WifiProfile { name: String, has_password: bool, rel: String }, Printer { name: String } }`; `pub enum FolderKind { Documents, Desktop, Pictures, Music, Videos, Downloads }`; `Manifest::load/save` (versioned; unknown version refused).
  - `pub struct Program { pub name: String, pub publisher: Option<String> }`, `pub enum Mapping { BuiltIn(String), Flatpak { id: String, name: String }, Web { url_name: String }, KeepWindows { reason: String } }`, `pub fn map_programs(p: &[Program]) -> Vec<(Program, Mapping)>` from `data/programs.toml` (the implementer verifies every Flatpak id on Flathub; e.g. Microsoft Office maps to `Flatpak` OnlyOffice Desktop Editors **and** a `Web` entry for Office for the web (free Microsoft account), so both open the person's documents; "no Linux version: keep Windows beside it" for programs with none).
  - `pub fn is_forbidden(rel: &str) -> bool`: true for browser password stores (`Login Data`, `logins.json`, `key4.db`, `Web Data`, the Windows Credential vault paths).
- [ ] **Step 1: Failing tests:** `bundle_never_contains_browser_password_stores`; `wifi_password_only_when_ticked` (`has_password` false by default and no key material in the manifest or files); `unknown_manifest_version_refused`; `unmapped_program_is_listed_not_dropped`; `mapping_table_has_no_empty_ids`; `manifest_round_trip`.
- [ ] **Step 2-4:** `cargo test --manifest-path os/Cargo.toml -p pikko-migrate`: FAIL, implement, PASS (macOS).
- [ ] **Step 5: Commit** `os: migration bundle format and program mapping`.

### Task 34: Windows PC checks and guided actions

**Files:**
- Create: `windows/Cargo.toml`, `windows/core/{Cargo.toml,src/lib.rs,src/checks.rs,src/actions.rs}`, `windows/core/tests/*`.

**Interfaces:**
- **Produces:**
  - `pub trait WinProbe { fn cpu_is_64bit(&self) -> bool; fn ram_mb(&self) -> u64; fn free_gb(&self) -> u64; fn secure_boot(&self) -> Option<bool>; fn bitlocker(&self) -> BitLocker /* Off|On|Suspended */; fn disk_mode(&self) -> DiskMode /* Ahci|IntelRst|Unknown */; fn fast_startup(&self) -> bool; fn hibernation(&self) -> bool; fn uefi(&self) -> bool; fn unallocated_mb(&self) -> u64 /* free space already on the system disk */; fn shrink_range_mb(&self) -> (u64, u64) /* (smallest, current) size Windows reports for C: */; }` and `pub fn pc_report(p: &dyn WinProbe) -> Vec<WinCheck>` with rules from main design 8.3 (64-bit, 8 GB, **40 GB** that can be made free, that is `unallocated_mb` plus what Windows says C: can shrink by, Secure Boot, BitLocker, RST, Fast Startup and hibernation).
  - `pub enum ActionId { SuspendBitLocker, DisableFastStartup, DisableHibernation, SafeBootOn, SafeBootOff }`, `pub fn argv(a: ActionId) -> &'static [&'static str]` a fixed table (`manage-bde -protectors -disable C: -RebootCount 2`, `powercfg /hibernate off` (covers both Fast Startup and hibernation), `bcdedit /set {current} safeboot minimal`, `bcdedit /deletevalue {current} safeboot`), each only runnable after an explicit confirmation token from the UI. RST guidance is text steps plus the two safe-boot actions.
  - **Make room (30 Nov decision; the installer never resizes NTFS):** `pub trait Shrinker { fn supported_range_mb(&self) -> Result<(u64, u64), ShrinkError>; fn resize_system_volume_mb(&self, new_mb: u64) -> Result<(), ShrinkError>; }` and `pub fn shrink_plan(p: &dyn WinProbe, want_free_mb: u64) -> Result<ShrinkPlan, ShrinkRefusal>`. The Windows backend calls the Storage Management API (`MSFT_Partition` `GetSupportedSize` and `Resize`, the engine behind `Resize-Partition`) on the system volume only, so Windows' own checks decide how small C: can get; no shell command is built and no user text reaches it (the amount is a number). Rules: BitLocker On refuses with the suspend steps; the new size is never below the smallest size Windows reports plus a 10 GB margin (my call); the plan keeps the largest free extent at least `MIN_LINUX_MB` or refuses with plain steps (free space on C:, Disk Cleanup, turning off hibernation, then try again) and says Replace is available; it runs only with a confirmation token and after the backup step is acknowledged or skipped with "I understand"; afterwards it re-reads `unallocated_mb` and reports the result in plain words.
- [ ] **Step 1: Failing tests:** `forty_gb_boundary`; `bitlocker_on_blocks_with_suspend_steps`; `rst_blocks_with_ahci_steps_and_safeboot_actions`; `actions_are_a_fixed_table_with_no_user_text` (no format placeholders; argv has no value that came from outside); `action_needs_confirmation_token`; `backup_skip_needs_i_understand`; `shrink_never_below_windows_reported_minimum`; `shrink_refused_when_bitlocker_on`; `shrink_needs_confirmation_token_and_backup_ack`; `shrink_amount_is_a_number_and_goes_through_the_storage_api_not_a_shell` (a fake `Shrinker` records only the two calls); `shrink_not_enough_gives_plain_steps_and_offers_replace`; `shrink_reports_unallocated_after`.
- [ ] **Step 2-4:** `cargo test --manifest-path windows/Cargo.toml -p pikko-win-core` (macOS). FAIL then PASS.
- [ ] **Step 5: Commit** `windows: PC checks, fixed guided actions and the make-room shrink`.

### Task 35: Make-USB tool (Linux CLI and Windows backend)

**Files:**
- Create: `os/usbtool/{Cargo.toml,src/lib.rs,src/verify.rs,src/devices.rs,src/write.rs,src/key.rs,src/main.rs}`, tests, `os/docker/usb-tests/t_write.sh`.

**Interfaces:**
- **Consumes:** the asset names from Task 18 (`pikko-os-<ver>-amd64.iso`, `SHA256SUMS`, `SHA256SUMS.minisig`) and the public key path `os/keys/pikko-image.pub` (committed after the founder's minisign chore; every test here uses a throwaway key pair, so nothing waits for it). Backends are Linux and Windows only; Mac is out of scope; `sha2` and `minisign-verify` (versions in the header).
- **Produces:**
  - `pub fn verify(iso: &Path, sums: &Path, sig: &Path) -> Result<(), VerifyError>` (minisign over `SHA256SUMS`, then sha256 of the ISO).
  - `pub fn latest_release(client: &dyn Http) -> Result<ReleaseAssets, String>` using the `releases/latest` endpoint like `updates.rs` (User-Agent `pikko-usb/<version>` only; pre-releases ignored).
  - `pub trait Devices { fn removable(&self) -> Vec<UsbDevice>; }`, `pub struct UsbDevice { pub id: String, pub name: String, pub size_bytes: u64, pub removable: bool, pub is_system: bool }`; Linux backend through `lsblk -J -b` (fixed argv); Windows backend through the `windows` crate (lock and dismount volumes, write `\\.\PhysicalDriveN`).
  - `pub fn write(iso: &Path, dev: &UsbDevice, confirm: &Confirm, p: &dyn Fn(u64)) -> Result<(), WriteError>` where `Confirm { typed_device_name: String }` must equal `dev.name`; refuses `is_system` and non-removable always; writes, `fsync`, reads back and compares sha256.
  - CLI `pikko-usb [--list|--write <iso> <device>]`, fixed options only. Test-only `--allow-file` (feature `test-hooks`, never in release builds).
- [ ] **Step 1: Failing tests:** `flipped_byte_fails_verify`; `wrong_signature_fails_verify`; `never_writes_to_system_disk`; `typed_name_must_match_exactly`; `readback_mismatch_is_reported` (a writer that corrupts one block); `release_check_sends_only_user_agent` (fake `Http` records headers); Docker `t_write.sh`: write a 64 MB test image onto a loop file through `--allow-file` and compare sha256.
- [ ] **Step 2-4:** `cargo test … -p pikko-usbtool`; `os/docker/os-run.sh os/docker/usb-tests/t_write.sh`. FAIL then PASS. The Windows backend compiles in Task 36's CI job; its real run is in Task 38.
- [ ] **Step 5: Commit** `os: Make USB tool that verifies before writing and refuses system disks`.

### Task 36: Windows assistant app

**Files:**
- Create: `windows/app/{Cargo.toml,src/main.rs,src/bridge.rs,build.rs}`, `windows/ui/…` (imports `desktop/ui/src/lib`), tests `windows/ui/tests/assistant.spec.ts`, `.github/workflows/windows.yml`.

**Interfaces:**
- **Consumes:** Tasks 33-35; SP1 Task 8's components and tokens; `wry` 0.58.2 and `tao` 0.38.0.
- **Produces:** one window with five steps in Pikko's style: check the PC → back up (strong recommendation, skipping needs "I understand") → pick what to bring (folders, bookmarks, wallpaper, fonts, Wi-Fi with a separate "include passwords" tick, printers, program list with mappings) → **make room** (30 Nov decision; shown only when the user chooses to install beside Windows: how much Windows says can be freed, a slider, and an explicit confirm; it shrinks C: with Windows' own tool through Task 34's `Shrinker`, shows the free space afterwards, and says plainly to restart into the USB only after it succeeded; if too little can be freed it gives the plain steps and offers Replace) → make the USB (download, verify, pick stick, warning that it will be erased, type the stick's name, write). The bundle goes to a drive the user picks; "Beside" mode also allows `C:\PikkoBundle` (ruling: the bundle can't live on the install stick, which is written raw and read-only). Bridge: `pub enum WinCall { PcReport, RunAction { id: ActionId, confirm: String }, CollectPlan, ShrinkPlan, ShrinkWindows { mb: u64, confirm: String }, WriteBundle { drive_token: String }, DownloadImage, VerifyImage, ListSticks, WriteStick { token: String, typed_name: String } }` with `deny_unknown_fields`, tokens issued by the host, **no path or command field**. Same CSP and loading rules as the shell (`default-src pikko:; connect-src 'none'`); downloads are Rust-side. The manifest asks for administrator rights; if WebView2 is missing it shows a plain message with the download page name (no auto-download). `windows.yml` (`windows-latest`): `cargo test`, `cargo build --release`, upload the unsigned exe (code signing is a founder chore).
- [ ] **Step 1: Failing tests:** Rust `bridge_rejects_unknown_fields_and_paths`; Playwright (mock bridge) `skip_backup_needs_i_understand`, `make_room_needs_confirm_and_backup_ack`, `make_room_not_enough_offers_replace`, `typed_stick_name_enables_write`, `keyboard_only_and_axe`, goldens `win-check`, `win-room` and `win-stick`; CI job green on a PR.
- [ ] **Step 2-4:** Run `desktop/docker/ui-run.sh npx playwright test windows/ui`; `cargo test --manifest-path windows/Cargo.toml`. FAIL then PASS; the Windows job runs on GitHub.
- [ ] **Step 5: Commit** `windows: migration assistant app`.

### Task 37: First-boot import

**Files:**
- Create: `os/import/{Cargo.toml,src/lib.rs,src/copy.rs,src/wifi.rs,src/programs.rs,src/main.rs}`, tests, `os/docker/import-tests/t_import.sh`.

**Interfaces:**
- **Consumes:** Task 33's `Manifest` and `map_programs`.
- **Produces:** `pikko-import run --bundle <dir> [--json-progress]` (user level, in the new user's session) and the same through a backend `ImportCall { Find, Run, Status }` for SP3's first-run step 5 (no path from the page: bundle found by scanning mounted drives and `Users/*` on a mounted Windows partition). It copies in the background and is resumable; **never overwrites or deletes**: a name clash becomes `name (from Windows).ext`. Bookmarks become `~/Documents/From Windows/bookmarks.html` with a plain card "Firefox › Bookmarks › Import" (my call: no automatic Firefox profile editing). Wi-Fi profiles are added through NetworkManager's `AddConnection` D-Bus call as the user (permission `user:<name>`). Printers are listed as a card (no driver import). Programs are written to `programs.json` and shown with "Install" buttons only once SP7's App store exists.
- [ ] **Step 1: Failing tests:** `clash_is_renamed_never_overwritten`; `interrupted_copy_resumes_without_duplicates`; `forbidden_files_in_a_bundle_are_skipped_and_reported`; `usable_while_importing` (progress events stream while a second process reads the home folder; no exclusive lock); `wifi_added_with_user_permission_only` (dbusmock NetworkManager records `connection.permissions`); `home_checksums_of_existing_files_unchanged`.
- [ ] **Step 2-4:** `cargo test … -p pikko-import`; `os/docker/os-run.sh os/docker/import-tests/t_import.sh`. FAIL then PASS.
- [ ] **Step 5: Commit** `os: first-boot import from a migration bundle`.

### Task 38: M4 founder run (controller only, founder present)

- [ ] CI green including the Windows job. On the founder's spare Windows PC (real Windows; a VM only as a backup), run the unsigned exe (SmartScreen will warn; expected until the code-signing chore is decided).
- [ ] The PC check shows each item. Try the BitLocker guidance and the Fast Startup action (the founder confirms each; nothing is run without his click). Skip-backup demands "I understand".
- [ ] Download the image through the assistant; flip one byte in the downloaded file to see verification fail; restore it. Write a real stick (typed stick name). Boot it on the same spare PC.
- [ ] **Make room:** run the assistant's make-room step on the real PC (the founder picks the size and confirms); Windows boots normally afterwards and Disk Management shows the unallocated space. Also try asking for more than Windows allows: plain steps appear and Replace is offered, nothing changes.
- [ ] Install beside (the installer only uses that free space), then at first sign-in the import runs in the background while the desktop is usable; a clashing file is renamed; the programs card lists mappings.
- [ ] **Office fidelity check:** bring a small set of real .docx, .xlsx and .pptx files (tables, tracked changes, charts, fonts). Open each in OnlyOffice on Pikko and in Office for the web (free Microsoft account) and compare by eye; record every difference. The founder decides whether any is release-blocking.

---

## Milestone M5 · Updates, recovery and the 1 GB gate

### Task 39: Snapshot-update core (state machine)

**Files:**
- Create: `os/snapup/{Cargo.toml,src/lib.rs,src/state.rs,src/status.rs,src/retention.rs}`, `os/snapup/tests/*`.

**Interfaces:**
- **Consumes:** Task 5's `STALE_RULE` and `KERNEL_KEEP`.
- **Produces:**
  - `pub enum Slot { Running, Prepared { id: String }, Pending { id: String, tries: u8 }, LastGood { id: String } }`, `pub enum SnapKind { Update, Major, PreConvert }`, `pub struct Snap { pub id: String, pub kind: SnapKind, pub created_unix: u64, pub kernel: String, pub dpkg_status_sha: String, pub summary: String }`.
  - `pub struct UpdateStatus { pub safety: Safety /* FullSnapshots|PikkoPackagesOnly */, pub prepared: Option<Snap>, pub stale: bool, pub last_outcome: Outcome /* None|Applied{id}|DidNotFinish|FellBack{id} */, pub last_security_update_unix: Option<u64>, pub words: String }`, JSON at `/var/lib/pikko/snapup/status.json`. `Safety` is `FullSnapshots` only when the marker `/var/lib/pikko/snapup/enabled` exists (written by Task 27's `Configure` on a btrfs install with the R3 layout); otherwise `PikkoPackagesOnly`.
  - `pub fn is_stale(prepared: &Snap, current_dpkg_sha: &str) -> bool`; `pub fn retain(snaps: &[Snap], now: u64, referenced_kernels: &BTreeSet<String>) -> Retention { keep, delete, keep_kernels }` (keep the last 3 `Update` snapshots and any `Major` for 30 days; never delete a snapshot a boot entry or `LastGood` references; never delete a kernel a kept snapshot uses); `pub fn history(snaps: &[Snap]) -> Vec<HistoryRow>` for "go back to before this update" (SP4's Overview and Settings read `pikko-snapup list --json`).
  - Exact words: "Last night's update didn't finish. You're on the previous version. I'll try again tonight." and "Your computer is on the previous version because the new one didn't start. I'll try again tonight."
- [ ] **Step 1: Failing tests:** `stale_when_dpkg_status_changes`; `never_deletes_referenced_snapshot_or_kernel`; `keeps_last_three_updates_and_major_for_30_days`; `words_for_each_outcome_are_exact`; `status_json_round_trips`; `security_pause_warning_after_14_days` (`warn_security_pause` flag).
- [ ] **Step 2-4:** `cargo test … -p pikko-snapup`: FAIL then PASS (macOS).
- [ ] **Step 5: Commit** `os: snapshot-update state machine, retention and plain-words status`.

### Task 40: Btrfs backend (prepare an update in a snapshot)

**Files:**
- Create: `os/snapup/src/{backend.rs,chroot.rs,entries.rs}`, `os/snapup/src/bin/pikko-snapup.rs`, `os/docker/snapup-tests/{run.sh,t_prepare.sh}`.

**Interfaces:**
- **Consumes:** Tasks 5, 6's `Runner`, 39.
- **Produces:** `pikko-snapup {prepare|list [--json]|status [--json]|confirm|discard|rollback <id>}` (fixed subcommands, root helper via polkit action `org.pikkoos.snapup`). `prepare`: `btrfs subvolume snapshot / /.pikko-roots/<id>`, bind mounts per `CHROOT_BINDS`, runs `unattended-upgrade` **inside** the snapshot so the origin allow-list (Ubuntu security + the `52pikko-auto-updates` drop-in + Mozilla's) is identical to ext4 machines, never `grub-install` or `update-grub`, writes `/boot/grub/pikko-entries.cfg` (versioned kernels, `rootflags` per `ROOT_FLAGS`), sets the try-once variables with `grub-editenv`, writes `status.json`. A failing or killed run deletes the half-built snapshot on the next call and leaves the running root and grub environment untouched.
- [ ] **Step 1: Failing tests** (`os-run.sh --privileged`, or the guest per `DISK_ASSEMBLY`): `prepare_leaves_running_root_untouched` (tree hash of `/` outside `/.pikko-roots`, `/var/lib/pikko`, `/boot/grub`); `killed_prepare_leaves_no_try_variable_and_next_run_cleans_up`; `entries_reference_versioned_kernels_only`; `unattended_upgrade_runs_inside_snapshot_with_pikko_origin` (recorded chroot command); `pikko_updates_off_stops_prepare` (without the drop-in, `prepare` refuses with "Automatic updates are off").
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged os/docker/snapup-tests/run.sh t_prepare`. Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: prepare updates inside a btrfs snapshot with the existing origin rules`.

### Task 41: Boot confirmation and automatic fallback

**Files:**
- Create: `os/snapup/data/{pikko-boot-ok.service,grub-try-once.cfg}`, `os/docker/snapup-tests/t_fallback.sh`.

**Interfaces:**
- **Consumes:** Task 5's `GRUBENV`, Task 40.
- **Produces:** `pikko-boot-ok.service` (`After=greetd.service`, `Requires=greetd.service`; runs `pikko-snapup confirm` after greetd has been active 20 s; my call) which promotes the pending root to `LastGood` and clears `pikko_try`; the GRUB fragment boots the pending entry once, and if the next start finds it unconfirmed, boots `LastGood` and records `FellBack`. Kernel `panic=` and a systemd watchdog guarantee a failed boot resets by itself.
- [ ] **Step 1: Failing tests** (QEMU): `unconfirmed_boot_falls_back_to_last_good` (a pending root that hangs; two resets later the serial log shows `LastGood`, `status.json` says `FellBack`); `confirmed_boot_promotes_and_clears`; `power_cut_during_prepare_boots_previous_and_says_didnt_finish`; `previous_kernel_still_present_after_update`; `home_hash_unchanged_across_update_and_fallback`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged --both os/docker/snapup-tests/run.sh t_fallback` (slow). Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun. Expected: PASS.
- [ ] **Step 5: Commit** `os: boot confirmation and automatic fallback to the last good snapshot`.

### Task 42: Scheduling, modes, metered and `updates.rs` integration

**Files:**
- Create: `os/snapup/src/{schedule.rs,modes.rs}`, `os/snapup/data/{pikko-snapup.timer,pikko-snapup.service,pikko-snapup-restart.timer,pikko-snapup-restart.service}`.
- Modify: `core/pikko-agent/src/updates.rs` (new `snapup_status()` reading `status.json`), `core/pikko-cli` (`pikko updates status` adds a safety line), and the CLI `pikko-snapup tonight [--can]` that SP1's restart toast will call (Cross-plan request 1; this task does not edit SP1's toast).
- Test: `os/snapup/tests/schedule.rs`, `core/pikko-agent/tests/updates_snapup.rs`.

**Interfaces:**
- **Consumes:** existing `apt_state`, `apt_set` and `APT_DROPIN` in `updates.rs`; Task 39-41; SP1 Task 29.
- **Produces:**
  - `pub enum Mode { Automatic, TellMeFirst, Manual }` in `/etc/pikko/snapup.toml` with `window_start_hour = 1`, `window_end_hour = 5`; `pub fn due(now_local: NaiveTime, mode: Mode, win: Window, facts: &RunFacts) -> Decision { Run, Skip(Why) }` where `RunFacts { on_power: bool, metered: bool, idle: bool, apt_busy: bool }` (`on_power` is Task 7's `power::on_power`: no battery counts as power). Big downloads skip on metered connections (NetworkManager `Metered` over D-Bus) unless allowed. "Tonight" restart runs `pikko-snapup-restart.service` only when logind `IdleHint` is true and `on_power`, otherwise tries the next night; **never forced**. `pikko-snapup tonight` (polkit action `org.pikkoos.snapup`, no password for the active session) records the choice; `tonight --can` exits 0 only when updates are on and the mode is not Manual, which is how SP1's toast decides to show "Tonight at 1 AM".
  - `pikko-snapup.timer` carries `ConditionPathExists=/etc/apt/apt.conf.d/52pikko-auto-updates`, so the existing `sudo pikko updates off` also stops snapshot updates and `on` restores them (no second switch).
  - Firmware: `pikko-snapup firmware-apply` refuses on battery with the warning "Plug in the charger and don't turn the computer off."
  - `updates.rs::snapup_status(path) -> Option<UpdateStatus>`; `pikko updates status` prints "Safety: full-system snapshots" or "Safety: Pikko packages only".
- [ ] **Step 1: Failing tests:** `runs_only_inside_window`; `metered_skips_big_download`; `tonight_restart_needs_idle_and_ac_and_never_forces`; `manual_mode_warns_after_14_days_of_security_updates`; `timer_has_condition_on_the_pikko_dropin`; `updates_off_then_on_roundtrip_still_works` (existing `apt_set` tests stay green); `status_line_names_the_safety_kind`; `tonight_can_exits_0_only_when_updates_on_and_not_manual`; `no_battery_counts_as_power_for_tonight_and_firmware`; rig `t_toast_tonight.sh` (the toast shows **Tonight at 1 AM**, **Now**, **Remind me** and choosing Tonight records the schedule) prints a skip reason until SP1 Task 29 implements Cross-plan request 1.
- [ ] **Step 2:** Run `cargo test --manifest-path os/Cargo.toml -p pikko-snapup schedule`, `cargo test --manifest-path core/Cargo.toml -p pikko-agent updates_snapup`, `cargo test … --workspace` (existing tests untouched), and the rig test. Expected: FAIL.
- [ ] **Step 3-4:** Implement; rerun, plus `cargo clippy --manifest-path core/Cargo.toml --workspace --all-targets -- -D warnings`. Expected: PASS.
- [ ] **Step 5: Commit** `os: update scheduling, modes and metered rules on top of the existing auto-update machinery`.

### Task 43: Converted-machine safety and Pikko-only rollback

**Files:**
- Create: `os/snapup/src/pikko_only.rs`, `os/docker/snapup-tests/t_pikko_only.sh`.

**Interfaces:**
- **Consumes:** Task 14's pool (previous two releases), R5, R6.
- **Produces:** `pikko-snapup rollback-pikko <version>`: `apt-get install` of exactly the installed Pikko package names pinned to `=<version>` (fixed list from `dpkg-query`, filtered to names starting `pikko`), after `pikko updates off` is **not** required (it marks the packages held for 7 days instead, my call, so unattended-upgrades doesn't undo the rollback). `Safety` is `PikkoPackagesOnly` on non-btrfs or converted machines; Settings shows: "Updates on this computer can go back for Pikko's own parts only. Ubuntu's parts update as usual."
- [ ] **Step 1: Failing tests** (Docker, local repo with three versions): `rollback_installs_every_pikko_package_at_one_version`; `rollback_never_touches_non_pikko_packages`; `rollback_holds_prevent_immediate_upgrade`; `ext4_machine_reports_pikko_packages_only`; `home_hash_unchanged`.
- [ ] **Step 2-4:** `os/docker/os-run.sh --privileged os/docker/snapup-tests/run.sh t_pikko_only`. FAIL then PASS.
- [ ] **Step 5: Commit** `os: Pikko-packages-only rollback for converted and ext4 machines`.

### Task 44: Boot report note ("Your computer lost power")

**Files:**
- Create: `os/snapup/src/bootreport.rs`, `os/snapup/data/{pikko-clean-shutdown.service,pikko-boot-note.service}`, `os/docker/snapup-tests/t_note.sh`.

**Interfaces:**
- **Produces:** a system unit writes `/var/lib/pikko/clean-shutdown` at shutdown and the next boot reads and removes it into `BootReport { clean: bool, update: Outcome }`; the user unit `pikko-boot-note.service` (in `pikko-session.target`) sends one `org.freedesktop.Notifications` notification with the exact words: "Your computer lost power. Everything is fine." (apps and drafts lines are added by SP5's draft recovery) and the update sentences of Task 39. It sends nothing on a clean boot.
- [ ] **Step 1: Failing tests:** `unclean_boot_sends_exact_power_words` (dbusmock notifications); `clean_boot_sends_nothing`; `did_not_finish_sentence_sent_once`; `marker_removed_after_read`.
- [ ] **Step 2-4:** Run `os/docker/os-run.sh os/docker/snapup-tests/run.sh t_note`. FAIL then PASS.
- [ ] **Step 5: Commit** `os: power-cut and failed-update notes after boot`.

### Task 45: Recovery menu and boot entry

**Files:**
- Create: `os/recovery/{Cargo.toml,src/lib.rs,src/menu.rs,src/main.rs}`, `os/recovery/data/{pikko-recovery.target,pikko-recovery.service}`, `os/docker/recovery-tests/t_menu.sh`.

**Interfaces:**
- **Consumes:** Tasks 28 (GRUB entry), 40 (`rollback`), 9 (`undo`), R7.
- **Produces:** boot entry "Pikko recovery" starts `systemd.unit=pikko-recovery.target`, running `pikko-recovery` on tty1: a plain numbered menu, each choice asking for `y` before acting: 1 **Go back to yesterday** (lists snapshots with plain dates; hidden on non-btrfs machines; runs `pikko-snapup rollback <id>` and sets the entry), 2 **Repair packages** (`dpkg --configure -a` then `apt-get -f install`, fixed argv), 3 **Reset Pikko's settings** (moves each chosen user's `~/.config/pikko` aside to `~/.config/pikko.reset-<date>` and resets `org.pikkoos.*` dconf keys; files kept), 4 **Go back to the Ubuntu desktop** (converted machines only; runs Task 9's undo), 5 **Open a terminal** (`login` for a chosen existing user; the console asks the password; no root shell). `pub fn menu(facts: &MachineFacts) -> Vec<Choice>` is pure.
- [ ] **Step 1: Failing tests:** `menu_hides_snapshots_on_ext4_and_ubuntu_undo_on_image`; `reset_settings_moves_not_deletes` (the moved directory has identical sha256 tree; `~` other files untouched); `open_terminal_never_runs_a_root_shell` (argv is `login <user>` only); `every_choice_asks_before_acting`; QEMU `t_menu.sh`: pick "Repair packages" after breaking a package; the machine boots normally afterwards.
- [ ] **Step 2-4:** `cargo test … -p pikko-recovery`; `os/docker/os-run.sh --privileged --both os/docker/recovery-tests/t_menu.sh`. FAIL then PASS.
- [ ] **Step 5: Commit** `os: recovery menu on the boot entry`.

### Task 46: Whole-system memory gate

**Files:**
- Modify: `desktop/shell-core/src/mem.rs` and `desktop/session/src/bin/pikko-mem.rs` (SP1 Task 15), `os/docker/image-tests/t_memory.sh`, `.github/workflows/image.yml`.
- Test: `desktop/shell-core/tests/mem.rs`.

**Interfaces:**
- **Consumes:** SP1 Task 15's `pikko-mem --gate shell+compositor=<MB>`.
- **Produces:** `pikko-mem --gate system=<MB>`; `pub fn system_used_mb(meminfo: &str) -> Option<u64>` = `(MemTotal - MemAvailable)` (my call: the kernel's own view, which excludes reclaimable cache) after the gate waits 120 s idle. A failed gate prints `"Over the limit: whole system {x} MB > {limit} MB"` and exits 1. CI boots the image in QEMU (8 GB guest) and **reports** the number; the gate (1024) is enforced on the reference laptop in Task 47.
- [ ] **Step 1: Failing tests:** `system_used_from_meminfo_fixture`; `gate_fails_over_limit_with_exact_words`; `missing_memavailable_is_none_not_zero`.
- [ ] **Step 2-4:** `cargo test --manifest-path desktop/Cargo.toml -p pikko-shell-core mem`. FAIL then PASS; `t_memory.sh` runs in QEMU and prints the figure.
- [ ] **Step 5: Commit** `desktop: whole-system memory gate for the reference laptop`.

### Task 47: M5 founder run on the reference laptop (controller only, founder present)

- [ ] CI green (core, desktop, os, image, windows). Release candidate tag `vX.Y.Z-rc1` (a GitHub pre-release: no apt, no tap) carries the ISO.
- [ ] Reference 8 GB laptop with real Windows: make the stick, make room with the assistant, install beside (the founder types his passwords and the typed disk name himself), boot both systems, use "Restart into Windows" once and come back.
- [ ] `pikko-mem --gate system=1024` on a fresh boot after 2 minutes idle. Record the number; above 1024 blocks the release.
- [ ] Update test: publish a higher version to the apt repository (founder approves the exact command first), run `pikko-snapup prepare`, restart, confirm the new version, the previous kernel is still in the boot menu, and Settings shows the history row.
- [ ] Failure tests: pull the power during `prepare`; boot: "Last night's update didn't finish…". Break the pending root on purpose; boot falls back by itself.
- [ ] Recovery: choose "Pikko recovery" from the boot menu; try each of the five choices (the founder confirms each). Repeat the M1 undo through the boot menu on a converted VM.
- [ ] Phasing: with a test version at 10% and a different machine id, confirm one machine waits and one installs; then mark `Phasing: immediate` and confirm both install. The founder approves or rejects the remaining goldens.

### Task 48: Package the SP6 programs (`pikko-system`, `pikko-live`)

The producer for every program, unit and data file that Tasks 19-21, 28-30, 37 and 39-45 create. Without it nothing would put them in the image or in apt. The skeleton, `build-debs.sh` and `t_packages.sh` come from Task 17; this task fills the file lists and proves them, and runs last in the chain (its `install.list` lines are appended by each producing task as it lands).

**Files:**
- Modify: `os/packaging/{pikko-system,pikko-live}/{control.in,install.list}`.
- Create: `os/docker/image-tests/t_pkg_contents.sh`.

**Interfaces:**
- **Consumes:** Task 17 (`build-debs.sh`, `install.list` format), the programs of Tasks 19-21, 28-30, 37, 39-45.
- **Produces:**
  - **`pikko-system`** (`Architecture: any`; for the image and for converted machines): `pikko-snapup`, `pikko-recovery`, `pikko-bootctl`, `pikko-import`, polkit actions `org.pikkoos.snapup` and `org.pikkoos.bootctl`, the units and GRUB fragment of Tasks 41, 42, 44 and 45, `/etc/pikko/snapup.toml`. Units are enabled by shipping the `*.wants/` symlinks in the package, so there are **no maintainer scripts**; image-only units carry `ConditionPathExists=/var/lib/pikko/snapup/enabled`, which only Task 27 creates, so on a converted machine they do nothing.
  - **`pikko-live`** (`Architecture: any`; image only): `pikko-install`, `pikko-hwcheck`, `pikko-live-note`, the Calamares config, branding and modules (Task 30), the live files of Task 19, `pikko-install.desktop`. `Depends:` `calamares`, `pikko-system`, `pciutils`, `avahi-utils`, `libinput-tools`, `ntfs-3g`, `cryptsetup`, `btrfs-progs`, `dosfstools`, `e2fsprogs`, `efibootmgr`, `smartmontools`, `fwupd`, `ubuntu-drivers-common`.
  - Installing either package changes nothing about the running desktop.
- [ ] **Step 1: Failing tests (`t_pkg_contents.sh`):** every built binary and unit of the workspace appears in exactly one `install.list`; `dpkg -c` of each package equals its list; no maintainer scripts; installing `pikko-system` into the Task 10 image leaves `/etc/systemd/system` and `gdm.service`'s state unchanged; no path under `/home`.
- [ ] **Step 2:** Run `os/docker/os-run.sh --privileged os/docker/image-tests/t_pkg_contents.sh`. Expected: FAIL.
- [ ] **Step 3:** Complete the lists and control files.
- [ ] **Step 4:** Rerun. Expected: `PKG CONTENTS OK`.
- [ ] **Step 5: Commit** `os: pikko-system and pikko-live package contents`.

---

## Self-review

**Spec coverage:** 3 (conversion, journal, undo): Tasks 6-13, 16; 3.4 (preview session) is SP1's. 6.5 (casper, Calamares spike): 3, 4, 17, 30. 9.1.1 (boot menu: recovery, last good snapshot, restart into Windows): 28, 41, 45. 9.5.1 (updates, phasing without auto-pause): 5, 14, 39-43. 9.5.4: 44. 9.5.7: 45. 9.6.1: 19. 9.6.2: 20, 21. 9.6.3: 23-32. 9.6.4: 33, 34, 36. 9.6.5: 35. 9.6.6: 37. 9.6.7: 11-13. 10.6 M1-M5: the five milestones, with M0 as spikes. Risks 9 (identity, Task 17; founder trademark check), 10 (Task 7), 11 (Task 4). Main design 8.1 (ISO, signed, USB tools), 8.3-8.9, 5.7 (zram, oomd, 1 GB gate): 17, 18, 35, 46. Founder decisions: x86_64 first (17, 18), no Pikko server (14, 20, 35), GNOME 30 days (10). Existing release machinery: 14, 15, 18, 42 reuse it; `updates.rs` is extended, not forked.

**Gaps knowingly left:** removing the old OS later (R10); Rufus, Etcher and Ventoy checks (main design 8.1; a note for the M4 run only); persistent live USB (optional in main design 8.1; not in 9.6, deferred); **installing on legacy BIOS at all** (R2; live and hardware check work there); arm64 image; Mac as a target; the on-device AI model (a later update); the App store (SP7).

**Type consistency checked:** `Step`, `Journal`, `JournalState`, `Runner` (Task 6 → 8 → 9 → 11 → 17); `Refusal` exists in two crates on purpose (`pikko-os-core::preflight::Refusal` for conversion, `pikko-install::refusal::Refusal` for installs) and no task mixes them; `Outcome` and `UpdateStatus` (Task 39 → 42, 44); `StageId` and `PauseReason` (Task 25 → 29); `ConvertCall` and `ConvertStatus` (Task 11 → 12, 13); `Manifest` and `map_programs` (33 → 36, 37); `ActionId`, `Shrinker` and `ShrinkPlan` (34 → 36); `Target` and `PowerFacts` (Tasks 6, 7 → 8, 9, 23, 24, 29, 42); `Answers`, `Secrets` and `OriginalFacts` (Task 25 → 26, 27, 30).

**Proportion:** about 48 tasks, each carrying signatures and test names only; bodies are left to the implementers.

---

## Cross-plan requests

Needs from other plans. This plan does not edit those files; each request names the plan and task, and what SP6 does meanwhile.

1. **SP1 Task 29 (restart toast).** Show **Tonight at 1 AM** when `pikko-snapup tonight --can` exits 0, and run `pikko-snapup tonight` when it is chosen (both CLI contracts are in SP6 Task 42). SP1's current ruling hides the button until SP6 provides scheduling; this is the interface that lets it appear. Until then SP6's toast test skips with a printed reason.
2. **SP1 Task 6 (`pikko-desktop`).** List the exact paths of the skip drop-ins and the session files in the task's Files, because SP6's stub `pikko-desktop` (Task 1) copies them and Task 10 asserts them; and confirm that installing `pikko-desktop` enables or starts nothing by itself.
3. **SP1 Task 15, SP2 M1, SP3 M2 and M4, SP5 M1 (their debs).** Each package must take its version from the release tag (`cargo deb --deb-version`, R6), declare its architecture (`any` for compiled packages, `all` for `pikko-branding`), have no maintainer script that touches a home folder, and be named exactly `pikko`, `pikko-desktop`, `pikko-labwc`, `pikko-greeter`, `pikko-branding`, `pikko-apps`. SP6 Task 15 builds and installs them as a set.
4. **SP3 Task 8 (`pikko-boot-theme`) and the greeter task.** (a) `pikko-boot-theme enable|disable|status` stays at `/usr/sbin/pikko-boot-theme`, is idempotent, exits non-zero on any failure, runs inside a `chroot` (no systemd, D-Bus or mount assumptions; `PIKKO_BOOT_THEME_NO_REGEN` honoured), and `disable` restores the previous alternative exactly; SP6's step library and the image build rely on this (R15). (b) greetd runs as `greetd.service` with its config at `/etc/greetd/config.toml`; SP6's `pikko-live-config.service` bind-mounts the live config over it.
5. **SP3 first-run copy.** Say that the on-device model arrives in an update (founder answer 30 Nov). SP6 ships no model.
6. **SP4 (Settings and Overview).** Consume `pikko-snapup list|status --json` (Task 39 schema), `pikko-bootctl restart-into-windows` and `status --json` (Task 28), `pikko-convert --status --json` and the `remove-gnome` action (Tasks 10, 11), and the update-safety line (Task 42). Their JSON schemas are the contract.
7. **SP5 (`pikko-app` host).** Register the `convert` (Task 13) and `hwcheck` (Task 21) bundles with permission lists limited to `ConvertCall` and `HwCall`, and provide a save-token call the hardware check can use for "Save results" (no path from the page).
8. **SP7 (App store).** Install snapd on the first Snap install; do not assume it is on the image. SP6 has already pinned out only Ubuntu's snap-shim `firefox`, added no pin on snapd, and pre-created empty `@snapd` and `@varsnap` subvolumes (R3), so SP7 must not create its own mounts for `/var/lib/snapd` and `/var/snap`.
