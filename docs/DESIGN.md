# DCMM: design notes

Deadlock Custom Mod Manager (DCMM), version 1.2.0.1. This file records what was
built, the decisions behind it, how it was checked, and what is still open.
What DCMM can do is in the [guide](GUIDE.md), how to build it in
[DEVELOPMENT.md](DEVELOPMENT.md), and what each version brought in
[HISTORY.md](HISTORY.md).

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
  the network, the download queue, UDP server queries, opening Steam links, the
  Discord status, notifications, logging, single instance, and `dcmm:` links.
  Each kind of service has a client of its own with the hosts it may ask:
  GameBanana, the Deadlock API, Deadworks' list of servers and DCMM's own server
  for the shared lists; DCMM's updates;
  Steam for the login; a mod site or a plugin's hosts as they were shown when it
  was added; and the files of a community server somebody agreed to.
- **The interface** never reads files or the network. It calls typed commands
  (`src/lib/api.ts`). Outside the desktop shell the same calls go to an
  in-memory stand-in (`src/lib/mock.ts`), which is what the browser preview,
  the UI checks and the screenshots use.

## Decisions

| Decision | Why |
|---|---|
| Mods are stored in the app's data folder and *deployed* into `addons` | The game folder only ever holds what the active profile needs. Switching profiles or load order is a rename, not a reinstall. |
| Hard links, with copy as the fallback | No extra disk space and instant when both folders are on one drive; still works across drives. |
| A manifest (`addons/.dcmm-deploy.json`) lists what DCMM placed | Files the user put there by hand are never renamed or deleted. DCMM skips their numbers. Only a snapshot takes the place of all files; those by hand are kept in another snapshot first. |
| A move of the mods to another folder is written down before it begins (`store/moving-files.json`) | What was renamed is nowhere else: it is never deleted, and the next start takes back a move that was cut off. |
| First mod in the list = `pak01` | The game gives the lowest number the highest priority, so "higher in the list wins" matches what the user sees. |
| `gameinfo.gi`: add only missing lines, between marker comments | The rest of the file stays byte-for-byte, so "Launch without mods" can restore it exactly, and a newer stock layout that already has `Mod`/`Write` lines gets a single line. |
| Re-check the patch before every modded launch | Game updates replace `gameinfo.gi`. |
| Another tool's lines between those markers stay, and where they are | The Deadworks launcher writes above the first `Game` line before each of its launches, and with mods on that one is DCMM's. Moving its lines out would have both rewrite the file for ever. |
| Install into a staging folder, then swap | A failed or interrupted install leaves the previous version in place. |
| What cannot be saved is taken back | The lists in memory are those a new start would find (`Manager::take_back`), and files that went aside come back. Otherwise the window and the game show something that is gone after the next start, or that a later change saves after all. |
| 4 MB of room are kept in the data folder (`reserve.bin`) | On a full disk a mod can only be removed if that can be written down, and removing mods is what somebody does then. |
| From archives, extract only `.vpk` members under names DCMM chooses | A crafted archive cannot write outside the mod's folder (path traversal). |
| Download addresses are rebuilt from the file id; only GameBanana hosts are allowed | An install link or API response cannot point the downloader elsewhere. |
| A `dcmm:` link only opens the mod's page | Nothing is installed without the user pressing Install. |
| Crosshair in `citadel_hero_settings.lst`, both copies of it | The game takes its reticle from there and no longer follows console commands (0.116.0); all other settings stay letter for letter. |
| Server page = saved addresses + `A2S_INFO` queries, and since 1.0.0.20 the public list of Deadworks | It works with any Source dedicated server, and DCMM needs no directory of its own. |
| Games people host at home stand folded below the servers, and are not asked for a ping | On an evening in December 2026 they were 44 of 48 entries, and none of them answered. |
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
| A report is a file somebody sends themselves, and a filled-in page on GitHub | DCMM has no server for it, and what leaves the PC should be seen first. The page is public, so names and account numbers are replaced in everything that goes in. |
| DCMM's own server knows no people | Three lists that everybody fills together need a place, and a place with accounts would make its owner responsible for personal data. So nobody signs in, nothing that somebody typed is stored, and a vote carries a mark (`crates/dcmm-core/src/commons.rs`): SHA-256 of a secret that stays on the PC and of the file it is about. The same PC cannot vote twice on a file, and its votes on two files cannot be connected. The price: whoever wants to can make up votes, so they are shown as what people say, and DCMM never acts on them. |
| Where that server is stands in the version files DCMM looks at for updates, signed with the same key | It can move, or end, without a new version, and nobody else can put another server in its place. |
| The server is asked only after a yes | Its questions name the files somebody has. DCMM asks once, in the setup or on the Dashboard, and does not ask the server for anything before. |
| A crash of DCMM is noticed by a file that is there while it runs, together with the Windows session | After a shutdown the file is still there, too; the session tells the two apart, and nobody is asked about a crash that was none. |
| The window's page is loaded again when it crashes (`services/page.rs`) | The web view draws it in a process of its own, so DCMM goes on without it. An empty window helps nobody; a page that crashes four times in a minute is left alone, so that it does not go round for ever. |
| Nothing that can wait runs on the thread that draws the window, and no task waits for the library (`services/opening.rs`, `services/window_thread.rs`, `state::ask`) | DCMM stands still until such a command is done: Windows with a question about a link, the library while a big mod is unpacked. Tasks share a few threads, and with them the network. A test keeps the list of the commands that may run on the window's thread. |
| What takes long needs nothing of the library while it goes on (`manager/taking.rs`, `archive::Unpacked`, `checking.rs::FirstLook`), and `state::lock` remembers who has it | Unpacking or copying big mods, or holding them against the game's files, can take minutes on a slow drive, and everybody else waited: a setting that was to be saved, the button that closes the setup. The files are brought to a folder of their own first, and a copy of the checker looks at them; the library only takes over the result. If somebody holds it for long all the same, the log names the place in the code. |
| The window does not wait for the look at the mods after an update of the game | It reads as much as the mods have models, and the game is updated often. Until it is done, DCMM says nothing about those mods, and what is in the game counts as right. |
| Mods found in the game's folder stay there when they are taken over | The game goes on loading them whatever happens, nothing is copied back, and they keep the order they had. |
| The first thing the window's page loads needs nothing else of it (`src/lib/early.ts`) | What shows errors is part of the page. If loading it breaks, nobody would hear why the window is empty, and it has no button to close it. The net says it in the window and in the log, and makes a report. |
| The data folder is locked while DCMM is open (`services/alone.rs`) | The single-instance plugin finds a DCMM that runs by a name Windows keeps for each account and for each kind of rights. Beside one that was started as administrator a second one opened, and both wrote the same library. The system gives the lock back however DCMM ends. |
| MIT licence, no code from the original | Deadlock Mod Manager is GPL-3.0. DCMM is an independent implementation. |

