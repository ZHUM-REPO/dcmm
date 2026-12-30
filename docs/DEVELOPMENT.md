# Working on DCMM

How to build, test and publish it, and how it is put together. The decisions behind it are in [DESIGN.md](DESIGN.md).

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
# 4. copy out/channels and out/DCMM-x.y.z-setup.exe to the `updates` branch, write into
#    the version files where DCMM's own server is, write the README, and push
DCMM_UPDATE_KEY=/path/to/dcmm-update-private.pem \
  node packaging/release/server-address.mjs /path/to/updates-branch
packaging/release/downloads.sh /path/to/updates-branch
```

A version is `major.stable.fixes.experimental`. Each new one raises the last number
and goes out as Experimental. When one is finished and was tried in the running
game, it is built once more as the next Stable version, without a last number: 1.1.0,
or 1.0.1 if it only fixes bugs that were reported for 1.0.0. That one is announced in
both channels. Cargo, Tauri and npm write the last number behind a plus sign
(`1.0.0+30`); everywhere else it is `1.0.0.30`.

```bash
DCMM_UPDATE_KEY=/path/to/dcmm-update-private.pem \
  packaging/release/make-update.sh /path/to/updates-branch/DCMM-x.y.z-setup.exe /path/to/updates-branch "What changed" stable
packaging/release/downloads.sh /path/to/updates-branch
```

Copies from before 1.0.0.30 counted in another way, `1.28.0` for `1.0.0.28`, and cannot
read a fourth number. They read `latest.json` and `stable.json` in the first
folder of the branch, where the installer stands under a number of the old kind.
`latest.json` stays at 1.0.0.30 for ever (as `1.30.0`), which is enough: from there a
copy goes on by itself. For Stable the script writes `stable.json` each time.

When only the address of DCMM's own server changes (`server-address.txt`), step 4 is
enough: installed copies take it over the next time they look for a new version.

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

## Project layout

```text
crates/dcmm-core/     Rust library with all game and library logic (no UI, no network)
  src/gameinfo.rs       patching and restoring gameinfo.gi
  src/steam.rs          finding Steam and Deadlock
  src/vpk.rs            VPK directory parser
  src/archive.rs        zip / 7z / rar / vpk extraction
  src/manager/          the mod library: install, update, remove, profiles
  src/keeping.rs        copies of the files DCMM cannot do without
  src/deploy.rs         placing VPKs into the addons folder
  src/conflicts.rs      which mods replace the same files
  src/backup.rs         mod backups and addons snapshots
  src/linking.rs        comparing a local mod with GameBanana downloads
  src/game.rs           paths in the game folder, recognising the game's process
  src/selfupdate.rs     DCMM's own signed updates
  src/crosshair.rs, reticle.rs   crosshairs, and theirs in the game's settings
  src/hero_settings.rs, gamecode.rs   the game's settings file and share codes
  src/autoexec.rs
  src/console.rs        which console commands the installed game knows
  src/health/           which mods an update of the game broke, and their repairs
  src/perf/             performance configs
  src/gamebanana/, deadlock_api.rs, a2s.rs   request builders and parsers
src-tauri/            the desktop shell (binary `dcmm`)
  src/main.rs           start-up, main window, logging, single instance, install links
  src/commands/         the commands the interface can call
  src/services/         HTTP client, download queue, link handling, updater,
                        game_process.rs (is Deadlock running?), hold.rs (what follows from it)
src/                  the interface (React + TypeScript)
  pages/                one file per page
  components/           shared widgets and dialogs
  store/app.ts          application state (zustand)
  lib/api.ts            typed wrapper around the backend commands
  lib/types/            what the backend sends, by subject
  lib/viewer3d.ts, viewer/, effects/, cloth.ts   the 3D preview
  lib/mock.ts           stand-in backend for the browser preview and UI tests (not in the app)
  lib/themes.ts         built-in themes and the theme format
