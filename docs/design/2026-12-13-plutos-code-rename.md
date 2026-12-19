# Renaming the code from pikko to plutos

Status: **approved by the founder 13 December 2026.** The decision to rename the code was made that day ("Both": the tap repo rename, already done, plus everything inside the code). · 13 December 2026

**Decisions (founder, 2026-12-13).**
- **Installed PCs on the dead apt address:** only the founder's own or a few, so they are fixed by hand with the one-line source change; no apt mirror under the old name (question 1).
- **Reverse-DNS prefix:** `org.plutos.*` (question 2).
- **Timing:** as planned. The compatibility layer ships in 0.4.0, the new names in 0.5.0, and the old names are removed in 0.7.0 at the earliest (question 5).
- **Question 11 is answered:** PR #52 already moves the apt source file, README, release check (updater URL) and release workflow to the new addresses, and the Mac updater runs the bare `brew upgrade pikko`, which works from either tap.
- The other questions take the recommended answer. The founder chose not to hold the old `pikkoos` organisation name (question 3): the project's home is plutos-operating-system and https://plutos-operating-system.github.io. So installed Macs must not depend on `pikkoos` redirects: the 0.4.0 compatibility layer repoints an old `pikkoos/tap` clone at plutos-operating-system/homebrew-plutos.
Builds on: `2026-11-29-auto-updates.md` (how installed PCs and Macs update), `2026-11-30-pikko-desktop-core.md` (the session, units and D-Bus names), `2026-12-13-agent-mode.md` (the product is already called Plutos in prose).

This PR changes no code. It only adds this file.

## What this is, in plain words

The product is called Plutos OS. The code still says `pikko` almost everywhere: the command you type, the program names, the package names, the system service names, the app ids, the folders in your home directory. A person who installed Pikko OS last month has all of those on their PC or Mac right now.

The founder decided to rename all of it. The hard part is not the renaming. The hard part is that **installed systems must move over by themselves, without a re-install and without losing anything**: their settings, pinned apps, saved keys, the Homebrew install on a Mac, the update channel. So every rename below comes with a "keep the old name working for a while" step, and the old name is removed only two releases later.

Three rules run through the whole plan:

1. **Readers first, writers second, delete last.** First a release that can *read* both names. Then a release that *writes* the new name. Then, two releases later, a release that drops the old name. An installed system always goes through all three, one step at a time, so there is no flag day.
2. **One thing per PR, each green on its own,** and always with the old and new name both tested.
3. **Nothing is renamed that a person's data or a paired phone depends on without a migration** (section 5 lists what stays).

## 0. Two things found while checking, before the rename starts

These are not part of the rename but they decide how to do it. Both were checked on 13 December 2026.

**0.1 The apt address of every installed PC is dead today.** The installed Ubuntu PCs have `/etc/apt/sources.list.d/pikko.sources` with `URIs: https://pikkoos.github.io/pikko-os`. GitHub redirects repositories and the API after an organisation rename, but **not GitHub Pages**. Today `https://pikkoos.github.io/pikko-os/dists/stable/InRelease` answers 404, and the same site under the new name (`plutos-operating-system.github.io/plutos-os`) answers 200. So installed PCs cannot get any update, now. A package cannot fix this, because they cannot reach the package that would fix it. The only ways to reach them are: (a) someone owns the old name `pikkoos` again and serves the apt site there as a mirror (apt follows HTTP redirects, but GitHub Pages cannot send one, so the mirror must hold the real files), or (b) every installed PC runs the new two README commands by hand. PR #52 ("address updates") should be checked to see that it covers the sources file, the README, the updater URL and the release workflow. Question 1 asks the founder.

**0.2 Claiming the old org name is not automatically safe.** `pikkoos` is unclaimed (the API says "Not Found"). Anyone can create it. If someone did, they would be able to create `pikkoos/homebrew-tap`, and every installed Mac that tapped `pikkoos/tap` runs `brew update` against that address. Homebrew does not check signatures on tap content, so that is code running on those Macs. The apt site is signed and the formula download is checksummed, so those are safer, but the tap is the weak point. The same applies to `pikkoos/pikko-os` for the Mac updater's release check. So the founder is being asked to hold the name. One thing to know: GitHub's rule is that old-name redirects keep working until someone claims the old name. It is **not certain whether the redirects keep working once we claim it ourselves**. So when the founder claims it, we check in the same sitting (`git ls-remote` on the old tap address, the old releases API address) and, if the redirects stopped, immediately create plain mirror repos under the old name (tap, releases, Pages). Section 3.12 has the plan. Creating the org is a founder-only console step, so it is not a ticket; it is mentioned in chat.

## 1. Inventory

Counted with `git grep -i pikko` on `origin/integration-0.4.0` (commit `678d972`). In total: **15,499 occurrences in 1,397 of 2,255 tracked files, and 508 tracked paths have `pikko` in their name.** Case-sensitive counts below. The categories overlap (a systemd unit file is also a "pikko-" name), so the rows do not add up to the total. "Depends" says who breaks if the name changes with no compatibility step: **U** = a user's data or habits, **I** = an installed system, **B** = only our own build, tests and docs.