## Logging

Every operation that changes files or state writes a line to `dcmm.log`
(installs, removals, enable/disable, reorder, profile changes, deployments,
`gameinfo.gi` and `autoexec.cfg` changes, backups, launches, server queries),
and every error is logged where it is created. The interface writes to the same
file, tagged `[ui]`: every command it sends, with how long it took, or why it
failed, or that it has not answered after ten seconds; every action that
finished; the page that was opened; and every message somebody saw. What is
asked every few seconds (whether the game runs) only gets a line when it is slow
or fails, and the same command many times in a row (a slider that is dragged) is
counted after the fifth; detail level "Debug" writes them all, and adds the
finer lines of the Rust side. Small helper functions have no lines of their own: they hand their
errors on, and the operation that called them writes the line. Times are local.
A Rust panic is logged with a backtrace, and offered as a report. A window that stands still
leaves a line as well: which command held it up, and since when it has not answered.

Where an error is passed over on purpose, the place has a comment that begins with
`quiet:` and says why. `scripts/quiet.mjs`, a part of `npm run lint`, looks for places
that have neither: a file or folder that cannot be read and only looks empty, a result
that is thrown away, an error that is caught and forgotten.

## How it is checked

| Check | Result |
|---|---|
| `cargo test -p dcmm-core` | 716 tests pass (715 without RAR support) |
| `cargo test -p dcmm` | 113 tests pass, 1 live test on request |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `npm run lint` and `npm run build` (types, bundle) | clean |
| `npm run test:ui` | 411 interface checks pass |

