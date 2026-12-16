# Deadlock Custom Mod Manager (DCMM)

A desktop mod manager for Valve's **Deadlock**: browse GameBanana, install and
update mods, order them, switch between profiles, and start the game modded or
vanilla. Built with Tauri 2 (Rust) and React + TypeScript.

DCMM is an unofficial community tool. It is not affiliated with or endorsed by
Valve, GameBanana, or any other mod manager.

![Dashboard](docs/screenshots/dashboard.png)

| | |
|---|---|
| ![Mods Store](docs/screenshots/browse.png) | ![Mods Library](docs/screenshots/library.png) |
| ![Crosshair](docs/screenshots/crosshair.png) | ![Themes](docs/screenshots/themes.png) |

The screenshots show the interface with sample data (see [Tests](#tests)).

## Contents

- [What it does](#what-it-does)
- [Look and layout](#look-and-layout)
- [Automatic updates](#automatic-updates)
- [What it does not do](#what-it-does-not-do)
- [Build and run](#build-and-run)
- [How it works](#how-it-works)
- [Where things are stored](#where-things-are-stored)
- [Logs](#logs)
- [Troubleshooting](#troubleshooting)
- [Project layout](#project-layout)
- [Tests](#tests)
- [Status](#status)
- [References](#references)
- [License](#license)

## What it does

**Mods**

- Browse and search Deadlock mods and sounds on GameBanana, filter by
  GameBanana's categories and sub-categories, sort by newest, updated, likes or
  views. Mature content is blurred or hidden (setting).
- Install with one button: download queue with progress, cancel and retry.
  Archives (`.zip`, `.7z`, `.rar`) and bare `.vpk` files are supported, also by
  drag and drop, "Add mod files", or "Open with".
- Library with load order (drag, or the arrow buttons), search and filters,
  enable or disable per mod, rename, hero tag, notes.
- Mods that ship several VPKs are recognised: alternatives ("variants") are
  listed so you choose which one is active.
- Conflict detection: DCMM reads the file list of every VPK and tells you
  which mods replace the same game files, and which one wins.
- Update checks against GameBanana, "Update all", and a backup of the
  previous version of a mod that you can restore. An update keeps the mod's
  place in the load order, and a name or hero you set yourself.
- Hero skins page: one look per hero; picking a skin switches the hero's other
  skins off.
- VPKs you copied into `addons` by hand are left alone, or can be imported.

**Profiles**

- Any number of profiles, each with its own enabled mods and load order.
  Switching a profile re-applies the game folder.

**Game**

- Finds Deadlock through Steam (registry, default folders,
  `libraryfolders.vdf`), or you choose the folder.
- Patches `gameinfo.gi` so the game loads the `addons` folder, re-checks it
  before every modded launch (game updates reset the file), and removes
  exactly its own lines again for "Launch without mods".
- "Launch modded" / "Launch without mods" through Steam, with your launch options.
- Crosshair editor with live preview, presets and shareable codes; applied
  through a managed block in `autoexec.cfg`.
- `autoexec.cfg` editor that keeps your own lines and DCMM's blocks apart.
- Snapshots of the `addons` folder that can be restored.

**Extras**

- Server list: save community server addresses, see name, map, players and
  ping (Source `A2S_INFO` query), join through Steam.
- Hero statistics (win and pick rate by period and rank) and recent patch
  notes from the community Deadlock API.
- 8 built-in themes, a theme builder, and import/export of themes as JSON.
- `dcmm:` install links (see [Install links](#install-links)).
- A log file that records what the app does and every error.

## Look and layout

DCMM follows the layout of
[Deadlock Mod Manager](https://deadlockmods.app) (DMM) 2.3.0, which it was
compared with side by side on Windows:

- **Its own window frame.** The title bar holds the profile chip on the left
  and "Launch without mods", "Launch modded", an "Apply" button while changes
  are waiting, and the window buttons on the right. Drag the window by it;
  double-click to maximise.
- **Sidebar** with the same groups: *General* (Dashboard, Downloads, Settings),
  *Mods* (Mods Library with the number installed, Mods Store), *Custom
  Servers* (Server Browser), *Customization* (Crosshairs, Hero Skins, Stats).
  "Collapse menu" shrinks it to icons.
- **Status bar** at the bottom: small indicators for the game, the mod switch
  and the enabled mods (hover for the words; anything that needs attention is
  written out), and "Check for Updates" on the right.
- **Dashboard**: a large banner that rotates through the most liked mod of
  each big GameBanana category, counters (installed, updates, in queue),
  "Browse by Hero", and a "Popular in ..." row for the largest categories.
  Game folder state and patch notes follow below.
- **Mods Store**: Mods / Sounds tabs, search, category and sort, and cards
  with a picture, name, author, likes, views, date and an install button
  (a switch once the mod is installed).
- **Mods Library** as cards or as a list (the list is where you drag to
  reorder), **Downloads** with All / Active / Completed / Failed.
- **Settings** has its own list on the left: Game, Autoexec.cfg, Mods,
  Application, Themes, Backups, Logging, Information. The autoexec editor and
  the theme builder live there, as in DMM.
- **Nocturne**, the default theme, uses DMM's night-blue surfaces, periwinkle
  buttons and pale-blue selection, with a faint pattern behind the pages
  (Settings > Application switches it off). The other themes are still there.

What is deliberately not the same: DCMM keeps its own name and logo, the
pattern and all code are its own (DMM is GPL-3.0, DCMM is MIT), and the fonts
are the open-licensed Geist and Fraunces instead of DMM's display font. DMM
features DCMM does not have are listed under
[What it does not do](#what-it-does-not-do).

## Automatic updates

DCMM keeps itself up to date. A copy that was installed with the setup
program on Windows:

1. looks for a newer version about 20 seconds after it starts and every six
   hours while it runs;
2. downloads the new setup program in the background and checks it (see
   below); the status bar then says "DCMM x.y.z installs at next start";
3. installs it the next time you start DCMM. The start takes a second or two
   longer, DCMM opens in the new version and says "DCMM was updated from ...".

Settings > Application has the switch ("Update DCMM automatically", on by
default), the current state, "Check for a new version", and "Restart and
install now" for when you do not want to wait.

Copies that were not installed by the setup program (a
[portable copy](#portable-mode), a development build, Linux, macOS) only
announce a newer version; they never run an installer over themselves.

**Where updates come from.** The `updates` branch of
<https://github.com/ZHUM-REPO/dcmm> holds `latest.json` (version, size and
SHA-256 of the installer, and a signature) and the installers. The updater
talks to `raw.githubusercontent.com` only and follows no redirects.

**Why this is safe.** Every release is signed with an Ed25519 key whose public
half is built into the program. DCMM installs a file only if

- the signature over version, checksum and size matches that key,
- the installer lies at the published location and has the expected name,
- the downloaded file has exactly that size and SHA-256 (checked after the
  download and again right before it is started),
- its version is higher than the running one.

Someone who controls the download location or the connection, but not the
private key, cannot make DCMM install anything. An update that fails to
install is tried twice and then dropped, so a broken download can never keep
DCMM from starting; the log says what happened.

**Limits.** If DCMM is started through a `dcmm:` link or with a mod file
while an update is waiting, that start installs the update and the link or
file is not carried over; open it again. A check that fails (no connection)
is repeated after six hours or at the next start. "Check for Updates" in the
status bar is about mods; DCMM's own check is in Settings > Application.

**Trying it out by hand.** Download the newest `DCMM-<version>-setup.exe` from
the `updates` branch and run it; from then on that copy updates itself.

## What it does not do

DCMM was written from scratch after looking at what
[Deadlock Mod Manager](https://deadlockmods.app) offers. These parts of that
application are **not** in DCMM:

- 3D preview of skins, and "Mod Foundry" (importing a model to make a skin).
- Accounts and sync, plugins, Discord presence, match history, favourites,
  collections and the region/server picker.
- The "Performance" page (community performance configs written into
  `gameinfo.gi`), community crosshair presets, WiPs, and the locally synced
  GameBanana catalogue with its hero filter. DCMM asks GameBanana directly, so
  cards show likes and views instead of download counts.
- A hosted server directory: the server page is a list you maintain yourself.
- Per-hero crosshairs (the game's `citadel_hero_settings.lst`); DCMM sets one
  global crosshair through `autoexec.cfg`.
- Sharing profiles as a file or code.
- GameBanana's "1-Click Install" buttons do not open DCMM, because those
  buttons only exist for mod managers registered with GameBanana.

Deadlock Mod Manager is licensed under GPL-3.0. DCMM contains none of its code.

## Build and run

### Requirements

| | Windows 10/11 | Linux |
|---|---|---|
| Node.js | 22 LTS or newer (20.19+ also works) | same |
| Rust | current stable, via [rustup](https://rustup.rs) (MSVC toolchain) | current stable |
| Compiler | "Desktop development with C++" from the Visual Studio Build Tools | `build-essential` |
| Web view | WebView2 (part of Windows 10/11) | WebKitGTK 4.1 |

Linux packages (Debian/Ubuntu names):

```bash
sudo apt install build-essential curl file libwebkit2gtk-4.1-dev libxdo-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

The full list for other distributions is in the
[Tauri prerequisites](https://tauri.app/start/prerequisites/).

### Commands

```bash
npm install            # once

npm run tauri dev      # run the app with live reload
npm run tauri build    # build the installer
```

`npm run tauri build` writes the result to `target/release/bundle/`:

- Windows: `nsis/Deadlock Custom Mod Manager_<version>_x64-setup.exe`
- Linux: `deb/`, `rpm/` and `appimage/`

The first build compiles a few hundred Rust crates and takes several minutes.

### Windows installer without Tauri's bundler

`packaging/windows/` holds a second way to make a setup program: a plain
[NSIS](https://nsis.sourceforge.io) script that packs an already built
`dcmm.exe`. It needs only `makensis`, so it also works on Linux after a
cross-build, where Tauri's bundler cannot fetch its helper plugin.

```bash
npm run build                                                    # the interface (dist/)
cargo build --release -p dcmm --features tauri/custom-protocol   # the program; or a cross-build
packaging/windows/build-installer.sh target/release              # the folder that holds dcmm.exe
```

The result is `target/installer/DCMM-<version>-setup.exe`. It installs for the
current Windows account only (no administrator rights) into
`%LOCALAPPDATA%\Programs\DCMM`, adds a Start menu entry, an optional desktop
shortcut and an entry under "Installed apps", and comes with an uninstaller.
The uninstaller asks whether to delete your DCMM data as well, and reminds you
that the Deadlock folder is not touched (see
[Undoing everything](#undoing-everything)). `DCMM-<version>-setup.exe /S`
installs silently.

This is the setup program the published releases use, and only copies
installed with it update themselves (a copy from Tauri's own installer
announces new versions). `DCMM-<version>-setup.exe /S /UPDATE` is what DCMM
runs on itself: it waits for DCMM to close, installs over it, leaves the
desktop shortcut as it is and starts DCMM again.

The setup program is not code-signed. When it was downloaded with a browser,
Windows SmartScreen shows "Windows protected your PC" the first time; choose
**More info**, then **Run anyway**. Updates that DCMM fetches itself are not
affected.

The interface alone also runs in a normal browser with sample data, which is
handy for working on the UI:

```bash
npm run dev            # then open http://localhost:1420
```

To use `cargo` directly on the whole workspace (`cargo build`, `cargo clippy`,
your editor's Rust plugin), run `npm run build` once first: the Tauri crate
embeds the `dist/` folder and does not compile without it.

### Publishing a release

What installed copies download is prepared by one script and published on the
`updates` branch:

```bash
# 1. set the new version in Cargo.toml, src-tauri/tauri.conf.json, package.json
# 2. build dcmm.exe and the installer (see above), then:
DCMM_UPDATE_KEY=/path/to/dcmm-update-private.pem \
  packaging/release/make-update.sh target/installer/DCMM-x.y.z-setup.exe out "What changed"
# 3. let the program's own rules check the result
DCMM_VERIFY_UPDATE=out cargo test -p dcmm-core published_update -- --nocapture
# 4. copy out/latest.json and out/DCMM-x.y.z-setup.exe to the `updates` branch and push
```

`cargo test -p dcmm live_update -- --ignored` then fetches the published files
the way the program does (version file, signature, download, checksum).

The private key is **not** in the repository. Whoever has it *and* can write
to the `updates` branch can make every installed DCMM install a file, so keep
it out of the repository, out of chats and out of CI logs. Losing it means no further updates for copies built with
the matching public key (`PUBLIC_KEY` in `crates/dcmm-core/src/selfupdate.rs`);
`make-update.sh` describes how to make a new pair.

### Without RAR support

RAR extraction compiles the UnRAR C++ sources. To build without them (and
without `.rar` support):

```bash
npm run tauri build -- -- --no-default-features
```

## How it works

### Storage and deployment

Mods are not unpacked into the game. Each installed mod lives in DCMM's own
data folder (`mods/<id>/`). "Applying" places the enabled VPKs of the active
profile into `game/citadel/addons` under the names the game expects:
`pak01_dir.vpk`, `pak02_dir.vpk`, ... up to `pak99_dir.vpk`. The game gives
the lowest number the highest priority, so the first mod in your load order
becomes `pak01`.

- Files are **hard links** when the data folder and the game are on the same
  drive (instant, no extra disk space) and copies otherwise.
- `addons/.dcmm-deploy.json` records which files DCMM placed. Anything else in
  the folder is never renamed or deleted; DCMM skips those numbers.
- Applying is incremental: unchanged files stay, moved ones are renamed.
- At most 99 VPKs fit into the folder. DCMM tells you when a profile needs
  more.

By default changes are applied immediately. Turn "Apply changes
automatically" off in Settings > Mods to apply them yourself with the "Apply"
button in the title bar.

### gameinfo.gi

Deadlock loads `citadel/addons` only if `game/citadel/gameinfo.gi` lists it in
`SearchPaths`. DCMM adds the missing lines between two marker comments:

```text
SearchPaths
{
    // >>> DCMM (Deadlock Custom Mod Manager): managed lines, removed again by "Launch vanilla"
    Game    citadel/addons
    Mod     citadel
    Write   citadel
    // <<< DCMM
    Game    citadel
    Game    core
}
```

Only missing lines are added: a file that already has `Mod citadel` and
`Write citadel` gets the single `Game citadel/addons` line. Nothing else in
the file is changed (comments, indentation and line endings stay), the
read-only attribute is restored, and the last 10 versions of the file are kept
in `backups/gameinfo/`.

"Launch without mods" removes the marked lines, which restores the file exactly. If
`citadel/addons` was added by hand or by another tool, DCMM leaves that line in
place while mods are on, and comments it out (`// DCMM-DISABLED ...`) for a
vanilla launch.

### Undoing everything

DCMM can take back all it did to the game folder:

1. Mods Library > **Remove all mods** (the `addons` folder is emptied, the manifest
   included).
2. Crosshair > **Remove from game** if you applied one (an `autoexec.cfg` that
   DCMM created and that is empty afterwards is deleted).
3. Settings > **Load mods (gameinfo.gi)** off (the file is restored, and the
   now empty `addons` folder is removed).

After that the game folder holds the same files with the same bytes as before
DCMM was used. A test in the core checks exactly this.

### Installing safely

- Downloads are accepted from GameBanana only, and the address is always
  built from the file's id, never taken from a link.
- From an archive only `.vpk` members are extracted, under names DCMM chooses,
  so a crafted archive cannot write outside the mod's folder. Size and count
  limits apply.
- A mod is installed into a staging folder first and swapped in when complete,
  so a failed install leaves the previous state.
- Descriptions from GameBanana are sanitised before they are shown, and the
  window can only load scripts that ship with the app.

### Install links

DCMM registers the `dcmm:` scheme. Two forms are understood:

```text
dcmm:https://gamebanana.com/mmdl/<file id>,Mod,<mod id>
dcmm://install?model=Mod&id=<mod id>&file=<file id>
```

A link only opens the mod's page in DCMM; nothing is downloaded until you
press Install. Links that point at other hosts are ignored.

## Where things are stored

| What | Windows | Linux |
|---|---|---|
| Data (settings, library, profiles, mods, backups) | `%APPDATA%\com.dcmm.modmanager` | `~/.local/share/com.dcmm.modmanager` |
| Logs | `%LOCALAPPDATA%\com.dcmm.modmanager\logs` | `~/.local/share/com.dcmm.modmanager/logs` |

Inside the data folder:

| Path | Contents |
|---|---|
| `settings.json`, `library.json`, `profiles.json` | settings, installed mods, profiles |
| `mods/<id>/` | the VPK files of each installed mod |
| `backups/mods/` | previous versions of updated mods |
| `backups/snapshots/` | snapshots of the addons folder |
| `backups/gameinfo/`, `backups/autoexec/` | earlier versions of `gameinfo.gi` and `autoexec.cfg` |
| `store/` | custom themes, crosshair presets, saved servers |
| `downloads/`, `tmp/`, `cache/` | working files, safe to delete while the app is closed |

Set the environment variable `DCMM_DATA_DIR` to keep everything (logs
included, in `logs/`) in a folder of your choice. Putting it on the same drive
as Deadlock lets DCMM use hard links instead of copies.

Settings also has buttons that open these folders.

### Portable mode

Create a folder named `dcmm-data` next to the program (`dcmm.exe`). When DCMM
finds it at start-up, it keeps everything in there: data, logs (`logs/`) and
the web view's cache (`webview/`). It also does not register the `dcmm:` link
scheme, so nothing is written to the registry. Apart from the game folder, a
portable copy changes nothing on the machine; delete the folder to remove it.
A portable copy announces new versions but does not install them
(see [Automatic updates](#automatic-updates)).

## Logs

Everything the app does to your files is written to `dcmm.log`, together with
every error from both the Rust side and the interface, so a problem can be
traced after the fact:

```text
[2026-12-14][12:12:35][INFO][dcmm_core::manager] installed "Neon Haze v2" (local-1a2747812e7-0001) with 1 VPK unit(s), 13639 bytes
[2026-12-14][12:12:35][INFO][dcmm_core::deploy] deployed 1 unit(s) to …/game/citadel/addons: kept 0, renamed 0, linked 1, copied 0, removed 0, unmanaged 1
[2026-12-14][12:12:51][ERROR][dcmm_core::manager] installing …/not_a_mod.zip failed: no .vpk files were found in not_a_mod.zip
```

- Times are local time. Lines tagged `[ui]` come from the interface, all
  others from the Rust side.
- Settings > Logs shows the log, copies it, and opens the folder.
- "Detail level: Debug" additionally records every command the interface
  sends and how long it took.
- The file is rotated at 4 MB; the last 4 files are kept.
- A crash (Rust panic) is written to the log with a backtrace before the app
  exits.

## Troubleshooting

**Deadlock is not found.** Settings > Game > "Choose folder…", and pick the
folder named `Deadlock` (the one that contains `game`).

**Mods do not show up in the game.** Look at the status bar at the bottom.
"Mods off" means `gameinfo.gi` is not patched; click it. After a game update Steam
replaces the file, and "Launch modded" patches it again.

**"… is in use. Close Deadlock and try again."** The game keeps its VPKs open
while it runs. Your change is saved; close Deadlock and press "Apply" in the
title bar.

**The game misbehaves after an update.** "Launch without mods" starts the game
without mods. If that fixes it, a mod is out of date.

**A parse error about gameinfo.gi when the game starts.** Steam > Deadlock >
Properties > Installed files > Verify integrity restores the stock file; then
start DCMM again.

## Project layout

```text
crates/dcmm-core/     Rust library with all game and library logic (no UI, no network)
  src/gameinfo.rs       patching and restoring gameinfo.gi
  src/steam.rs          finding Steam and Deadlock
  src/vpk.rs            VPK directory parser
  src/archive.rs        zip / 7z / rar / vpk extraction
  src/manager.rs        the mod library: install, update, remove, profiles
  src/deploy.rs         placing VPKs into the addons folder
  src/conflicts.rs      which mods replace the same files
  src/backup.rs         mod backups and addons snapshots
  src/crosshair.rs, autoexec.rs
  src/gamebanana.rs, deadlock_api.rs, a2s.rs   request builders and parsers
src-tauri/            the desktop shell (binary `dcmm`)
  src/main.rs           start-up, main window, logging, single instance, install links
  src/commands/         the commands the interface can call
  src/services/         HTTP client, download queue, link handling
src/                  the interface (React + TypeScript)
  pages/                one file per page
  components/           shared widgets and dialogs
  store/app.ts          application state (zustand)
  lib/api.ts            typed wrapper around the backend commands
  lib/mock.ts           stand-in backend for the browser preview and UI tests
  lib/themes.ts         built-in themes and the theme format
packaging/windows/    plain NSIS installer script and the script that builds it
tests/ui/             UI checks and the screenshot script
docs/screenshots/     images used in this file
```

The interface never touches files or the network itself. It calls commands in
`src-tauri/src/commands`, which call `dcmm-core`.

## Tests

```bash
cargo test -p dcmm-core     # 148 unit and scenario tests for the Rust core
npm run test:ui             # 28 interface checks in a real browser
npm run screenshots         # regenerate docs/screenshots
```

The core tests build fake game folders and real archives (zip, 7z, RAR5, VPK)
in temporary directories and cover patching, deployment, conflicts, updates,
backups and hostile archives.

The UI checks drive the built interface with
[Playwright](https://playwright.dev) (typing, clicking, dragging, keyboard) on
the stand-in backend in `src/lib/mock.ts`. They need Chrome or Edge; set
`DCMM_BROWSER_PATH` to the browser's executable if it is not found.

## Status

Version 0.3.0. The test suites above pass, and the real application was run in
two places:

**On Linux**, against a simulated Steam library and Deadlock folder: install,
deploy, reorder, profiles, variants, vanilla/modded launch, crosshair, server
query, install links, portable mode.

**On Windows 11**, against a real Deadlock installation and the live services,
with a test build (see below):

| Checked on Windows | Result |
|---|---|
| Finding Deadlock through the Steam registry | found |
| Patching the real `gameinfo.gi` (CRLF, 18,848 bytes) and restoring it | five lines added in the right place; the restored file is identical to the original, byte for byte |
| Installing a `.zip` and a bare `.vpk`, deploying, reordering (buttons and drag), disabling, profiles | works; the game folder received **hard links** (same drive) |
| Conflict detection, VPK contents, rename, snapshots | works |
| Reading the game's own `pak01_dir.vpk` in the VPK inspector | 159,099 entries listed |
| GameBanana: browse, search, mod details (live) | works |
| Deadlock API: heroes, hero statistics, patch notes (live) | works |
| Crosshair and `autoexec.cfg` in the real `cfg` folder | written, edited and removed again without leftovers |
| Restart with saved data, portable mode, themes, log view | works |

Running it there also turned up problems that the Linux tests could not show.
They are fixed: the default window was taller than the usable screen on a
1080p display at 125 % scaling; two playable heroes were missing because the
API still flags them as "in development"; the licence of a GameBanana mod was
shown as raw HTML; the game path was shown in the registry's lower case; backup
names used UTC instead of local time; and removing everything left an empty
`autoexec.cfg`, an empty manifest and an empty `addons` folder behind.

Rebuilt test builds were run on the same PC afterwards, the last one made with
the project's real release settings (size-optimised, LTO, stripped). Every fix
above was seen working there. Undoing everything was also checked on the real
game folder: after "Remove all mods" and "Load mods" off, `gameinfo.gi` had the
same SHA-256 as before DCMM first touched it, and no `addons` folder, manifest
or `autoexec.cfg` was left.

**The layout rework** (frame, sidebar, dashboard, store, settings list,
Nocturne theme) was done against DMM 2.3.0 running on the same PC, and a test
build of it was looked at next to DMM there: dashboard, store, library,
downloads, settings and themes with live GameBanana data; minimise, maximise,
restore, close and dragging by the title bar work. The UI checks cover the new
parts (34 checks). The release build that is packed into the installer was
started on that PC as well (portable folder, live data, no errors or warnings
in its log), and `gameinfo.gi` still had its original SHA-256 afterwards.

**Self-update and the setup program** were tested on that PC end to end: a
test copy numbered 0.1.9 was installed with the setup program (wizard, per-user
install, Start menu and desktop shortcut, "Start DCMM now"), found the
published 0.2.0 twenty seconds after its first start, downloaded and verified
it, and at the next start ran the setup silently and came back as 0.2.0 one
second later. That installed 0.2.0 then picked up the real 0.3.0 by itself;
"Restart and install now" closed it and it was back as 0.3.0 within two
seconds, saying "DCMM was updated from 0.2.0 to 0.3.0". The log shows each
step and no warning or error. Portable copies of 0.2.0 and 0.3.0 on the same
PC checked for updates and correctly only reported. `gameinfo.gi` had its
original SHA-256 after all of it.

**On GitHub** the workflow in `.github/workflows/build.yml` passes on every
push: core tests with and without RAR support, clippy, the interface checks,
and `npm run tauri build` on Windows (MSVC) and Ubuntu.

Not verified yet:

- **The uninstaller**, and the setup's update mode when the installation
  fails (it is written to start the previous version again; the limit of two
  attempts is covered by tests) or when the desktop shortcut was deleted (it
  is written not to bring it back).
- **The MSVC-built application.** It builds in CI, but only the GNU
  cross-builds were started. A copy installed with Tauri's own installer
  announces updates and does not install them, because it was not registered
  by DCMM's setup program.
- **Downloading from GameBanana and loading a mod in the running game.**
  Browsing works against the live service, but no file was downloaded through
  the app on Windows, and Deadlock was not started with a mod in place.
- **`dcmm:` links and drag and drop of files on Windows** (checked on Linux
  only). A second launch is handed to the running window on Windows too; that
  was seen without files.

## References

- Deadlock Mod Manager, the application this project is modelled on:
  <https://deadlockmods.app>, <https://github.com/deadlock-mod-manager/deadlock-mod-manager>
- Installing Deadlock mods by hand (addons folder, `pakNN_dir.vpk`, priority):
  <https://deadlockmodding.pages.dev/installing-mods>
- Stock `gameinfo.gi`: <https://developer.valvesoftware.com/wiki/Gameinfo.gi/Deadlock>
- GameBanana API: <https://gamebanana.com/apiv11>
- Deadlock API (heroes, statistics, patches): <https://deadlock-api.com>
- Source server queries (`A2S_INFO`): <https://developer.valvesoftware.com/wiki/Server_queries>
- Tauri 2: <https://tauri.app>

## License

MIT, see [LICENSE](LICENSE). Deadlock is a trademark of Valve Corporation.
Mods belong to their authors.