packaging/windows/    plain NSIS installer script and the script that builds it
tests/ui/             UI checks and the screenshot script
docs/screenshots/     images used in this file
```

The interface never touches files or the network itself. It calls commands in
`src-tauri/src/commands`, which call `dcmm-core`.

## Tests

```bash
cargo test -p dcmm-core     # 716 unit and scenario tests for the Rust core
cargo test -p dcmm          # 114 tests of the desktop shell (process scan, downloads, linking, store search, updater)
npm run test:ui             # 411 interface checks in a real browser
npm run screenshots         # regenerate docs/screenshots
```

The core tests build fake game folders and real archives (zip, 7z, RAR5, VPK)
in temporary directories and cover patching, deployment, conflicts, updates,
backups, hostile archives, and comparing and linking local mods.

One of them ends the core at random moments while it installs, updates, moves and
restores mods, and looks each time whether anything was lost or left half done. It
takes a while and runs only when asked, before a version that changes how files are
put in place or deleted. `DCMM_ENDINGS`, `DCMM_SEED` and `DCMM_OTHER_DRIVE` are
described at its top.

```bash
cargo test -p dcmm-core --test cut_off -- --ignored --nocapture
```

The shell tests start a pretend game process and look for it in the real
process list, and run the comparison download against a small HTTP server on
the same machine (size limits, a transfer that is cut off, cancelling).

The UI checks drive the built interface with
[Playwright](https://playwright.dev) (typing, clicking, dragging, keyboard) on
the stand-in backend in `src/lib/mock.ts`. They need Chrome or Edge; set
`DCMM_BROWSER_PATH` to the browser's executable if it is not found.

`npm run lint` also runs `scripts/quiet.mjs`: it finds places where an error would pass
without a line in the log. Such a place gets a line, or a comment that says why none is
needed (`// quiet: ...`).

A debug build started with `DCMM_BREAK=1` breaks something six seconds later: to see what
a person sees then, and what is in their report ([REPORTS.md](REPORTS.md)). With
`DCMM_BREAK=window` its window stands still for 40 seconds: the log has to say so. With
`DCMM_BREAK=page` the page breaks before anything is drawn: `src/lib/early.ts` has to say so,
in the window and in the log, and offer a report. With `DCMM_BREAK=nothing` its scripts do not
run at all: after 90 seconds a message of the system has to say that nothing came up.

A command that is not `async` runs on the thread that draws the window, and DCMM stands still
until it is done. So whatever waits for something (the library's lock, the network, a program
that is started, an answer of Windows) is `async`, or `#[tauri::command(async)]`. Pages, folders
and `steam://` links are opened through `services::opening` alone. The log names a command that
held the window up for longer than 0.7 seconds, and a window that does not answer for 10.

The same goes for tasks: they share a few threads. One that needs the library asks with
`state.run(...)` or `state::ask(...)`, which wait elsewhere; `state::lock` is for code that runs
beside both.

And nobody keeps the library for long: everybody else waits for it. What reads or copies big files
does that before, beside it, and hands over the result (`Taking::bring`, `Unpacked`, `FirstLook`; in
the shell `state::look_first`). The log says
"the library was busy for 12 s, with src-tauri/src/commands/library.rs:240" when somebody had it for
more than five seconds.

Two more look at the interface as a whole, before a release:

```bash
node tests/ui/looks.mjs     # every page: text that is hard to read in a theme, things that stick out, controls without a name
node tests/ui/monkey.mjs    # clicks, types and switches at random while requests are slow and fail
```

Version 1.1.2.2. A last word on what the checks do not see: they never talk to GameBanana, Steam or the game. What needs those was tried by hand in the running game on Windows 11.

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
- The game takes at most 99 VPKs from a folder. What goes beyond that is placed
  in `addons_dcmm2`, `addons_dcmm3` and so on beside it, each with a record of its
  own; `gameinfo.gi` lists such a folder while there is a VPK in it. DCMM tells you
  when a profile needs more than ten folders hold.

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