All of it runs on GitHub for every version, which also builds the Windows
program with Microsoft's compiler, starts it and waits until it is up.

By hand, before 1.0:

- **Slow and failing.** Every interface check also with answers that take longer
  and come in another order, and at a third of the speed while a Windows build
  ran beside them; `tests/ui/monkey.mjs` clicks at random while requests fail.
- **Looks.** Every page and window by eye; `tests/ui/looks.mjs` measures the
  contrast of all text in every theme, and looks for what sticks out of small
  windows and for controls without a name.
- **Damaged data.** Every reader of the game's files (models, textures, sounds,
  animations, tables, layouts, VPKs, archives) and of what comes over the network
  was fed with damaged copies of real files and with made-up answers, millions of
  times, watching for a crash, endless work and too much memory.
- **In the running game**, on a Windows 11 PC with Deadlock from Steam: what
  each version brought was looked at there with the program that was published.
  [HISTORY.md](HISTORY.md) says for each what was seen.

Since 1.0.0.11 also the whole program on Linux, with stand-ins for Steam, the game,
a mod site, and a community server and its files: launching with and without mods,
changes that wait for the game to close, joining a server, the setup without a
game or a connection, and random clicks on every page.

The published program is built on Linux for Windows (`x86_64-pc-windows-gnu`)
and packed with the plain NSIS script; that is the one tried in the game.

What these cannot show: a friend joining a map, moving the mods between two
drives, a real proxy, sharing a profile between two PCs, and an update that
fails half way have been tried in tests only; the uninstaller in Wine only.

## Self-update

Requested after 0.1.0: DCMM should update itself. Chosen behaviour: download
quietly, install at the next start.

Where things are: the source is on `main` of
<https://github.com/ZHUM-REPO/dcmm>, the releases (a version file for each
channel in `channels`, and the installers, from 0.2.0 on) on its `updates`
branch. The private signing key is kept by the maintainer, outside the
repository. The installer carries the version in its name.

Versions are `major.stable.fixes.experimental` since 1.0.0.30: 1.2.0 is one for
Stable, 1.2.1 the same with reported bugs fixed, and 1.2.1.19 the nineteenth
Experimental version after that. Cargo, Tauri and npm write the last number behind
a plus sign.

| Decision | Why |
|---|---|
| Releases are published on an `updates` branch of the public repository (version files + installer), fetched from `raw.githubusercontent.com` | The session that maintains DCMM may push branches but not create GitHub Releases. A branch needs no extra service, and the files have stable addresses. |
| Every release is signed (Ed25519); the public key is built in, the private key is outside the repository | The download location alone is not trusted. Without the private key nobody can make DCMM install a file, even with control over the repository branch or the connection. |
| The signature covers version, SHA-256 and size; the installer's name and address are derived from the version and must match exactly | Nothing in the version file can point the updater at another file, host or path. Notes are unsigned and only shown as text. |
| Copies from before 1.0.0.30 are brought over by `latest.json` and `stable.json`, where the same installers stand under a number of the old kind (`1.30.0` for 1.0.0.30) | They counted `1.28.0` for `1.0.0.28` and cannot read a fourth number. What they left in the record of a waiting update is read in the old way. |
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