| # | Category | What it is | Where | Count | Depends |
|---|---|---|---|---|---|
| 1 | The `pikko` command | The command-line tool: `pikko ask`, `do`, `look`, `models`, `updates`, `approve`, `undo`, `pending`... Two crates name a binary `pikko` (`core/pikko-cli`, `core/agentd`). The Mac formula installs it as `pikko`. | `core/pikko-cli`, `core/agentd`, docs, README, release notes, agentd error text | 212 uses of `pikko <verb>` in 44 files | **U, I** (people type it; scripts call it; the phone-link doc says "the `pikko` command, later") |
| 2 | Crate, binary and Rust names | `pikko-agent`, `pikko-ipc`, `pikko-link`, `pikko-shell`, `pikko-shell-core`, `pikko-doc`, `pikko-calc`, `pikko-export`... (about 80 crates), the binaries they build, and the `pikko_*` names in Rust code (`use pikko_agent::...`). `agentd` itself has no brand in its name. | all `Cargo.toml`, every `.rs` | `pikko-` names: 6,324 in 837 files. `pikko_` idents: 2,605 in 638 files | **B** for the crate names. **I** for binaries that other things start by name (units, `.desktop` files, the session file) |
| 3 | Debian packages | `pikko` (the core), `pikko-os` (the metapackage), `pikko-os-image`, `pikko-system`, `pikko-branding`, `pikko-browser`, `pikko-labwc`, `pikko-live`, `pikko-shlibs`, `pikko-convert`; plus the apt drop-in `52pikko-auto-updates` | `core/packaging/debian`, `os/packaging/*`, `os/packaging/build-debs.sh`, `os/docker/*` | 9 package names in 6 control files, about 90 more mentions in scripts, tests and docs | **I** (installed PCs, apt upgrade, the README's `sudo apt install pikko`) |
| 4 | systemd units | `pikko-agentd.service`, `pikko-linkd.service`, `pikko-session.target`, `pikko-shell.service`, `pikko-lock.service`, `pikko-lock-fallback.service`, `pikko-drafts`, `pikko-ringer`, `pikko-fcitx5`, `pikko-safe`, `pikko-greeter-switch`, `pikko-recovery.*`, the snapup and boot-guard units (`pikko-boot-guard.timer` etc.), `pikko-live-*` | `core/packaging`, `desktop/session/data/units`, `desktop/lock`, `desktop/greeter`, `os/snapup`, `os/recovery`, `os/live` | 341 mentions in 81 files; 33 unit files | **I** (units are enabled by symlinks on installed systems; `After=`/`Wants=` between units; `systemctl --user status pikko-agentd` in support answers) |
| 5 | D-Bus names and object paths | Session-bus names `org.pikkoos.Shell1`, `Lock1`, `ShellLock1`, `Music1`, `Ringer1`, `AppMenu1`, `AppMenuClient1`, `Shell.ComputerControl1`, the native-messaging host `org.pikkoos.browser_host`; object paths `/org/pikkoos/...`; test-only names `ShellTest1`, `TerminalTest1`, `GreeterTest1`... | `desktop/shell`, `desktop/lock`, `desktop/apps/*`, `desktop/app-bridge`, `desktop/polkit`, `desktop/docker/rig` | 189 names in 69 files; 90 object paths in 53 files | **I** (a new shell and an old app, or the reverse, must still talk during the upgrade; the session keeps running through a package upgrade until logout) |
| 6 | App ids and `.desktop` files | `org.pikkoos.Files`, `Office`, `Notes`, `Terminal`, `Calculator`, `Camera`, `Photos`, `Music`, `Viewer`, `Settings`, `AppStore`, `Docs`, `Sheets`, `Slides`, `MadeApp`; each is a `.desktop` file, a window class (`app_id`), a dock pin, a default-app entry, and (for made apps) a file in the person's home | `desktop/apps/data/*.desktop`, `desktop/shell` (dock, pins), `desktop/apps-core`, `desktop/app-host`, mimeapps list `pikko-mimeapps.list` | 667 uses of `org.pikkoos.<Name>` in 175 files; 14 `.desktop` files + 3 session/installer ones | **U, I** (pinned apps, default apps, running windows, made apps the person created) |
| 7 | GSettings schemas | `org.pikkoos.shell` (+ `.banner`, `.bar`, `.prompt`), `appearance`, `privacy`, `notifications`, `power`, `displays`, `input`, `accessibility`, `session`, `settings`, the test schema `cctest`; the override file `90_pikko.gschema.override` | `desktop/session/data/schemas`, `desktop/session/data/schema-overrides`, every reader in `desktop/shell`, `desktop/apps/settings` | 181 uses in 54 files; 3 schema files + 1 override | **U, I** (the person's wallpaper, dock, privacy and power choices live in dconf under the schema's path) |
| 8 | Polkit actions | `org.pikkoos.bootctl`, `org.pikkoos.convert`, `org.pikkoos.installer`, `org.pikkoos.snapup`, `org.pikkoos.snapup.tonight` (the `.policy` files), plus the `.rules` files `50-pikko-greeter-switch.rules`, `49-pikko-live-installer.rules`, `90-pikko-live-no-automount.rules` | `os/packaging`, `os/live`, `os/snapup`, `desktop/greeter`, `desktop/polkit`, `desktop/docker/rig` | 37 uses in 19 files; 4 policy files, 3 rules files | **I** (a rule that names an old action silently stops granting after the rename; the action id is also compared in code) |
| 9 | Firefox add-on ids and the GNOME extension id | `browser@pikkoos.org` (the page-summary add-on), `theme@pikkoos.org` (the theme add-on); both in `policies.json`, both signed through `.github/workflows/sign-addons.yml`, and `browser@pikkoos.org` is in the native-messaging manifest `allowed_extensions`. The GNOME extension id `pikko@pikkoos.github.io` is only in a design doc (GNOME was shelved); no code. | `desktop/browser`, `desktop/docker/firefox-test.py` | 11 uses in 6 files | **I** (installed add-ons are keyed by id; the signature belongs to the id) |
| 10 | Runtime, config, data and cache paths; secret items; env vars | Socket `$XDG_RUNTIME_DIR/pikko/agentd.sock` (Mac: `~/Library/Caches/pikko/agentd.sock`); `~/.config/pikko`, `~/.local/share/pikko`, `~/.cache/pikko`, Mac `~/Library/Application Support/pikko`; system `/usr/libexec/pikko`, `/usr/share/pikko`, `/usr/lib/pikko`, `/var/lib/pikko`, `/etc/pikko`; the undo store, the staging folder, standing jobs, spend log, phone-pairing state all live under these. Secret store: Linux Secret Service items with attribute `application=pikko` and label `Pikko: <name>`; Mac keychain service `pikko`. Env vars `PIKKO_*` | `core/pikko-agent/src/paths.rs`, `secrets.rs`, `prefs.rs`, `core/pikko-link`, `desktop/*`, `os/*` | Paths: 601 in 213 files. Env: 1,080 in 298 files (about 130 distinct names; most are `PIKKO_TEST_*` test hooks) | **U, I** for paths and secrets (their data and API keys). Env vars: **I** for the few read in production, **B** for the test hooks |
| 11 | apt suite and keyring | `/etc/apt/sources.list.d/pikko.sources` (URI, `Suites: stable`, `Signed-By`), `/etc/apt/keyrings/pikko.gpg`, `pikko-archive-keyring.gpg` on the apt site, the unattended-upgrades pattern `origin=Pikko,codename=stable` in `52pikko-auto-updates`, and the Release file's `Origin: Pikko`, `Label: Pikko` | `os/packaging/pikko-os-image/pikko.sources`, `core/packaging/apt`, `core/packaging/release/*`, README | 91 uses in 35 files | **I** (changing `Origin` or `Label` makes apt refuse the update until the person confirms, and breaks the unattended-upgrade pattern; the URI is dead already, see 0.1) |
| 12 | Homebrew | Formula `pikko` (class `Pikko`) in the tap, now `plutos-operating-system/homebrew-plutos` (was `pikkoos/homebrew-tap`); the Mac updater's `FORMULA = "pikkoos/tap/pikko"` and `brew list --versions pikko`; the release job `bump-tap`; the formula bump and verify scripts; the launchd service `brew services start pikko` and its log `pikko-agentd.log` | `core/pikko-agent/src/updates.rs`, `core/pikko-agent/tests/updates.rs`, `core/packaging/brew/*`, `.github/workflows/release.yml` | 24 uses in 10 files (plus the 3 test formula files) | **I** (every installed Mac) |
| 13 | Theme and boot branding, ISO name | Window theme `themes/Pikko` (labwc `themerc` and glyphs), GRUB theme `os/grub/pikko`, the boot theme package `pikko-boot-theme`, Calamares branding `os/calamares/branding/pikko`, Plymouth, the ISO `pikko-os-<version>-amd64.iso` and the release assets named `pikko-<version>-<target>.tar.gz` | `desktop/session/data/themes`, `os/grub`, `os/calamares`, `os/branding`, `os/live`, release workflow, `os/usbtool` | 68 theme uses in 37 files; 242 branding-dir uses in 37 files; 33 ISO-name uses in 13 files | Theme name: **I** (saved in the person's settings). The rest: **B**, except the ISO and asset names, which the USB tool and the Mac updater read: **I** |
| 14 | User-visible strings | The word "Pikko" as the person reads it: window titles, menu text, `Name=` in `.desktop` files, error text, the greeter, the installer, the website copy. The product is already "Plutos" in many places (516 uses of "Plutos" in 181 files). | all UI code, `.desktop` files, installer, `marketing/`, `README.md` | 1,643 uses of the word "Pikko" in 551 files, mixed with code | **U** (only appearance) |
| 15 | Docs | Design docs, plans, README, SECURITY, CONTRIBUTING, marketing posts, the Windows app docs | `docs/`, `README.md`, `marketing/`, `windows/` | `docs/`: 3,192 (463 in `docs/design`, 2,729 in `docs/plans`). README, CONTRIBUTING, SECURITY, NOTICE: 62. `marketing/`: 51 | **B** |
| 16 | Test names and scripts | Test scripts, harness crates, fixtures and the Docker test rigs: `desktop/docker/{app,session,settings,cc}-tests`, `os/docker/{image,install,convert,snapup,usb}-tests`, `core/docker/*`, the `PIKKO_TEST_*` hooks, 89 test file names with `pikko` | `desktop/docker`, `os/docker`, `core/docker` | 3,033 in the Docker test dirs; 3,763 in all `.sh`/`.py` | **B** (but they are the safety net, so they change in lockstep with the code they test) |
| 17 | File formats | User documents `.pikkodoc`, `.pikkosheet`, `.pikkoslides` (zip container with a JSON body), their MIME types, and 30 corpus files in `core/fidelity/corpus` | `core/pikko-doc`, `core/pikko-export`, `desktop/apps/office`, `core/fidelity` | 115 uses in 18 files | **U** (documents people saved) |
| 18 | Wire and crypto labels | Noise prologue `b"pikko-link/1"` in `core/pikko-link/src/noise.rs` and similar protocol strings between the phone, the relay and the agent | `core/pikko-link`, `plutos-relay` | a handful | **U** (a paired phone) |
| 19 | GitHub addresses | `github.com/pikkoos/pikko-os`, `api.github.com/repos/pikkoos/pikko-os/releases/latest` (the Mac updater and the USB tool), `pikkoos.github.io` (apt site, website), `pikkoos.org` (vendor URL in 4 polkit files). Partly covered by PR #52. | everywhere | 163 uses in 83 files | **I** |

## 2. The new name for each category

Short rule: `pikko` becomes `plutos`, `Pikko` becomes `Plutos`, `PIKKO_` becomes `PLUTOS_`, `org.pikkoos` becomes the new reverse-DNS prefix (below). The repository is already `plutos-operating-system/plutos-os`.

| # | Category | New name |
|---|---|---|
| 1 | Command | `plutos` (verbs unchanged: `plutos ask`, `plutos do`...) |
| 2 | Crates / binaries | `plutos-agent`, `plutos-ipc`, `plutos-link`, `plutos-shell`, `plutos-doc`... and `plutos_agent` in Rust. `agentd` keeps its name (no brand in it). `pikko-linkd` becomes `plutos-linkd`. |
| 3 | Debian | `plutos`, `plutos-os`, `plutos-os-image`, `plutos-system`, `plutos-branding`, `plutos-browser`, `plutos-labwc`, `plutos-live`, `plutos-shlibs`, `plutos-convert`; apt drop-in `52plutos-auto-updates` |
| 4 | systemd | `plutos-agentd.service`, `plutos-linkd.service`, `plutos-session.target`, `plutos-shell.service`, `plutos-lock*.service`, and so on, one-to-one |
| 5 | D-Bus | `<prefix>.Shell1`, `.Lock1`, `.Music1`... object paths `/<prefix as path>/Shell1`. Version suffix `1` stays: it is the interface version, not the product. |
| 6 | App ids | `<prefix>.Files`, `.Office`, ... and files `<prefix>.Files.desktop` |
| 7 | GSettings | `<prefix>.shell`, `.appearance`, `.privacy`... dconf path `/<prefix as path>/shell/` |
| 8 | Polkit | `<prefix>.bootctl`, `.convert`, `.installer`, `.snapup`, `.snapup.tonight` |
| 9 | Add-on ids | **No change for now** (section 3.9). New ids only when the project owns a domain. |
| 10 | Paths / secrets / env | `$XDG_RUNTIME_DIR/plutos/agentd.sock`, `~/.config/plutos`, `~/.local/share/plutos`, `~/.cache/plutos`, Mac `~/Library/{Caches,Application Support}/plutos`, `/usr/libexec/plutos`, `/usr/share/plutos`, `/usr/lib/plutos`, `/var/lib/plutos`, `/etc/plutos`. Secret items `application=plutos`, label `Plutos: <name>`, Mac keychain service `plutos`. Env `PLUTOS_*`. |
| 11 | apt | Files `plutos.sources`, `/etc/apt/keyrings/plutos.gpg`, `plutos-archive-keyring.gpg`; the site URI is the new Pages address. `Origin` and `Label` stay `Pikko` until the last step (section 3.11). |
| 12 | Homebrew | Formula `plutos` in `plutos-operating-system/homebrew-plutos` (people type `brew install plutos-operating-system/plutos/plutos`); the launchd service `brew services start plutos`; log `plutos-agentd.log` |
| 13 | Theme etc. | `themes/Plutos`, `os/grub/plutos`, `os/calamares/branding/plutos`, `plutos-boot-theme`, ISO `plutos-os-<version>-amd64.iso`, assets `plutos-<version>-<target>.tar.gz` |
| 14 | Strings | "Plutos" |
| 15 | Docs | Prose says Plutos. Names in code spans change with the code. Dated records stay (section 5). |
| 16 | Tests | `plutos` in names and `PLUTOS_TEST_*`; the old-name tests are kept as the compatibility tests (section 6). |
| 17 | File formats | New saves use `.plutosdoc`, `.plutossheet`, `.plutosslides`. The old three open and save in place for good. Optional, last (question 6). |
| 18 | Wire labels | **No change.** |
| 19 | Addresses | New org and repo names everywhere; the old addresses stay as mirrors for two releases (section 3.12) |

### The reverse-DNS prefix: a founder decision

Everything in rows 5 to 8 and the app ids in row 6 need a reverse-DNS prefix. The project owns no `plutos` domain yet (`pikkoos.org`, in the polkit files, was never owned either; it is just a string). Commonly free domains at last check: `plutosos.com`, `plutosos.app`, `plutosos.dev`, `plutosos.ai`, `plutos.io`, `plutos.in`. They are not registered by us, so this needs a purchase, which is the founder's.

| Option | Looks like | For | Against |
|---|---|---|---|
| **A. `org.plutos.*` (recommended)** | `org.plutos.Shell1`, `org.plutos.Files` | Short and readable in D-Bus, GSettings and file names. Same shape as today, so the change is one mechanical edit and every test pattern keeps its form. Nothing requires owning the domain: these ids never leave our own image and the Mac app, and we are not on Flathub or any store that checks ownership. | Implies `plutos.org`, which someone else may own. If that owner ever ships software with ids under `org.plutos`, an id could collide on a system that has both. Very unlikely on a closed OS image, but it is a name we do not hold. |
| B. `io.github.plutos_operating_system.*` | `io.github.plutos_operating_system.Files` | The form that Flatpak and GNOME projects use when they have no domain; it is honestly ours. | 36 characters before the name. Every D-Bus name, app id, schema and `.desktop` file gets long; dconf paths and logs get hard to read. Tied to GitHub and to the org's name, which we have just had to change once. |
| C. Reverse of a domain we buy: `com.plutosos.*` or `app.plutosos.*` | `com.plutosos.Files` | Correct and permanent, and we would own it. | Needs the purchase now; and the domain choice itself is not made. |

**Recommendation: A, `org.plutos.*`.** The reason is that the cost of this decision is the compatibility layer we are building anyway: it maps old id to new id once, and the same table can map `org.plutos` to a future domain with one more edit. So A does not lock us in the way it first seems. If the founder buys a domain before PR 6 (section 4), switch the prefix to C at no extra cost; do not change it after PR 6 ships. **Founder decision (question 2).** All names in this document use `<prefix>` where it matters; examples use `org.plutos`.

## 3. Compatibility and migration, category by category

The window: the old name keeps working for **two releases after the release that introduces the new one** (the "compat window"). Release numbers: R is the first release with the compat layer (section 4, PR 1, planned for 0.4.0), R+1 is the one that writes the new names, R+3 removes the old ones. The Mac and Ubuntu updaters move people one release at a time, so nobody skips the window except by staying off the updates for a long time; for them the fallback is the manual commands in the release notes.

### 3.1 The `pikko` command (row 1)

- The package ships `/usr/bin/plutos`. The old name `/usr/bin/pikko` stays as a **symlink** (Linux) or a second file in the formula (Mac), pointing to the same binary. The binary looks at `argv[0]`; when it is started as `pikko` it prints one line on stderr: `"pikko" is now "plutos". The old name works until <date>.` once per day at most (a stamp file in the cache dir), and **only when stderr is a terminal**, so scripts and the Terminal app's blocks are never polluted.
- Exit codes and output on stdout are the same under both names. Scripts keep working.
- Shell completions and the man page ship under both names. The Terminal app's danger-bar rules (`desktop/terminal`) match on the command name: both names are added.
- Removed in R+3.

### 3.2 Crates and binaries (row 2)

Cargo package names and Rust paths are internal: renamed in mechanical PRs, no shim. Only binaries that something outside the same package starts by name need care:

- `/usr/libexec/pikko/*` helpers are started by units, the shell and polkit. They move together with those, inside one package upgrade, so no shim (a package upgrade replaces all files at once).
- `/usr/bin/pikko-session-start` and `pikko-shellctl` (66 and 175 uses; they appear in scripts and support answers): the new names get `plutos-session-start` and `plutos-shellctl`; the old names are kept as symlinks for the window.
- The Wayland session file `pikko-preview.desktop` is what the greeter remembers as "the last session". Renaming it must not reset the choice. The greeter's remembered-session value is mapped old-to-new, and a stub `pikko-preview.desktop` with `NoDisplay=true` stays for the window.
- `agentd` is unchanged.

### 3.3 Debian packages (row 3)

For each old package name `pikko-X`, the new package `plutos-X` (same files, new paths) ships with:

```
Package: plutos-X
Provides: pikko-X (= ${binary:Version})
Replaces: pikko-X (<< <first-plutos-version>)
Breaks:   pikko-X (<< <first-plutos-version>)
```

and the **old name stays published as an empty transitional package** at a higher version than any earlier one: `Package: pikko-X`, `Depends: plutos-X`, `Section: oldlibs`, description "transitional package, safe to remove". With that, `apt upgrade` on an installed PC pulls in `plutos-X` and swaps the old one with no questions. `sudo apt install pikko` from an old README still works because the transitional `pikko` depends on `plutos`.

Details that need care:

- **Conffiles** (the apt drop-in `52pikko-auto-updates`, anything under `/etc/pikko`): moved with `dpkg-maintscript-helper mv_conffile`, so an edited file is kept and an unedited one is replaced. `pikko updates off` renames the drop-in to `52pikko-auto-updates.disabled`; that disabled state **must survive**. The postinst checks for the old `.disabled` name and creates `52plutos-auto-updates.disabled` instead of enabling the new one. This is easy to forget and silently turns auto-updates back on for someone who turned them off.
- The metapackage `pikko-os` (and `pikko-convert`, which converts an existing Ubuntu install) are the largest packages in dependency terms; their transitional versions need an apt simulation test (section 6).
- The apt drop-in's `Origins-Pattern` must list both `origin=Pikko,codename=stable` and, later, the new origin. See 3.11.
- Old transitional packages stay in the archive for the window plus one release, then are removed with a note in the release notes.
- The `Provides: labwc` line in `pikko-labwc` stays.

### 3.4 systemd units (row 4)

- Each new unit declares `Alias=<old name>` in `[Install]`. After `enable`, the old name resolves to the new unit, so `systemctl --user status pikko-agentd` and any support answer keeps working.
- Units that are **already enabled** on an installed system are enabled by symlinks that name the old unit. After the package swap those symlinks dangle. The new package's postinst runs, per old unit that was enabled, `systemctl enable <new>` (using `deb-systemd-helper` for system units, `systemctl --user --global enable` for user units), then `daemon-reload` and `try-restart`. This must be tested on a machine that has the old units enabled; a clean install will not show the bug.
- `After=`, `Wants=`, `WantedBy=` between units are rewritten with the units. Because both names resolve during the window, order of upgrade between packages does not matter.
- agentd restarts itself after an upgrade when idle (`selfrestart.rs`); the session target is not restarted mid-session. During the window the running old shell keeps using the old D-Bus names (3.5), so a person logged in during the upgrade sees no change until the next login.
- The Mac launchd service is created by `brew services` from the formula, not by us: see 3.12.
- Removed in R+3 (aliases and the stubs).

### 3.5 D-Bus names and paths (row 5)

- Services **own both names** for the window: the new name is the real one and the old name is requested as a second well-known name on the same connection, exporting the same interface at both object paths (`/org/pikkoos/Shell1` and `/org/plutos/Shell1`). zbus supports requesting several names on one connection; the object is served at two paths from one implementation.
- Clients try the new name first and fall back to the old one if the name has no owner. That covers a new app talking to an old shell during the upgrade-while-logged-in case. An old app talking to a new shell works because the old name is owned too.
- Interface names stay the same as the bus name (the `1` suffix stays), so introspection data exists twice. The XML under `desktop/apps/music/data/` (`org.pikkoos.Music1.xml`) is duplicated for the window, generated from one source.
- D-Bus activation files (`org.pikkoos.Music1.service` and similar) are installed under both names for the window, and the old one points at the same unit/exec.
- The session-bus `ShellLock1` and `Lock1` are security-relevant (the lock screen). The test that the lock is "covered" must pass under both names, and the polkit agent object path `/org/pikkoos/PolicyKit1/AuthenticationAgent` is registered under both.
- Test-only names (`ShellTest1`, `TerminalTest1`, `GreeterTest1`...) are renamed outright, no shim.
- Removed in R+3.

### 3.6 App ids and `.desktop` files (row 6)

This is the risky one for people, because the app id is the key for several things the person can see.

| Thing | What breaks if the id changes | Migration |
|---|---|---|
| Dock pins and the Apps grid order | pins are saved as app ids; the pin would point to nothing and vanish | the shell keeps a table `old id -> new id` and, **on first start, rewrites the saved pin list**, preserving order. Pins of ids not in the table are left alone. The old pin list is kept once as a backup file in the config dir. |
| Running apps at upgrade time | window `app_id` is the old one; the dock would show two icons for one app | the shell resolves `app_id` through the same table for the whole window, so an old-id window and a new-id window are the same app |
| Default apps (`mimeapps.list`, `pikko-mimeapps.list`) | the file types would fall back to another app (or none) | a first-start step rewrites `org.pikkoos.X.desktop` to `org.plutos.X.desktop` in the person's `~/.config/mimeapps.list`; the shipped `pikko-mimeapps.list` becomes `plutos-mimeapps.list` and the old one stays for the window |
| Saved window state, recents, notifications settings | keyed by app id | same table, applied when each app first starts |
| Made apps (`~/.local/share/applications/pikko-made-<id>.desktop`, with `StartupWMClass=org.pikkoos.MadeApp` and the key `X-Pikko-MadeApp=true`) | these are the person's own files; the id inside them is the old one | a first-start step rewrites **only files that carry that key**, as the launcher code already does for removal. The key is read under both names forever (cheap) and written under the new name |
| Web apps (`pikko-web-letter` icon, `X-Pikko-WebApp`) | same | same step, key read under both names |
| The old `.desktop` files in `/usr/share/applications` | a duplicate icon in the grid | the new package ships the new ones; the old ones stay as stubs with `NoDisplay=true` for the window, so launching by the old id (a saved shortcut, a script) still works and no duplicate shows |

An upgrade test with a pinned app, a default-app choice and one made app is required (section 6).

### 3.7 GSettings schemas (row 7)

A schema id is also the name of the person's saved settings in dconf (path `/org/pikkoos/shell/...`). A new schema id with a new path starts empty, so wallpaper, dock position, privacy and power choices would all reset.

- Ship **both** schemas for the window. First start of the new session runs a one-time copy: for every key in each old schema that has a value set by the person (not the default), write the same value into the new schema, then write a `migrated-<version>` marker in the config dir. Old values are not deleted until R+3 so a downgrade keeps the choices.
- The schema override `90_pikko.gschema.override` becomes `90_plutos.gschema.override` and sets the same defaults for the new schemas.
- Alternative considered: give the new schema id an explicit `path="/org/pikkoos/shell/"` so nothing needs copying. It works, but it leaves the old name in the person's dconf database for ever. Rejected, but cheap to fall back to if the copy has problems.
- The Settings app, the shell and agentd read through one helper, so the fallback read (new key, else old key) is in one place.

### 3.8 Polkit actions (row 8)

- Policy files ship with the new action ids, **and the old action ids stay defined** for the window with the same defaults, because code from the previous release (an old `pikko-snapup` timer, an old installer) asks for the old id.
- Rules files (`.rules`) that grant or deny by action id list both ids. Renaming a rules file changes nothing by itself; the content is what matters, and the polkit tests (`t_polkit_core.sh`, `real_helper.rs`) must run once per id.
- Removed in R+3.

### 3.9 Firefox add-on ids and the GNOME extension id (row 9)

**Recommendation: keep `browser@pikkoos.org` and `theme@pikkoos.org`.** An add-on id is an opaque string chosen by us; Firefox never shows it and never looks the domain up. Changing it makes Firefox treat the new add-on as a different add-on: the old one is uninstalled when `policies.json` stops listing it, the add-on's saved data (`storage.local`) is lost, and it needs a new signed build from `sign-addons.yml`. The native-messaging host's `allowed_extensions` must list the id, so an id change also needs both ids listed during the window. All of that for a string nobody reads.

What does change:
- The native-messaging host **name** `org.pikkoos.browser_host` and its manifest filename become `org.plutos.browser_host` (the add-on asks for the host by name). Both manifests are installed for the window, both listing the same id(s).
- The add-on's visible name and description say Plutos (a display change, not an id change).
- The theme add-on has no data; if the founder wants it renamed anyway, it is the cheaper one to change, but no benefit.
- When the project owns a domain, a one-time id change can happen on its own, and is then a separate plan.
- The GNOME extension (`pikko@pikkoos.github.io`) was shelved and only appears in the shelved design doc. Nothing ships. If it is ever built it gets a Plutos id; nothing to migrate.

### 3.10 Runtime, config, data and cache paths; secrets; env vars (row 10)

**Sockets and runtime dirs (tmpfs, per login).** The new daemon listens on `$XDG_RUNTIME_DIR/plutos/agentd.sock` and **also** on the old path (a second listener on the same handler, or a symlink). Clients (CLI, shell, apps, `plutos-linkd`) try the new path then the old. Old clients keep working against a new daemon and the other way round during the upgrade. Nothing persists, so no migration; removed in R+3. The Mac socket lives in `~/Library/Caches/plutos/` with the same pair of paths.

**Config, data and cache dirs (persistent).** On first start the new code runs a **move**, not a copy:

1. If the new dir does not exist and the old one does: `rename(old, new)` (same filesystem, atomic), then create `old -> new` as a **symlink** so an older binary (downgrade, or a straggler process) still finds its files.
2. If both exist (the person ran both versions): the new one wins, the old one is left alone, and a one-line note goes in the log. Nothing is overwritten and nothing is deleted.
3. Never move a dir while another process holds a lock in it: agentd does it before it opens its stores; the CLI and the shell never move, they only read through the same fallback helper (`new, else old`).
4. Anything in these dirs that stores **absolute paths** (the undo manifests in the staging folder, the journal index planned in the agent-mode design, standing-job files, the phone-pairing state) is checked: manifests must keep working after the move. Where they hold absolute paths, either the symlink covers them (they resolve through it) or they are rewritten in the same step. This is the main thing the move test must prove: **undo of a change made before the upgrade still works after it**, and so does an unfinished Review card.
5. System dirs (`/usr/libexec/pikko`, `/usr/share/pikko`, `/usr/lib/pikko`) are package files and move with the package. `/var/lib/pikko` and `/etc/pikko` are moved by the package's postinst (conffiles by `mv_conffile`).

Mac: the same move for `~/Library/Application Support/pikko` and `~/Library/Caches/pikko`, done by agentd on first start.

**Secret-store items.** Linux items carry `application=pikko`, `name=<n>`, label `Pikko: <n>`. Mac keychain items use service `pikko`. **Migrate on read:** a lookup tries the new attributes; on a miss it tries the old; on a hit it writes the new item (label `Plutos: <n>`), reads it back to verify, and keeps the old item until R+3 (so a downgrade still has its keys), where a cleanup step deletes the old items. Never print values in logs. On the Mac, a keychain item written by one binary can prompt when a differently signed binary reads it; reading `pikko` items from the new binary must be tried on a real Mac to make sure no unexpected prompt appears (hardware checklist). If it prompts, the one-time migration message says why.

**Env vars.** One helper reads `PLUTOS_<NAME>` and, if unset, `PIKKO_<NAME>`, for the variables a person or an installed unit could set (the production ones: `PIKKO_VERSION`, `PIKKO_NO_FIRST_RUN`, the XDG-style overrides, the terminal variables `PIKKO_TERMINAL*` that the Terminal app exports into the shell, and similar). The Terminal exports **both** names into child shells for the window, because a person's `.zshrc` may test `$PIKKO_TERMINAL`. The `PIKKO_TEST_*` hooks and other variables set only by our own scripts are renamed outright with no fallback. CI secret names (`PIKKO_APT_SIGNING_KEY`, `PIKKO_IMAGE_SIGNING_KEY`) are GitHub secrets: renaming means the founder re-creating them in the store, so they stay as they are until he chooses to (question 7); the workflows can map them to new variable names meanwhile.

### 3.11 apt suite and keyring file names (row 11)

- The sources file: `plutos.sources` is shipped by `plutos-os-image` with the new address. The old `pikko.sources` is a conffile; the new package removes it with `rm_conffile` **only if unmodified**, and rewrites its `URIs:` line if the person edited it. The old file name must keep working during the window (a person's own tooling may drop a file with that name), so nothing in the code may assume the old file is gone.
- The keyring: ship `/etc/apt/keyrings/plutos.gpg` and leave `/etc/apt/keyrings/pikko.gpg` in place for the window (it is the same key); the sources file in each name points to its own. The key itself does **not** change, so there is no trust re-establishment.
- **`Origin: Pikko` and `Label: Pikko` in the Release file do not change in this plan.** When a repository's Origin or Label changes, apt stops with "Repository ... changed its 'Origin' value" and wants a confirmation; unattended-upgrades fails the same way, silently. The unattended-upgrades pattern `origin=Pikko,codename=stable` would stop matching. If the founder wants the Origin changed, it is its own two-step: first a release whose drop-in lists both `origin=Pikko` and `origin=Plutos`, then (a release later) the site publishes the new Origin, and installed machines need `apt-get update --allow-releaseinfo-change` logic in the updater. Recommended: leave it as `Pikko`, an internal string.
- The suite name `stable` and the component `main` do not change.
- The archive's keyring file is published under both names (`pikko-archive-keyring.gpg`, `plutos-archive-keyring.gpg`) because the README and old guides link to the old one.
- And the address problem of section 0.1.

### 3.12 Homebrew, the Mac updater and the old GitHub org (rows 12 and 19)

What exists on an installed Mac: the tap cloned at `<brew prefix>/Library/Taps/pikkoos/homebrew-tap`, the formula `pikko`, the launchd service from `brew services start pikko`, and an agentd that every ~6 hours asks `api.github.com/repos/pikkoos/pikko-os/releases/latest` and, when newer, runs `brew upgrade pikkoos/tap/pikko` (`core/pikko-agent/src/updates.rs`, constant `FORMULA`).

The tap repo is already renamed. Git redirects, so the old clone keeps pulling from the new repo; that works today, as long as the old name is not claimed by someone else (section 0.2).

**The chain that must not break:** the *old* agentd is the one running `brew upgrade pikkoos/tap/pikko`. If the formula is renamed in the tap before that agentd knows, the command may fail or do nothing, and the Mac stops updating with no message. So the order is:

1. **PR 1 (release R, compat layer): the updater stops hard-coding the formula.** It asks Homebrew what is installed (`brew list --full-name`, `brew info --json`) and upgrades whichever of `pikkoos/tap/pikko`, `<tap>/pikko`, or `<tap>/plutos` is installed, taking the tap name from what Homebrew reports. The release check URL keeps working (301 from the old address to the new one, followed). The same release makes agentd, on first start, do a **one-time idempotent step: point the tap clone's git remote at the new address** (`git -C <tap dir> remote set-url origin https://github.com/plutos-operating-system/homebrew-plutos`), so a Mac no longer depends on the redirect or on the old org name. The local tap name stays `pikkoos/tap` on that Mac, and that is fine: brew does not need the local name to match the remote.
2. **PR 2 (tap repo, after R is published and has had time to spread, about two release cycles; the Mac check shows the share of Macs at R or later in the release download counts):** in the tap, add `plutos.rb`, keep `pikko.rb` as an alias (`Aliases/pikko -> ../Formula/plutos.rb`), and add `formula_renames.json` with `{"pikko": "plutos"}`. `formula_renames.json` is what makes `brew upgrade` on an installed `pikko` migrate the installed keg to `plutos` (brew moves the Cellar entry and the launchd service). The formula installs `bin/plutos` and `bin/pikko -> plutos`, and its `service` block keeps working, with the log file renamed. `caveats` tells people to run `brew services restart plutos` if their launchd label changed.
3. **Mac installed before R** (they never got the new agentd): their agentd runs `brew upgrade pikkoos/tap/pikko`. This resolves through `formula_renames.json` and the alias. **Must be tried on a real Mac with a 0.3.0 install before PR 2 is merged** (hardware checklist). If it fails, the fallback is to keep `pikko.rb` as a real, still-updated formula for one more release (a stub that installs the same tarballs), and only then add the rename.
4. The updater's release check keeps accepting both the old and the new asset names (`pikko-<v>-<target>.tar.gz`, `plutos-<v>-<target>.tar.gz`); the release workflow publishes **both** asset names for the window (the second is a copy, a few MB per release).
5. **Tap name on installed Macs.** They stay on `pikkoos/tap` locally. Moving the local tap to `plutos-operating-system/plutos` means `brew untap` (which refuses while a formula from it is installed) and a reinstall, which stops the service for a moment. Not worth doing silently. Recommendation: do **not** move installed Macs automatically; leave them on the local name, with the remote fixed in step 1. New installs use `brew install plutos-operating-system/plutos/plutos` and `brew tap plutos-operating-system/plutos`. The release notes carry the manual `brew untap`/`tap` commands for anyone who wants a tidy install. Question 4.
6. **The `bump-tap` release job** (`release.yml`) and the deploy key: the key was created for the old repo name; GitHub keeps deploy keys through a rename, but the `HOMEBREW_TAP_DEPLOY_KEY` secret and the `homebrew-tap` environment names are founder-side settings. `bump-formula.sh` and its tests change with the formula (`pikko-0.2.0.rb`, `pikko-0.3.0.expected.rb` test data get new-name twins; the old data stays as the test that old formulas still parse).

**Holding the old org name.** Hold `pikkoos` as an org (free) for as long as any Mac or PC could still talk to an old address. As said in 0.2, claiming it may end the old-name redirects, so the plan has a safety net: right after claiming, check the redirects; if they stopped, create mirror repos `pikkoos/homebrew-tap` (the tap, pushed by `bump-tap` as a second target), `pikkoos/pikko-os` (release assets, so the updater's check returns something valid), and `pikkoos/pikkoos.github.io` (the apt site, the fix for 0.1). Nothing is published there that is not also in the new place. After the window, archive them.

## 4. The order of PRs

All PRs go into `integration-0.4.0` (or its successor), are small, and each passes CI on its own, including the old-name compatibility tests.

**When it starts:** after the in-flight work has merged: **#48** (installer and testing channel), the **phone-control Settings PR**, the **agent-mode stack #43, #44, #46**, **#50** (dock fix), **#51** (relay move) and **#52** (address updates). Why:

- The rename touches 1,397 files. Every open PR that edits a line containing `pikko` (almost every PR; the agent-mode stack alone touches `core/pikko-agent`, which is the crate with the most occurrences) would conflict, and a conflict in a rename is not a three-line fix: a rebase has to re-apply the rename to the other branch's new lines.
- #48, #50, #52 and the Settings PR touch the exact files the compat layer touches (installer and package scripts, the shell dock, the update addresses, `desktop/apps/settings`).
- #51 and #52 change addresses and org names; the rename inventory must be taken after them or it is wrong. (I counted from the current head; recount at the start of PR 1.)
- Tests: the in-flight PRs bring new tests with `pikko` names. They land first, then the rename moves them with everything else.
- Releases: the compat layer (PR 1) is the one piece that is **better early**, and it is additive, so it can go in as soon as the list above has merged, and into 0.4.0 itself, so that 0.4.0 installs already know the new names before 0.5.0 writes them.

Sequence (R = release with PR 1; the rename itself ships in R+1):

| PR | What | Release | Notes |
|---|---|---|---|
| 0 | This design doc | - | docs only |
| 1 | **Compat layer, no renames.** One small crate or module for: path fallback and the first-start move, env-var helper, secret migrate-on-read, id-mapping table, socket listen-on-both, updater that discovers its formula and fixes the tap remote. No name is changed; all new code is exercised by tests that pass both names. | R (0.4.0) | Additive. Safe to merge. This is the step that makes the rest possible. |
| 2 | Homebrew tap: `plutos` formula, alias, `formula_renames.json`; `bump-tap` pushes both | tap repo only, after R has spread | In the tap repo, not this one. Tried on a Mac before merge. |
| 3 | Mechanical: crate and Rust names in `core/` (`pikko-agent` -> `plutos-agent` and so on), no behaviour change | R+1 | Cargo only; binaries keep old names this PR. |
| 4 | Mechanical: same for `desktop/` and `os/` crates | R+1 | One PR per top-level dir to keep each reviewable. |
| 5 | Binary names and the CLI: `plutos` binary, `pikko` symlink with the one-line notice | R+1 | Tests that `pikko` still runs and prints the same stdout. |
| 6 | Debian: new package names, transitional old ones, conffile moves, the apt drop-in | R+1 | Apt simulation test (section 6). |
| 7 | systemd units with `Alias=` and the postinst re-enable | R+1 | Test with old units enabled. |
| 8 | D-Bus names and paths, own both | R+1 | Session tests under both names. |
| 9 | App ids, `.desktop` files, GSettings schemas, polkit actions, with the first-start migrations (pins, mimeapps, made apps, dconf copy) | R+1 | The largest risk for people. Reviewed alone. Prefix decision (question 2) must be made before this PR. |
| 10 | Paths on disk: config/data/cache move, system dirs, the Mac dirs | R+1 | Uses PR 1's helper. |
| 11 | Theme, GRUB, Plymouth, Calamares branding dirs, boot theme package, ISO and release-asset names (both asset names published) | R+1 | Image tests (`t_identity.sh` and the others). |
| 12 | User-visible strings and the README/website copy; `PIKKO_*` test hooks to `PLUTOS_TEST_*` | R+1 | Mostly mechanical; needs eyes on every string a person reads. |
| 13 | Docs: prose in READMEs and living docs. Dated records untouched. | R+1 | See section 5. |
| 14 | File formats: `.plutosdoc` family for new saves (only if the founder agrees, question 6) | R+2 | Old formats open and save in place forever. |
| 15 | Removal, one PR per shim (CLI symlink, unit aliases, D-Bus second name, old polkit ids, socket listener, path symlinks, old schemas, old secret items, transitional packages, old asset names): each its own PR so a problem is one revert | R+3 | Only after the download and update numbers show nearly all installs are at R+1 or later. |

If any PR from 3 on turns out not to be green on its own with the old name, the PR is split, not merged red.

## 5. What stays `pikko` on purpose

| Stays | Why |
|---|---|
| **Git history, old tags, old releases and their asset names** | They are the record, and old installs (and the Mac updater of 0.3.0) read them. Rewriting is not possible and not wanted. |
| **Dated design docs and plans** in `docs/design` and `docs/plans` (about 3,200 occurrences) | Each is a record of a decision at a date, written in the words of that day. Editing them makes the record untrue. New text says Plutos. A one-line note at the top of the docs index says "older documents say Pikko" (and `2026-12-13-agent-mode.md` already says it). |
| **The Noise prologue `pikko-link/1`** and any other cryptographic label | It is part of the key derivation. Changing it makes every paired phone fail to connect with no recovery except pairing again. It is never shown to anyone. |
| **The Firefox add-on ids** (`browser@pikkoos.org`, `theme@pikkoos.org`) | Section 3.9: opaque ids, with user data and a signature attached. |
| **Release `Origin: Pikko` / `Label: Pikko`** and the unattended-upgrades pattern | Section 3.11: changing it needs a confirmation on every installed PC. |
| **The apt key and the suite name `stable`** | No trust change. |
| **Old document extensions** `.pikkodoc`, `.pikkosheet`, `.pikkoslides` | People's files. They open for ever. Only new saves may get the new extension (question 6). |
| **The `agentd` name** | It has no brand in it. |
| **`in.pikko.*` ids in `core/pikko-appsrc/tests/fixtures`** | A third-party AppStream fixture, not our id. |
| **CI secret names** (`PIKKO_APT_SIGNING_KEY`, `PIKKO_IMAGE_SIGNING_KEY`, `HOMEBREW_TAP_DEPLOY_KEY`) | Founder-side settings; the workflows map them. |
| **The old names themselves during the compat window** | That is the point: an installed system keeps working. They go in PR 15. |
| **Compatibility tests and fixtures with old names** (old formulas, an old `pikko.sources`, old config dirs) | They are the proof the migration works. |

## 6. Risks and tests

### What can break, ranked

1. **Installed PCs and Macs stop getting updates** (0.1, 0.2, 3.12). This is the one that strands people with no way back except a manual fix. It is the reason for readers-first and for the mirrors.
2. **Settings, pins and defaults reset** (3.6, 3.7): not data loss in the files, but the person sees a different desktop. Visible, annoying, fixable by the copy step.
3. **Lost API keys** (3.10): migrate-on-read keeps the old item; a bug here costs a re-entry.
4. **A unit enabled by an old symlink never starts** (3.4): the session would come up without agentd, or without the lock fallback. The lock fallback unit is security-relevant: a missing lock is worse than a missing app.
5. **Polkit or lock paths silently stop granting or denying** (3.5, 3.8).
6. **Undo and Review cards of work done before the upgrade** (3.10, point 4).
7. **A renamed id quietly stops matching somewhere that compares strings** (the dock's pin matching, the Terminal's command checks, `allow.rs` in the phone link). Mitigation: a repo-wide test that fails when a source file contains an old name that is not on an explicit allow-list file.

### Existing tests that will catch breakage

| Area | Tests (and what they catch) |
|---|---|
| Images | `os/docker/image-tests` (`t_identity.sh` checks the sources file text and the identity files; every image test names packages, units and paths), the image build (`image.yml`), `os/docker/release-package-test.sh`, `os/docker/install-tests`, `convert-tests`, `snapup-tests`, `usb-tests`, `emulation` |
| Session | `desktop/docker/session-tests` (including `t_polkit_core.sh`), `desktop/docker/rig` (the polkit mock, `polkit_begin.py`), `cc-tests`, the shell/lock/greeter Rust tests, the D-Bus test names `ShellTest1`, `LockTest1` |
| Apps | `desktop/docker/app-tests` (`t_files_bin.sh`, `t_calculator.sh`, `run-selftest.sh`...), `settings-tests`, `apps-package-test.sh`, `firefox-test.py` (add-on ids, policies, native-messaging host) |
| Packages | `core/docker/package-test.sh`, `core/packaging/release/*-test.sh` (apt site build, phasing, tag check), `core/packaging/brew/*-test.sh` (formula bump and verify) |
| Updater | `core/pikko-agent/tests/updates.rs` (the formula name and the release URL are asserted there; they change on purpose) |
| Attribution and hygiene | `core/docker/no-attribution.sh`, `workflow-test.sh` |

### Tests to add (these do not exist; they are what makes the rename safe)

1. **An upgrade test in a container: install the 0.4.0 package set, create state, upgrade to the first rename build, assert.** State to create before: a config dir with a standing job and an undo record, a made app file, a pin list, a changed GSettings value, a stored secret, the apt drop-in disabled by `pikko updates off`, old units enabled. Assert after: everything is at the new place and the old names still answer (`pikko` runs and says the one-line note only on a terminal, `systemctl status pikko-agentd` works, D-Bus old name answers, the old socket answers, the old config path resolves), the disabled drop-in is still disabled, an undo made before the upgrade still works, the pin list and the default apps are intact, the secret reads.
2. **Downgrade test:** the symlinks and kept old items let the old build start on the new state.
3. **Both-names tests:** each shim has a test that fails if it is removed early (so PR 15 removes the test with the shim).
4. **A "no stray old name" check** with an allow-list file, run in CI after PR 12.
5. **apt simulation:** `apt-get -s dist-upgrade` on an old install with the new archive: no removals of `pikko-os`, `pikko-convert`, the session; transitional packages pull the new ones.
6. **Mac updater tests** with a fake `brew` (the test harness already fakes it): installed `pikko` in `pikkoos/tap`, installed `plutos` in the new tap, both upgrade; the tap-remote fix is idempotent and does nothing when the remote is already new.
7. **The 0.3.0 Mac chain** (hardware, below), because a fake brew cannot show what real Homebrew does with `formula_renames.json`.

### Hardware test checklist

On a real machine with a **0.3.0 or 0.4.0 install made before the rename** (keep one of each kept on purpose; do not start from a fresh install):

Ubuntu PC
- [ ] Before upgrade: note pinned apps, wallpaper, dock position, a default app, a stored API key, a standing job, the phone pairing, auto-updates on and then off.
- [ ] `sudo apt update` works from the new address (and, if the old PCs rely on the mirror, from the old address).
- [ ] `sudo apt upgrade` finishes with no prompt about a changed Origin, no removed package that matters.
- [ ] After the upgrade the open session still works until logout (no blank screen, no missing dock).
- [ ] Log out and in: dock pins and their order, wallpaper, defaults, privacy and power settings are all as before.
- [ ] The Review card of a job done before the upgrade still undoes.
- [ ] The API key is still found; no prompt for it again; the phone is still paired and connects.
- [ ] `pikko ask ...` still works and prints the notice on a terminal only; `plutos ask ...` works; a script calling `pikko` gets clean output.
- [ ] `systemctl --user status pikko-agentd` and `plutos-agentd` both work; the lock screen locks; the lock fallback unit is present and enabled.
- [ ] `sudo plutos updates off` then upgrade: it stays off after the next upgrade.
- [ ] Firefox: the add-on still loads, the page summary still works, the theme is still on.
- [ ] A made app still starts from the grid and the dock; its window has one icon.
- [ ] Boot menu (GRUB theme), boot splash, the lock and sign-in screens, the installer branding show Plutos and look right.
- [ ] Snapup: the nightly timer still fires, the boot guard still arms, a deliberate failed boot still rolls back.
- [ ] Downgrade by package to the old build on this state and confirm it starts.
- [ ] Convert (`pikko-convert` to `plutos-convert`) on a plain Ubuntu VM still works, and an already converted PC upgrades.

Mac
- [ ] A Mac with `brew install pikkoos/tap/pikko` of 0.3.0 and the service running: wait for or force the update check, watch it end at the new version with the service running and the keychain items still readable **with no prompt**.
- [ ] A Mac with a 0.4.0 (R) install: the tap remote is changed once; run twice and nothing happens the second time.
- [ ] `brew upgrade pikkoos/tap/pikko` by hand after the formula rename: succeeds; `brew list` shows `plutos`; `pikko --help` and `plutos --help` both run; `brew services list` shows one service, started.
- [ ] A new install with `brew install plutos-operating-system/plutos/plutos` works and starts at login.
- [ ] The config, cache and Application Support dirs moved, with the symlink, and the socket answers on both paths.
- [ ] After holding the old org: `git ls-remote` on the old tap address, and the old releases API address, answer (redirect or mirror).

## 7. Open questions for the founder

Each has a recommended answer. Questions 1, 2 and 3 should be answered before PR 1 is merged.

1. **The old apt address is already dead for installed PCs (section 0.1). How many installed PCs are there that you cannot reach by hand?** Recommended: **claim the org `pikkoos` and publish the apt site there as a mirror for two releases**, and tell the few reachable testers to run the two new README commands. If every installed PC is yours or a person you can message, skip the mirror.
2. **Reverse-DNS prefix: `org.plutos.*`, `io.github.plutos_operating_system.*`, or a prefix from a domain you buy?** Recommended: **`org.plutos.*`**; switch to a purchased domain's prefix only if you buy it before PR 9. Domains commonly free at last check: `plutosos.com`, `.app`, `.dev`, `.ai`, `plutos.io`, `.in`. Buying one is yours (and does not block anything).
3. **Hold the old `pikkoos` org name?** Recommended: **yes, now**, and let me check the redirects right after (section 0.2). It is a founder console step, free.
4. **Installed Macs: move them to the new tap name automatically?** Recommended: **no.** Fix their tap remote silently, leave the local tap name, put the manual steps in the release notes.
5. **When does the rename ship?** Recommended: **PR 1 (compat layer) in 0.4.0, the names themselves in 0.5.0, removal of the old names in 0.7.0** (two releases after 0.5.0). Not the rename in 0.4.0: the phone control and agent mode are already a big release for the 30 or so people using it.
6. **File extensions `.pikkodoc`, `.pikkosheet`, `.pikkoslides`:** Recommended: **new files use `.plutosdoc`, `.plutossheet`, `.plutosslides`; old ones open and save in place for ever, and no file is renamed for anyone.** Alternative: keep the old extensions. They are visible in file names and the Files app, so it is a product choice.
7. **CI secret names (`PIKKO_APT_SIGNING_KEY` and the others):** Recommended: **leave them**, since renaming means you re-creating them in the store, with no user benefit.
8. **Add-on ids:** Recommended: **keep `@pikkoos.org`** (section 3.9). Revisit only when you own a domain.
9. **apt `Origin`/`Label`:** Recommended: **keep `Pikko`.** If you want it changed, it is a separate two-step plan.
10. **When are the old names removed?** Recommended: **two releases after the names change, and only once the downloads and update checks show nearly all installs are on the new release.** I would rather keep an old name an extra release than strand a PC.
11. **Does PR #52 ("address updates") cover the sources file, the README, the Mac updater address and the release workflow?** I could not tell from the outside. Recommended: **make it cover them, so PR 1 starts from clean addresses.**

## 8. What this PR does not do

It changes no code, no workflow, no package, and creates no repo or org. Every step in section 4 is its own PR; the founder-side steps (the org name, the domain, secrets, a Mac and a PC for the hardware test) are listed in section 7 and the checklist.
