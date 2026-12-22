# DCMM compared with Deadlock Mod Manager

What [Deadlock Mod Manager](https://deadlockmods.app) (DMM) offers that DCMM
does not, in groups. From 0.5.0 on, each item is added as a version of its
own, from the top of this list; a row says "since 0.x.0" once it is there.

**Sources.** DMM's own documentation and interface text, read from its public
repository at commit `92ed408` (14 December 2026, desktop version 2.4.0):
`apps/docs/content/docs/using-mod-manager/*.mdx` (published as
<https://docs.deadlockmods.app/using-mod-manager/features> and the pages next
to it), `apps/desktop/CHANGELOG.md` and `apps/desktop/src/locales/en.json`;
and DMM 2.3.0 running on Windows next to DCMM. Items marked **2.4** are in the
changelog's 2.4.0 section, so the 2.3.0 release does not have them yet.

DMM is licensed GPL-3.0. Nothing here means copying its code, name or artwork:
each item would be written for DCMM from the description of what it does.

Marks used below:

- **S** needs DMM's own servers or a DMM account. DCMM has no server, so the
  item can only be built in a server-less form (described where one exists).
- **R** DMM itself labels it experimental or warns about a risk.
- **L** large: a project of its own rather than part of an update.

## 1. Mods Store and mod pages

| DMM | DCMM today |
|---|---|
| Favorites: save a mod, filter the store by favorites | since 0.6.0: bookmark on cards and mod pages, "Favorites" filter in the store |
| Sections for mods, sounds, works in progress and (optional) custom maps | since 0.7.0: tabs for mods, sounds and works in progress, and a Maps tab that is switched on in Settings |
| Include *or exclude* heroes and categories; hide outdated mods; "Added" and "Updated" date filters; quick filters (NSFW only, audio only, maps only, and hiding those) | since 0.8.0: a Filters panel leaves out any number of categories and heroes, hides outdated mods and filters by added/updated date (applied by DCMM while it pages through GameBanana's list); since 0.18.0 the ticks can also be the only ones shown ("Show only them"), and "NSFW only" is there. Audio and maps: DCMM has a Sounds tab and a Maps tab, and Maps can be ticked like any category |
| Sort by downloads, rating, release date, last update | newest, last updated, likes, views, downloads (since 0.4.0 also together with a search and a category); since 0.9.0 also oldest, name (A to Z, Z to A), most commented and latest comment, with comment counts on the cards; no rating, because GameBanana has none (likes are the nearest) |
| Grid or list view (**2.4**), pages or continuous scrolling, a default sort | since 0.10.0: grid or list view (remembered), continuous scrolling as a setting (pages stay the default), and a default order in Settings that Reset goes back to; since 0.4.0 the store keeps its section, search, category, order and page, and order and category survive a restart. Since 0.17.0 the list is also put back at the scroll position you left it at |
| Mod page: image and video gallery, requirements checked against your profile, author changelog, license tab (**2.4**), comments, "View original post", "Support the author" | pictures, description, files, audio preview, credits, links; since 0.11.0 also requirements checked against the active profile, the author's changelog, comments (read-only, most popular first), a License tab with the author's terms, and buttons for the author's video and donation links. Since 0.19.0 YouTube and Vimeo videos play in the gallery after a click (nothing loads before), each comment has "Reply on GameBanana", and a mod whose author turned comments off says so. "Open on GameBanana" is DCMM's "View original post"; as in DMM, replies are counted and answered on GameBanana |
| Notices on a mod: outdated, obsolete, stale (many open reports), withheld by GameBanana staff, updated recently | since 0.12.0: "Obsolete" and "Outdated" flags on cards, and notices on the mod's page for obsolete, outdated, withheld and updated in the last 7 days. Not there: "stale", which counts broken-mod reports on DMM's server (**S**) |
| Author pages | since 0.13.0: the author's name on a card or a mod's page opens their picture, join date, subscribers, donation links and everything they published for Deadlock, with the store's search, order and filters. Not there: the "verified author" badge, socials and Commission button, which come from DMM's own service (**S**) |
| Collections | since 0.14.0: a Collections tab with GameBanana's collections for Deadlock (search, order, size filter), a collection's page with a search inside it, and downloading all of its mods or the ticked ones in one go. Not there: DMM's "Featured this week" row, which is chosen on its server (**S**) |
| Mod of the week, trending rows, announcements (**S**: chosen on DMM's server) | since 0.15.0, in a server-less form: the dashboard's banner starts with GameBanana's own top mod of the week, a "Trending on GameBanana" row shows its top mods of today, the week and the month, and a "Featured by GameBanana" row shows what its staff featured (also a filter in the store). Since 0.20.0 also a "Latest mods" card, a "Random" hero button, and "See all" opens the store with the row's own category and order. Announcements are left out on purpose: they are news from DMM's team, which DCMM has no counterpart for |
| Locally cached catalogue from DMM's API, with download counts (**S**) | since 0.16.0, in the server-less form ZZ chose: cards show download counts, which DCMM asks GameBanana for a page at a time and remembers for a day. The list itself is still asked from GameBanana directly; a full local copy was not chosen |

## 2. Downloads

| DMM | DCMM today |
|---|---|
| Pause and resume | since 0.22.0: Pause and Resume on the Downloads page (and Resume on the mod's page); a paused download, or one cut off by the connection, continues where it stopped (HTTP Range, checked before use); unfinished downloads come back paused after a restart; every file is compared with GameBanana's MD5 checksum |
| Choose files or variants in a picker when downloading | since 0.23.0: tick several files on a mod's page and press "Download selected" (since 0.49.0 into one library entry, as its files; the first one ticked is in use); after a download with several VPKs a picker asks which to use. Unlike DMM, files that are not picked are kept, so the choice can be changed later on the mod's library page |
| Optional faster downloads in four parts; other download servers when one fails | since 0.28.0: **Settings > Mods > Faster downloads** fetches files of 8 MB or more in up to 4 parts at once from one server (a server that sends no parts gets an ordinary download; each part pauses and resumes on its own); a server that fails, goes quiet for 20 seconds or lacks the file is left for another of GameBanana's file servers (their list comes from GameBanana's API), continuing from the last byte. No server picker: DMM removed its own in 2.2.0 |
| "This is slow / GameBanana is limiting downloads" notices | since 0.29.0: a running download says when it is slow (under about 150 KB/s over ten seconds, until over 300 KB/s) and when its server has sent nothing for 5 seconds or more (DCMM moves on after 20); GameBanana limiting downloads (HTTP 429, or 503 with Retry-After from gamebanana.com) stops the download with its bytes and says when to try again, without going around the limit through other servers |

## 3. Mods Library

| DMM | DCMM today |
|---|---|
| A downloaded mod stays off until you enable it; views All / Downloaded / Installed | since 0.30.0: **Settings > Mods > Switch new mods on** (on by default, as before) keeps every new mod off until it is switched on, and its download says so (the setting has been in DCMM's settings file since 0.5.0, without a switch). The library's Enabled and Disabled filters are DMM's Installed and Downloaded views. Since 0.4.0 a new mod is switched off while Deadlock runs, since 0.5.0 switched on when the game closes |
| Manage Files: change which files of an archive are installed, "needs download" | since 0.31.0: **Manage files** on a library mod's page counts the VPKs switched on (all of an archive's VPKs are kept since 0.23.0, so any can be switched on later) and, for a GameBanana mod, lists its other files there as needs download, with Download and archived files on request. Since 0.49.0 a GameBanana page is one library entry, as in DMM: its files are listed with **Use this one** (switches the files that change the same things off), an update per file and Remove. Switching off the last VPK switches the mod off, as unticking everything does in DMM |
| (not in DMM; asked for by the user) | since 0.24.0: the library can be listed by "Recently downloaded", newest download or update first |
| Hero conflict warning when a second mod for a hero is enabled: swap, keep both | since 0.32.0: switching on a skin while another skin for that hero is on (in the library, on a card or on the mod's page) asks Swap / Keep both / Cancel; **Settings > Mods > Ask when a second skin for a hero is switched on** turns it off. Conflicting files are shown as before |
| "Change Mods Order" dialog, including the order of VPKs inside one mod | the load order is set by dragging in the library list (or its arrow buttons) instead of a dialog; since 0.33.0 the VPKs inside a mod are ordered with up and down buttons under **Manage files** (the higher one wins) |
| Select several mods and enable, disable or delete them together | since 0.34.0: **Select** in the library (list and cards) with tick boxes, a click on the mod, Shift-click for a range and Select all; the bar enables, disables, updates or removes the selection, and enabling asks first when a hero would have two skins on. DMM's selection bar can also copy a list of the selected mods (see the next row) |
| Copy the mod list (enabled mods or all) to the clipboard, also for a selection | since 0.35.0: **Copy enabled mods** and **Copy all mods** below the library, and **Copy** in the selection bar: one line per mod in load order with its GameBanana page; disabled mods are marked where they are listed, local mods say so |
| Unrecognized files in `addons`: review, show in folder, delete one or all, analyze (**S**: matched against DMM's database) | since 0.36.0: **Review files** on the notice lists each unrecognized VPK with what it holds (kind, hero, files, size, chunk files), with Show in folder, Add to library and Delete (asked first), and Add all / Delete all; **Hide** keeps the notice away until the files change. Analyze needs DMM's database (**S**); instead a file added to the library can be linked to its page by comparing downloads (since 0.4.0) |
| Add Local Mod with a form (name, category, cover, hero), from a folder, several VPKs as one mod (**2.4**), bundled fonts | since 0.37.0: **Add local mod** in the library: VPK files, one archive or a folder; each VPK is read first (kind, hero, files, chunk files), the order can be changed and files left out; one mod (in the order shown) or separate mods; name, category, hero, cover picture and description. The quick ways stay (Add mod files, drop, "Open with"). Not taken over: installing fonts that come with a mod into Windows |
| Replace the VPKs of a local mod | since 0.38.0: **Replace files** on a local mod's page: VPKs, an archive or a folder; the current and the new files are listed first (order can be changed, unreadable files are left out); the mod keeps its name, details, place and on/off state, and the old files are backed up when that setting is on. Refused while Deadlock runs. DMM wants one new VPK per installed one; DCMM takes any number |
| Batch update dialog that lists what will be installed; Force Update; Reinstall Mod | since 0.39.0: **Update all** opens a dialog with each mod's installed and new file (version, date, size), the author's notes since the installed file, a tick box to leave a mod out and **Skip** to hide an update until a newer file comes out. Since 0.40.0 **Force update** (the newest file in place of yours when no update was found) under Manage files; any other file of the mod can be downloaded into it and used (0.49.0). Since 0.41.0 **Reinstall** on a GameBanana mod's page downloads the file you have again (or the newest, if GameBanana no longer has yours) |
| Right-click menu: share source link, show installed files | since 0.42.0: right-click (or the menu key) on a library row or card: Open, Enable/Disable, Select, **Copy link**, **Show in game folder** (the mod's VPK in `addons`), Open storage folder, and Update, Reinstall and Remove where they apply |
| "Files missing" detection for files deleted outside the manager | since 0.43.0: such a mod stays in the library marked **Files missing** (badge, notice, filter, a note on its page) and is left out of the game until **Download again** (GameBanana) or **Replace files** (local) puts its files back; before, it was dropped at start without a word |
| Report a broken mod; broken counts (**S**) | no |
| Import from and export for other mod managers (Mod Interchange Format, Grimoire) | since 0.44.0: **Export for other mod managers** writes a Mod Interchange bundle (mods with every VPK, keys, origin, on/off state and order; optionally profiles and crosshair presets). Since 0.45.0 **Import from other mod managers** reads a bundle (its folder or `mod-interchange.json`), lists each mod as new, in your library or with files missing, and copies the chosen ones in with their details, origin, unused variants switched off, on/off state and order after your own mods; profiles go into one of the same name or a new one, crosshair presets join the saved ones, DCMM remembers what each bundle mod became (importing again adds nothing), and copies the other manager left in `addons` are found and can be deleted. Not taken over: reading Grimoire's own files directly (DMM's live reader) and DMM's hash lookup for imported local files (**S**); those can be linked to GameBanana by hand |
| Mod health after game updates: checks every mod against the game build and applies verified fixes (**L**) | since 0.25.0, for in-game text: every mod's copies of the game's text files are compared with the game's current files; outdated mods get a badge, a "Fix N mods" banner, Fix / Use original files on their page, a question before launching and a setting to fix automatically. The fix is a VPK of DCMM's own ahead of every mod, rebuilt when the game or the mod changes. Since 0.26.0 for hero models too: the footstep sound block of skins made before the 16 October 2026 update is renamed, and since 0.27.0 camera and aim points in the old frame are converted to the current one. Not yet: DMM's other model repairs (skeletons, animations, missing camera data for even older models) and VData tables |

## 4. Hero Skins

| DMM | DCMM today |
|---|---|
| Sounds and other hero mods listed separately from skins | skins only |
| Setting to allow several skins per hero | one skin per hero |
| Skin randomizer: shuffle chosen skins at every launch | no |
| 3D preview of supported models (**L**) | no |
| Next-match skins and hero portraits (**R**: "a penalty can't be ruled out", Windows only) | no |

## 5. Profiles

| DMM | DCMM today |
|---|---|
| A description per profile | name only |
| Share a profile as a Profile ID, preview and import one (**S**) | no; server-less form: export a profile as a code or file that lists GameBanana items, import it elsewhere |
| Cloud backup of profiles (**S**, account) | no |

## 6. Customization

| DMM | DCMM today |
|---|---|
| Community crosshair library; publish your own (**S**, account) | editor, presets, share codes |
| Autoexec command library to pick commands from | plain editor |
| Background image behind the app (URL or file, opacity, blur) | themes and theme builder |
| 18 interface languages | English |
| Customizable keyboard shortcuts (**2.4**), menu bar, zoom | only Ctrl+S in the autoexec editor and Escape in dialogs |
| Volume for audio previews; reduced-motion and decoration switches | no |

## 7. Game setup, launch and recovery

| DMM | DCMM today |
|---|---|
| "Stop Game" while Deadlock runs; a question before any change to the game folder while it runs | since 0.4.0 downloads and imports are held and a launch is refused. Since 0.46.0 **Launch modded** turns into **Stop game** while the game runs (asks first, then ends the game's processes), and with **Settings > Mods > Wait for Deadlock to close before changing its files** (on by default) every other change is saved and goes into the game folder by itself when the game closes; **Apply** asks first (Apply anyway / Cancel, DMM's "Change anyway"), and taking or deleting unrecognized files waits. DMM refuses the change instead of keeping it for later |
| `gameinfo.gi` panel: validate, create and restore a backup, reset to vanilla, open in editor | switch on/off, show search paths. Since 0.47.0 **Settings > Game** checks the file (SearchPaths block, braces, stock paths, DCMM's lines, addons listed once and with Mod/Write when first, other tools' lines), lists the kept copies (mods on/off) with **Restore** (asks; the current file is kept first; unreadable copies refused) and **Back up now**, **Open in editor** (Notepad on Windows) and **Reset with Steam** (Steam's Verify integrity of game files; DMM downloads a stock file from its server, **S**) |
| Custom Steam path | game folder can be chosen. Since 0.48.0 **Settings > Game > Steam folder** shows the Steam folder in use (found automatically, or the one the game was found through) and takes one chosen by hand: it must have a `steamapps` folder, its libraries are looked at first when the game is detected, and **Find it automatically** gives it up. DCMM starts the game through Steam's own `steam://` links, so the folder is not needed for launching |
| Launch options as a list of switches plus your own; vanilla-mode option | one text field |
| Launch progress with steps and cancel; map-command and map-mod warnings before launch | since 0.4.0 a launch dialog with DCMM's own steps that waits until the game is open; Cancel since 0.5.0; no map warnings |
| Notice while Steam is updating Deadlock; patch notes from the notice | patch notes on the dashboard |
| Crash check after launch with what changed since the last good session; names the mod when the crash log points at one | no |
| "Find a broken mod": turns mods off in rounds and narrows down the culprit | no |
| Automatic `addons` backups with retention | manual snapshots, backup before update |
| Tools: clear catalogue or download cache, clear mod data, "Nuke & Reinstall" everything in order | "Remove all mods" |
| Network: proxy, download-server choice, connection test and diagnostics | system proxy only |
| Privacy & Content: likely-NSFW handling, blur strength, per-item choices | since 0.4.0 its own part of Settings: NSFW mods hidden, blurred or shown, plus a switch in the store; no likely-NSFW guess, blur strength or per-item choices |
| Logging: bundle for troubleshooting, game crash dumps | log viewer and folder |
| Update channels (stable, nightly), "What's new" after an update, About page | automatic updates; since 0.21.0 a What's new window after an update (every version since the one you had, added / changed / fixed) and in Settings > Application; no channels, no About page |

## 8. Separate features

| DMM | DCMM today |
|---|---|
| Performance configs: community `gameinfo.gi` tunings with an editor, history and `video.txt` handling (**L**, **R** experimental) | no |
| Mod Foundry: recolor and edit hero skins, 3D preview, export a VPK; Modding page with live test (**L**) | VPK inspector only |
| Stats: match overview, heroes, items, party, live match (**L**; live view needs a HUD mod) | hero win and pick rates |
| Match data sharing through the Steam login stored on the PC | not planned: it acts through the Steam account |
| Server Browser with a public directory, required maps and addons check, join flow, map launch and invites (**S** for the directory) | a list you keep yourself, with live status |
| Server Picker: block relay locations to steer matchmaking | no (there is a separate "Deadlock Server Blocker" project) |
| Discord game presence | no |
| Squads and friends (**S**, account) | no |
| Plugins, mod sources, browser builders, 1-click installs from other sites (**R** experimental) | `dcmm:` links |
| Telemetry and sign-in | none, on purpose |

## What cannot be taken over as it is

- Everything marked **S** runs on servers DMM operates: its API with the cached
  catalogue and download counts, the file-fingerprint database behind "Analyze
  Local Addons", broken-mod reports, Profile IDs, cloud backup, community
  crosshairs, squads, announcements and the mod of the week. Using that API
  from another application needs the DMM team's permission. Where a
  server-less form makes sense it is named in the table.
- Next-match skins and match data sharing touch the running game or the Steam
  account; DMM's own pages carry warnings for both. They are left out unless
  asked for explicitly.

## Suggested order

Group 1 (Mods Store and mod pages) is done, in 0.6.0 to 0.20.0: what is left
there needs DMM's servers (**S**) or was decided against (announcements, a
full local copy of the catalogue). 0.21.0 added the What's new window from
group 7, because it was asked for. Group 2 started with pause and resume
(0.22.0) and the file picker (0.23.0). Asked for in between: the "Recently
downloaded" order (0.24.0) and DMM's fix for mods made before a game update
(0.25.0 text, 0.26.0 and 0.27.0 hero models). Faster downloads and other
servers followed in 0.28.0 and the download notices in 0.29.0, which
finished group 2. Group 3 started with 0.30.0 (new mods can stay off) and
0.31.0 (Manage files), 0.32.0 (the hero conflict question), 0.33.0 (the
order of VPKs inside a mod), 0.34.0 (selecting several mods), 0.35.0
(copying the mod list), 0.36.0 (reviewing unrecognized files), 0.37.0
(the Add local mod form), 0.38.0 (replacing a local mod's files), 0.39.0
(the update dialog), 0.40.0 (Force update), 0.41.0 (Reinstall), 0.42.0
(the right-click menu), 0.43.0 (files missing), 0.44.0 (export for other
mod managers) and 0.45.0 (importing from them), which finished group 3: what
is left there needs DMM's servers (**S**) or is the rest of DMM's model
repairs (**L**). Group 7 started with 0.46.0 (Stop game, and changes that
wait for the game to close), 0.47.0 (the gameinfo.gi tools) and 0.48.0 (a
Steam folder chosen by hand). 0.49.0 made a GameBanana page one library
entry with its files as variants, as in DMM. Next:

1. **Game setup and recovery** (group 7): builds on the running-game detection
   added in 0.4.0.
2. **Hero Skins, profiles and customization** (groups 4 to 6), server-less
   forms where needed.
3. The separate features (group 8), one at a time.