Known limits: a start through a `dcmm:` link or with a mod file leaves a waiting
update to the next plain start (the setup starts DCMM without arguments); DCMM
looks for a new version when it opens and closes and when Deadlock does, and a
failed look is not repeated in between; the status bar's "Check for Updates"
covers mods only.

The same log showed a warning from a first start: the hero list was fetched
twice at once and both writes of the cache used the same temporary file.
Temporary files are now unique per write (test added).

## Other mod sites

| Decision | Why |
|---|---|
| The format is Deadlock Mod Manager's ("dmm-source" 1.0) | A site is made once and works in both programs. The format is documented for everybody; DCMM's reader is written from that description. |
| A site is shown with all its addresses before it is added, and only these are asked | A file somebody else wrote decides where DCMM connects to. So the person sees it, a redirect is checked like the first address, and a change of the addresses stops the reading until somebody has looked again. |
| Only https, only hosts with a name | A description cannot make DCMM ask the router or another machine at home. |
| A server card is read over https only, up to 7 MB (small mods can be in it), at a click and never by a clock | It is a file on somebody else's web space that names an address the game goes to. The address has to pass the check a typed one does, and files the card names are handled like those of any community server. GitHub answers sixty times an hour without a login. |
| Files of a community server only after somebody agreed to the list | Its host writes the names, the sizes and the address, so nobody but the player can say whether to trust them. Exactly the list that was shown is fetched. |
| Such files also over http and from bare addresses, but never from the home network | Deadworks' format allows it, and the checksum comes from the server either way. Names are looked at again after they were looked up. |
| A map of the game or one put there by hand is never replaced | The server's version may be right for that server only. |
| The folders for servers are listed in `gameinfo.gi` for the length of a visit | What servers bring has no place in Valve's own matches. |
| A question before every install, which can be switched off for each site | Decided on 26 December 2026: nobody checks these files. GameBanana's install as before. |
| The list is kept in whole and searched here | A static site cannot search. It is read when the site is opened and older than half an hour, never in the background. |
| Mods of sites have numbers above 2^48 | Downloads, files and choices go by GameBanana's numbers everywhere; the new ones cannot meet them, and JavaScript still counts them exactly. |
| What a site does not say about NSFW counts as NSFW | Nobody has looked at its pictures either. |

## GameBanana's virus scan

| Decision | Why |
|---|---|
| A mod shows up once its scan result is known | Decided on 26 December 2026. It costs one more request for a page of the store, the one that brought the download counts before. |
| A mod with a finding is left out, and its file is never downloaded | A wrong alarm costs one mod of thousands; its place in the store says why it is missing. |
| A question for what was not scanned, no ban | New files wait for some minutes, and GameBanana cannot open every archive. |
| The shell asks again when a download begins | Updates, shared profiles and links do not come by a card, and a day may have passed. |

## Plugins

| Decision | Why |
|---|---|
| The script runs in a worker, the page around it is DCMM's | Nobody checks plugins. A page of their own, even in a sandboxed frame, can still reach the internet and freeze the window. A worker has no page, no storage and no connections; what it wants to show is built anew from harmless elements. |
| A plugin hands over HTML and gets named events back | That is easy to write without a framework, and all of it can be looked through before it is shown. |
| What it may do stands in its manifest and is shown before it is added | There are only five things, each in plain words, and the hosts it asks. A newer version shows what it wants more. |
| No rights for each click, but a question for each mod it adds and each page it opens | These two leave the plugin: a file in the game, an address in the browser. |
| No passwords and no file fields | Somebody could take the plugin's page for DCMM's. A line above it says whose it is. |
| Off until somebody switches plugins on | Most people need none. |

## Not included (present in Deadlock Mod Manager)

The full comparison, group by group, with what depends on DMM's servers, is in
[FEATURES-VS-DMM.md](FEATURES-VS-DMM.md). Still missing, in short: other
languages; and what needs a server of DCMM's own: a community library of
crosshairs, cloud backup, squads, reports of broken mods, and a list of every
mod file to recognize one by. Left out on purpose: next-match skins.
