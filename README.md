# Deadlock Custom Mod Manager (DCMM)

A desktop mod manager for Valve's **Deadlock**: find mods on GameBanana, install
and update them, order them, switch between profiles, and start the game with
or without them. It also repairs mods that a game update broke, and lets you
make skins, sounds and pictures of your own. Built with Tauri 2 (Rust) and
React + TypeScript.

**[Download DCMM for Windows 10 and 11](https://github.com/ZHUM-REPO/dcmm/tree/updates)**:
run the setup program once, and DCMM keeps itself up to date.

DCMM is an unofficial community tool. It is not affiliated with or endorsed by
Valve, GameBanana, or any other mod manager.

![Dashboard](docs/screenshots/dashboard.png)

| | |
|---|---|
| ![Mods Store](docs/screenshots/browse.png) | ![Mods Library](docs/screenshots/library.png) |
| ![Hero Skins](docs/screenshots/skins.png) | ![Server Browser](docs/screenshots/servers.png) |
| ![Your profile](docs/screenshots/profile.png) | ![Stats](docs/screenshots/stats.png) |
| ![Crosshairs](docs/screenshots/crosshair.png) | ![Themes](docs/screenshots/themes.png) |

The pictures show the interface with sample data.

## Getting it

The [page of the `updates` branch](https://github.com/ZHUM-REPO/dcmm/tree/updates)
links the setup program for Windows 10 and 11. Run it once; from then on DCMM
updates itself. It installs for your Windows account only and needs no
administrator rights.

The setup program is not code-signed, so Windows may say "Windows protected your
PC" the first time: choose **More info**, then **Run anyway**.

Two channels, to choose in **Settings > Application**:

- **Experimental**: every version as soon as it is there. Every copy starts here.
- **Stable**: finished versions that were tried in the running game.

Version 1.2.0 is one for Stable, 1.2.1 the same with bugs fixed, and 1.2.1.19 the
nineteenth Experimental version after that.

On Linux DCMM can be [built from source](docs/DEVELOPMENT.md).

## What it can do

[docs/GUIDE.md](docs/GUIDE.md) describes all of this in detail.

**Find and install mods**

- Browse GameBanana's mods, sounds, works in progress and collections, with
  search, orders and filters by hero, category, date and NSFW, and favorites.
  Sounds play right from their cards.
- Downloads with pause, resume and retry, checked against GameBanana's checksum.
- Asks what GameBanana's virus scan found before it shows a mod, and leaves out what
  did not pass.
- `.zip`, `.7z`, `.rar` and bare `.vpk` files, also dropped on the window.
- Mods from other sites that you add, with a question before each install.
- Asks before you switch on a mod that needs another one which is missing or off.

**Your library**

- Load order, profiles, variants of one mod, tags, notes, a hero filter, and
  groups that are switched together or take turns at each launch.
- Says which mods change the same game files, and which one wins.
- Updates with the author's notes, copies of former versions, snapshots.
- Finds the GameBanana page of a mod you added from a file.
- Shares a profile as a code, and exchanges libraries with other mod managers.

**Skins and making your own**

- One or several skins per hero, a shuffle, and a 3D preview in the game's own
  animations, with cloth and effects.
- Other colors and patterns for a skin, hidden parts, your own pictures and
  sounds for a hero, other colors for abilities.
- A page for people who make mods: every new state goes straight into the game.

**Old mods**

- Finds mods that a game update broke (texts, skins, skeletons, lists of heroes
  and items) and repairs most of them, without changing their files.

**Playing**

- Starts Deadlock with or without mods and shows each step; nothing is changed
  while the game runs.
- After a crash it says what is different from the last time the game ran well,
  and it finds a broken mod in a few launches.
- If you like, Deadlock has mods only when it is launched from DCMM.
- Launch options as switches, crosshairs, `autoexec.cfg` with a library of
  commands, performance configs.
- The public list of community servers, and the maps and files they need, which
  it fetches when you say so; a list of your own, also for a friend's server behind
  Steam's relays or [one with a card](docs/SERVER-CARD.md); custom maps; a choice of the places Deadlock may use servers in.

**Statistics**

- Heroes, your matches with details, by date and season, line-ups for a party, a
  live view of the match you play, and Deadlock Wrapped, from the community's
  Deadlock API.
- Pages of your own on your profile, with the tiles you choose.

**And**: a setup for the first start, ten themes and your own, looks for the
seasons, plugins that are closed off from everything they do not name, shortcuts,
notifications, a status for Discord, and a log that records what DCMM does. What you
do not need can be put away: "Only mods" leaves nothing but the mods.

## What it touches, and what goes out

**In the game's folder** DCMM puts VPKs into `game/citadel/addons`, adds marked
lines to `gameinfo.gi`, and writes `autoexec.cfg`, the crosshair, fonts of mods
and a performance config if you use them. It keeps what was there before and can
[take back everything](docs/DEVELOPMENT.md#undoing-everything); files that you
put there yourself are left alone.

**Over the network** it talks to GameBanana (store, downloads), deadlock-api.com
(statistics), GitHub (its own updates), Steam, Deadworks (the list of community
servers, while that page is open), the servers on it and in your list, the places
where they keep the files you agreed to download, the mod sites you add, and the
addresses your plugins named. DCMM itself has no accounts and collects nothing
about you.

Only when you switch it on: your status goes to the Discord app on your PC, keys of
matches go to deadlock-api.com, DCMM signs in to your Steam account for the keys of your
own matches, and what you say about a mod's file goes to DCMM's own small server
([server/](server/README.md)), which keeps no names, accounts or addresses.

**Its own data** is in `%APPDATA%\com.dcmm.modmanager` (Linux:
`~/.local/share/com.dcmm.modmanager`), the log in
`%LOCALAPPDATA%\com.dcmm.modmanager\logs`. Settings has buttons that open both.
**Settings > Storage** moves the mods to another folder or drive.

**Portable copy**: create a folder named `dcmm-data` next to `dcmm.exe`, and
DCMM keeps everything in there and writes nothing to the registry. A portable
copy announces new versions but does not install them.

## What it does not do

- What needs a server of its own: cloud backup of profiles, a community
  crosshair library, squads, reports of broken mods.
- GameBanana's "1-Click Install" buttons do not open DCMM: they exist only for
  mod managers registered with GameBanana.
- English is the only language of the interface.

DCMM was written from scratch after looking at what
[Deadlock Mod Manager](https://deadlockmods.app) offers; the two are compared in
[docs/FEATURES-VS-DMM.md](docs/FEATURES-VS-DMM.md). That application is licensed
under GPL-3.0, and DCMM contains none of its code.

## When something is wrong

**Deadlock is not found.** Settings > Game > "Choose folder…", and pick the
folder named `Deadlock` (the one that contains `game`).

**Mods do not show up in the game.** Look at the status bar at the bottom. "Mods
off" means that `gameinfo.gi` does not load them; click it. A game update
replaces that file, and "Launch modded" puts it right again.

**A mod looks broken.** Its page in the library says whether it is outdated and
whether DCMM can fix it. "Launch without mods" shows whether mods are the cause,
and **Find a broken mod** in the library finds out which.

**The game does not start, or says something about `gameinfo.gi`.** Settings >
Game > **Reset with Steam** puts the original file back; then switch **Load
mods** on again.

**Something else.** **Report a problem** at the bottom of the window (or **Report** on an
error message) saves one file that shows what happened, and opens the page for
[reports](https://github.com/ZHUM-REPO/dcmm/issues), filled in. Your Steam account, passwords,
notes and pictures are not in the file, and nothing is sent until you send it there.

## For developers

- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md): building, testing, publishing, and
  how it is put together
- [docs/DESIGN.md](docs/DESIGN.md): the decisions behind it
- [docs/REPORTS.md](docs/REPORTS.md): how to read a report somebody sent
- [docs/HISTORY.md](docs/HISTORY.md): what each version brought and how it was
  checked

## License

MIT, see [LICENSE](LICENSE). Deadlock is a trademark of Valve Corporation. Mods
belong to their authors.