Another tool can write between the markers. The Deadworks launcher puts its block
above the first `Game` line each time it starts the game, and with mods on that line is
DCMM's. DCMM writes no comments there, so what stands between somebody else's comments
is theirs, and so is any folder DCMM does not list. Such lines stay when DCMM takes its
own out, together with `Mod citadel` and `Write citadel`: without these two the game
would take the other tool's folder, now the first, for its own and write there.

"Launch without mods" removes the marked lines, which restores the file exactly. If
`citadel/addons` was added by hand or by another tool, DCMM leaves that line in
place while mods are on, and comments it out (`// DCMM-DISABLED ...`) for a
vanilla launch.

**Settings > Game** has tools for the file, as Deadlock Mod
Manager's gameinfo panel does:

- **Check gameinfo.gi** (also done when the page opens and after switching
  mods on or off): the `SearchPaths` block is there and closed, the braces
  match, `Game citadel` and `Game core` are listed, DCMM's lines are whole
  (switching **Load mods** off and on mends them), the addons folder is
  listed once, and with `Mod` and `Write` lines when it comes first; lines
  from another tool and lines DCMM commented out are pointed out.
- **Backups**: the kept copies, newest first, each marked "mods on" or "mods
  off", with **Restore** (asks first; the current file is kept as a backup
  before, and a copy without a readable `SearchPaths` block is refused), and
  **Back up now**.
- **Open in editor** (Notepad on Windows) and **Reset with Steam**, which
  asks Steam to verify Deadlock's files: that puts the original file back
  (DMM downloads a stock copy from its own server for this).

### Undoing everything

DCMM can take back all it did to the game folder:

1. Mods Library > **Remove all mods** (the `addons` folder is emptied, the manifest
   included).
2. Crosshairs > **Take it out** if you use one (the game gets the crosshair back
   that it had before).
3. Settings > **Load mods (gameinfo.gi)** off (the file is restored, and the
   now empty `addons` folder is removed).

Files fetched for community servers go with Settings > Storage > **Delete them**.

After that the game folder holds the same files with the same bytes as before
DCMM was used. A test in the core checks exactly this.

### Installing safely

- GameBanana's downloads come from GameBanana only, and the address is always
  built from the file's id, never taken from a link. Mods of other sites and files
  of community servers come from where the site or the server says, after a
  warning, and never from the home network.
- A download that continues after a pause asks only for the missing rest
  (HTTP `Range`, with `If-Range` so a file that changed is sent whole), and
  the server's answer must name exactly that rest before a byte of it is
  kept. When the file is complete its MD5 checksum must match the one
  GameBanana publishes; otherwise it is thrown away and Retry fetches it
  again.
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
| `store/` | custom themes, crosshair presets, saved servers, favorites; each with a copy (`*.last.json`) |
| `downloads/` | downloads on their way: `parts/` holds what arrived of paused ones, `queue.json` the list that comes back after a restart |
| `tmp/`, `cache/` | working files, safe to delete while the app is closed (deleting `downloads/` too drops paused downloads) |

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
(see [the guide](GUIDE.md#automatic-updates)).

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
- Every command the interface sends leaves a line, so the order of what was
  done and where it stopped can be read:

```text
[2026-12-26][02:10:04][DEBUG][ui] page: library
[2026-12-26][02:10:06][DEBUG][ui] command set_mod_enabled ok (31 ms)
[2026-12-26][02:10:06][INFO][ui] action "mod:gb-5004-9001" done
[2026-12-26][02:10:09][WARN][ui] command launch_modded failed after 12 ms: game_not_found
[2026-12-26][02:10:21][INFO][ui] command storage_state: no answer yet after 10000 ms
```

- "Detail level: Debug" adds the finer lines of the Rust side and what the
  interface asks every few seconds; "Warnings" and "Errors only" leave out the
  rest.
- A new command needs nothing for this: `call` in `src/lib/api.ts` reports how
  each one went, and an error is logged where `CmdError` is made.
- The file is rotated at 4 MB; the last 4 files are kept.
- A crash (Rust panic) is written to the log with a backtrace before the app
  exits.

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
