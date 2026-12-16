# DCMM: design notes

Deadlock Custom Mod Manager (DCMM), version 0.3.0. This file records what was
built, the decisions behind it, how it was checked, and what is still open.
The user-facing description is in the [README](../README.md).

## Goal

A desktop application modelled on Deadlock Mod Manager
(<https://deadlockmods.app>): browse GameBanana, install and update Deadlock
mods, manage them in profiles with a load order, patch the game so it loads
them, and start the game modded or vanilla. Requested extras: profiles and
load order, update checks, crosshair and autoexec editors, custom themes.

Stack: Tauri 2 (Rust) with a React 19 + TypeScript interface, built with Vite.

## Architecture

```text
src/ (React)  --invoke-->  src-tauri/src/commands  --calls-->  crates/dcmm-core
   interface                 desktop shell, HTTP,                all rules about the
   and state                 download queue, logging             game and the library
```

- **`dcmm-core`** is a plain Rust library with no UI and no network access. It
  takes paths and bytes and can be tested completely with temporary folders.
- **`src-tauri`** owns everything with side effects outside the file system:
  the HTTP client (GameBanana and the Deadlock API only), the download queue,
  UDP server queries, opening Steam links, logging, single instance, and
  `dcmm:` links.
- **The interface** never reads files or the network. It calls typed commands
  (`src/lib/api.ts`). Outside the desktop shell the same calls go to an
  in-memory stand-in (`src/lib/mock.ts`), which is what the browser preview,
  the UI checks and the screenshots use.

## Decisions

| Decision | Why |
|---|---|
| Mods are stored in the app's data folder and *deployed* into `addons` | The game folder only ever holds what the active profile needs. Switching profiles or load order is a rename, not a reinstall. |
| Hard links, with copy as the fallback | No extra disk space and instant when both folders are on one drive; still works across drives. |
| A manifest (`addons/.dcmm-deploy.json`) lists what DCMM placed | Files the user put there by hand are never renamed or deleted. DCMM skips their numbers. |
| First mod in the list = `pak01` | The game gives the lowest number the highest priority, so "higher in the list wins" matches what the user sees. |
| `gameinfo.gi`: add only missing lines, between marker comments | The rest of the file stays byte-for-byte, so "Launch without mods" can restore it exactly, and a newer stock layout that already has `Mod`/`Write` lines gets a single line. |
| Re-check the patch before every modded launch | Game updates replace `gameinfo.gi`. |
| Install into a staging folder, then swap | A failed or interrupted install leaves the previous version in place. |
| From archives, extract only `.vpk` members under names DCMM chooses | A crafted archive cannot write outside the mod's folder (path traversal). |
| Download addresses are rebuilt from the file id; only GameBanana hosts are allowed | An install link or API response cannot point the downloader elsewhere. |
| A `dcmm:` link only opens the mod's page | Nothing is installed without the user pressing Install. |
| Crosshair through a managed block in `autoexec.cfg` | The game runs that file at every start; the user's own lines stay untouched. |
| Server page = saved addresses + `A2S_INFO` queries | No hosted directory is needed; it works with any Source dedicated server. |
| The window gets only event, dialog and log permissions | Opening links and folders goes through DCMM's own commands, which validate their input. |
| Library snapshots carry a revision number | Answers from the backend can overtake each other; the interface ignores an older one. |
| Settings saves are queued | Each save sends the whole settings object; two quick changes would otherwise overwrite each other. |
| A name or hero set by hand is flagged (`nameEdited`, `heroEdited`) | An update otherwise takes the title from GameBanana again and undoes the user's change. |
| Everything DCMM adds to the game folder can be taken back completely | Removing the last mod deletes the manifest, an `autoexec.cfg` that DCMM emptied is deleted, and switching mods off removes an empty `addons` folder. The game folder then matches a fresh install byte for byte (there is a test for it). |
| Portable mode: a `dcmm-data` folder next to the program | Data, logs and the web view's cache stay in that folder and the `dcmm:` scheme is not registered, so a copy can be tried and deleted without leaving anything in the user profile or the registry. |
| The window is created in code, after the app state | The web view's data folder and "does it fit the screen" are settled first, and the interface's first command can never arrive before the state exists. If the default size does not fit the usable screen area, the window starts maximized. |
| Paths are shown as they are spelled on disk | Steam's registry entry is all lower case; resolving the real spelling also stops one folder from being walked twice. |
| Backup and snapshot names use local time | They are meant to be recognised by the user ("the one from before I updated"), so they match the clock, like the log does. |
| Heroes are not filtered by the API's `in_development` flag | The request already asks for active heroes; new heroes keep that flag for months while being playable. |
| A plain NSIS installer script next to Tauri's bundler (`packaging/windows/`) | Tauri's NSIS bundle needs a helper plugin that is downloaded at build time; where that download is not possible (the cross-build on Linux) the plain script still produces a per-user setup program. It installs without administrator rights and its uninstaller leaves the user's data alone unless told otherwise. |
| MIT licence, no code from the original | Deadlock Mod Manager is GPL-3.0. DCMM is an independent implementation. |

## Logging

Every operation that changes files or state writes a line to `dcmm.log`
(installs, removals, enable/disable, reorder, profile changes, deployments,
`gameinfo.gi` and `autoexec.cfg` changes, backups, launches, server queries),
and every error is logged where it is created. Interface errors go to the same
file, tagged `[ui]`. Times are local. At detail level "Debug" each command the
interface sends is logged with its duration. A Rust panic is logged with a
backtrace.

## How it was checked

| Check | Result |
|---|---|
| `cargo test -p dcmm-core` | 164 tests pass (163 without RAR support) |
| `cargo test -p dcmm` | 5 tests pass, 1 live test on request |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `npm run build` (type check + bundle) | clean |
| `npm run test:ui` | 38 interface checks pass |
| Sidebar and dialogs at 1280x760 (default), 1024x640 (minimum) and 1536x771 | everything reachable, dialogs stay inside the window |
| Real application on Linux under a virtual display, against a simulated Steam library and Deadlock folder | Detection, first-run setup, installs (zip, bare VPK, variants, a non-mod, a path-traversal archive), deploy with hard links, disable, reorder, profiles, variants, vanilla and modded launch (file restored byte for byte, then patched again), crosshair, server query against a local stand-in server, join with password, install links, restart with saved data, portable mode (nothing written outside `dcmm-data`) |
| Real application on Windows 11 with a real Deadlock installation and the live services | See "Windows test" below |

Bugs found by driving the interface on Linux (and fixed): dialogs lost
keyboard focus after the first typed character; Enter did not submit two
dialogs; a saved server showed the server's name instead of the user's; a
second settings change could overwrite the first; clicking a sortable column
header only worked on the word itself; updating a mod undid a name the user
had given it.

The UI checks were also run eight times in a row, twice with both CPU cores
kept busy, to make sure they do not depend on timing.

### Windows test

The application was run on a Windows 11 PC (1920x1080 at 125 % scaling) with
Deadlock installed through Steam, in portable mode, and operated on screen.

How the test build was made: no build tools were installed on that PC.
`dcmm.exe` was cross-compiled on Linux for `x86_64-pc-windows-gnu` (MinGW-w64
compilers, Rust's standard library built from source with `-Zbuild-std`,
because the prebuilt Windows target could not be downloaded there). It needs
`WebView2Loader.dll` next to it and the WebView2 runtime that Windows 11
ships. The installers published so far (0.2.0, 0.3.0) are these GNU
cross-builds packed with the plain NSIS script. `npm run tauri build` on
Windows (MSVC, Tauri's own installer) passes in CI, but its output is not
what the updater ships.

Two workarounds were needed for the cross-build and are *not* part of the
project: Ubuntu's Rust source package has the Windows dependency of the
standard library removed, and the build script of `unrar_sys` looks at the
host instead of the target (it must also not link `pthread` a second time).

| Checked | Result |
|---|---|
| Start-up, portable data folder, log file | works |
| Steam registry lookup (`winreg`) | Deadlock found in `C:\Program Files (x86)\Steam\steamapps\common\Deadlock` |
| Patch of the real `gameinfo.gi` (18,848 bytes, CRLF line endings) | five lines inserted above `Game citadel`, CRLF kept, rest untouched (compared with the backup) |
| Restore | SHA-256 of the restored file equals that of the original |
| Install from `.zip` and from a bare `.vpk`, deploy | `linked 2, copied 0`: hard links on NTFS |
| Reorder with the buttons and by dragging, disable, a second profile | the `addons` folder followed each change (renames, removals) |
| Conflicts, packed-file list, rename, snapshot | works |
| VPK inspector on the game's `pak01_dir.vpk` | VPK v2, 159,099 entries, 32.4 GB unpacked |
| GameBanana browse, search and details; hero list, statistics and patch notes | live data shown |
| Crosshair applied, own line added in the editor, both removed | block written and removed in the real `cfg` folder; no `autoexec.cfg` left |
| Restart | library, profiles and settings loaded again |

Problems this found (all fixed):

| Problem | Fix |
|---|---|
| The 1320x840 window was taller than the usable screen area; "Launch vanilla" was behind the taskbar | default size 1280x760, and the window starts maximized where even that does not fit |
| "Hero #88" in the statistics; 42 of 44 heroes known | no filtering by `in_development`; built-in table extended |
| The licence of a mod was shown as raw HTML | converted to plain text |
| Game path shown as `c:\program files (x86)\steam\...` | real spelling resolved |
| Backup names in UTC (three hours off for the tester) | local time |
| "1 likes" | singular and plural handled |
| A snapshot said "1 file, 433 B" while the log said 2 files | VPK files and their size are counted, the manifest is not |
| Log lines from the interface carried the position in the minified script | tagged `[ui]` |
| The web view's cache went to `%LOCALAPPDATA%` in portable mode | kept in `dcmm-data\webview` |
| An empty `autoexec.cfg`, an empty manifest and an empty `addons` folder stayed behind | removed when DCMM empties them |
| A large dialog jumped when its content grew | large dialogs are pinned to the top |

Rebuilt test builds were run on the same PC afterwards and every fix in the
table was seen working, except the pinned dialogs, which were only checked in
the browser run. The last of them was built with the real release
profile (`opt-level = "s"`, LTO, stripped; 8.2 MB instead of 23 MB): it
installed and deployed the two test mods (hard links), made a snapshot
("2 VPK files, 308 B"), removed everything and switched mods off. After that
the real `gameinfo.gi` had the SHA-256 of the original, and the `addons`
folder, the manifest and `autoexec.cfg` were gone.

### Setup program

`DCMM-<version>-setup.exe` (3.1 MB) is built by
`packaging/windows/build-installer.sh` from the release `dcmm.exe` and
`WebView2Loader.dll` (GNU builds load WebView2 through this DLL). `makensis`
reports no warnings. It was first run on Windows for the self-update test
(see "Self-update"): the wizard, the per-user installation, both shortcuts,
"Start DCMM now", and later the silent update mode all worked. The
uninstaller has not been run. Wine was tried in the build environment and
does not start there.

## Layout after Deadlock Mod Manager 2.3.0

The first version had its own layout and did not look like DMM. DMM 2.3.0
(portable build from the project's GitHub release) was then run on the test PC
next to DCMM and its screens were gone through one by one. What DCMM took
over, and how:

| DMM 2.3.0 | DCMM |
|---|---|
| Frameless window; title bar with profile chip, "Launch without mods", "Launch modded", sign-in, window buttons | Same, without sign-in; an "Apply" button appears there while changes wait. `decorations: false`, dragging through `data-tauri-drag-region`, window buttons through the window API (four permissions in `capabilities/default.json`). |
| Sidebar groups General / Mods / Custom Servers / Customization, count badge on Mods Library, pale-blue selected entry, "Collapse menu" | Same groups and order. Mod Foundry and Performance do not exist in DCMM, so Customization is Crosshairs, Hero Skins, Stats. |
| Settings with a searchable list of parts; autoexec editor and themes inside Settings | `SettingsShell` draws the list (Game, Autoexec.cfg, Mods, Application, Themes, Backups, Logging, Information). Autoexec and Themes stay pages of their own (`autoexec`, `themes`) that are shown inside that frame; the sidebar keeps "Settings" selected for them. |
| Dashboard: featured banner with category tabs, counters, "Browse by Hero", "Trending in ..." rows | Banner = the most liked mod of each of the six largest GameBanana categories (one request per category, failures of single categories are logged and skipped); counters; hero row from the Deadlock API (a click searches the store for the hero); "Popular in ..." rows for the three largest categories. It says "most liked"/"popular", because GameBanana's list API offers likes, not DMM's curated "featured" or "trending". Game folder state, updates and patch notes moved below. |
| Store: tabs, search, filters, sort, refresh; cards with picture, "By author", counts, date, install button, NSFW veil | Same arrangement; six cards per row at the same window size. Likes and views instead of downloads. |
| Library empty state, Downloads with All / Active / Completed / Failed | Same. |
| Status bar: "Status:", indicator icons, "Check for Updates" | Same idea: an icon alone while a state is fine (words in the tooltip and for screen readers), written out when it needs attention. |
| Night-blue surfaces, periwinkle buttons, pale-blue selection, pattern behind the pages, sans text with a serif display face | Theme "Nocturne" (default) with the colours measured from DMM's screen; themes gained an optional `highlight` colour for the selected sidebar entry. The pattern is DCMM's own drawing (an SVG mask filled with the theme's text colour, so it follows every theme; it can be switched off). Fonts: Geist and Fraunces from npm (both OFL) instead of DMM's display font. |

Not taken over: DMM's name, logo, artwork and code. Features DMM has and DCMM
lacks are listed under "Not included".

Checked for this rework: TypeScript and build clean; 34 UI checks at that
point (added since the first layout: status bar, collapsed sidebar, library
grid, card install button, settings list, dashboard banner and rows); 148
core tests at that point, 147 without RAR; clippy
clean; layout at 1456x780, 1280x760 and the minimum 1024x640 (a leftover rule
from the old layout broke the frame below 1100 px and was removed); on Windows
a test build next to DMM: dashboard, store, library, downloads, settings,
themes, live data, minimise / maximise / restore / close, dragging by the
title bar. The final release build (the one in the installer) was started
there too: dashboard with live data, no errors or warnings in the log.

Starting DMM once on the test PC did not touch `gameinfo.gi` (same SHA-256
afterwards) and created no `addons` folder. One file in the game folder,
`hero_presence_cache_v3.json`, carries the minute DMM was started as its
modification time. DMM's first-run wizard was skipped and usage analytics and
match-data sharing were declined.

## Self-update

Requested after 0.1.0: DCMM should update itself. Chosen behaviour: download
quietly, install at the next start.

Where things are: the source is on `main` of
<https://github.com/ZHUM-REPO/dcmm>, the releases (`latest.json` and the
installers, so far 0.2.0 and 0.3.0) on its `updates` branch. The private
signing key is kept by the maintainer, outside the repository. Each update
raises the middle number of the version, and the installer carries the version
in its name.

| Decision | Why |
|---|---|
| Releases are published on an `updates` branch of the public repository (`latest.json` + installer), fetched from `raw.githubusercontent.com` | The session that maintains DCMM may push branches but not create GitHub Releases. A branch needs no extra service, and the files have stable addresses. |
| Every release is signed (Ed25519); the public key is built in, the private key is outside the repository | The download location alone is not trusted. Without the private key nobody can make DCMM install a file, even with control over the repository branch or the connection. |
| The signature covers version, SHA-256 and size; the installer's name and address are derived from the version and must match exactly | Nothing in the version file can point the updater at another file, host or path. Notes are unsigned and only shown as text. |
| The updater has its own HTTP client: one host, no redirects | The general client (GameBanana, Deadlock API) and the updater cannot be used to reach each other's hosts. |
| The rules live in `dcmm-core::selfupdate` without network access | Signature, checksum, version comparison, the pending record and the start-up decision are unit tested (15 tests), including tampered files and records. |
| Installed at the next start, before the window exists; the setup program runs silently in an update mode and starts DCMM again | The user is never interrupted; a start with an update takes about a second longer. The setup's update mode waits for DCMM to close, keeps the desktop as it is, and starts DCMM again even if the installation failed. |
| At most two attempts per downloaded version, then the download is dropped | A broken installer can never keep DCMM from starting or loop forever. The next background check fetches it again. |
| Only a copy registered by DCMM's setup program installs updates (`HKCU\Software\DCMM\InstallDir` equals the program's folder) | A portable copy, a development build or a copy installed by other means must not have an installer run over it; these copies announce the new version. |
| The check before installing is repeated in full (signature and file) | The download sits on disk between two runs; it is not trusted just because it was verified once. |
| A debug-only switch (`DCMM_UPDATE_FORCE_DOWNLOAD=1`) and an ignored live test | The download path can be exercised on Linux, and `cargo test -p dcmm live_update -- --ignored` checks the published release the way the program does. Release builds ignore the switch. |

Checked: 15 unit tests for the rules and 3 for the shell part; 4 UI checks for
the settings card, status bar and notices (38 in total); `make-update.sh`
output verified by the program's own rules (OpenSSL signs, ed25519-dalek
verifies); the live test against the published 0.2.0; and on Windows the whole
path: a test copy numbered 0.1.9 installed with the setup program, download of
0.2.0 in the background ("downloaded and verified (3129336 bytes in 3531
ms)"), restart, silent setup, DCMM 0.2.0 one second later with "updated from
0.1.9 to 0.2.0". That was also the first run of the setup program on Windows
(wizard, per-user install, shortcuts, start after finish). The installed
0.2.0 then found the real 0.3.0 by itself (downloaded and verified in 2756
ms); "Restart and install now" in Settings closed it at 16:47:18 and 0.3.0
was starting at 16:47:19 with "updated from 0.2.0 to 0.3.0". No warning or
error in either run, and `gameinfo.gi` kept its original SHA-256.

Known limits: a start through a `dcmm:` link or with a mod file while an
update is waiting installs the update and drops the link or file (the setup
starts DCMM without arguments); a failed check is repeated only after six
hours or at the next start; the status bar's "Check for Updates" covers mods
only.

The same log showed a warning from a first start: the hero list was fetched
twice at once and both writes of the cache used the same temporary file.
Temporary files are now unique per write (test added).

## Not verified

- **The uninstaller**, and the setup's update mode after a failed installation
  or with the desktop shortcut deleted.
- **The MSVC-built application.** `npm run tauri build` passes on Windows and
  Ubuntu in CI (as do tests, clippy and the UI checks), but only the GNU
  cross-builds were started.
- **Downloads and the running game on Windows.** No file was downloaded from
  GameBanana through the app on Windows, and Deadlock was not started with a
  mod in place.
- **Checked on Linux only, not on Windows:** `dcmm:` links and dropping files
  on the window. (A second launch reaching the running window was seen on
  Windows, without files.)

## Not included (present in Deadlock Mod Manager)

3D skin preview and Mod Foundry; the Performance page; community crosshair
presets; the locally synced GameBanana catalogue with hero filter, WiPs and
download counts; accounts and sync; plugins; Discord presence; match history;
favourites and collections; region/server picker; a hosted server directory;
per-hero crosshairs; profile sharing; GameBanana's "1-Click Install" buttons
(they need a manager registered with GameBanana).

## Possible next steps

1. Run the uninstaller once; force a failing update to see the fallback.
2. Download one small mod from GameBanana through the app on Windows, start
   Deadlock with it and confirm it loads; then "Launch without mods".
3. Start the MSVC build from CI on Windows.
4. Per-hero crosshairs, profile export/import, favourites.
