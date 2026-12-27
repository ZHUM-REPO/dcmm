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
| Include *or exclude* heroes and categories; hide outdated mods; "Added" and "Updated" date filters; quick filters (NSFW only, audio only, maps only, and hiding those) | since 0.8.0: a Filters panel leaves out any number of categories and heroes, hides outdated mods and filters by added/updated date (applied by DCMM while it pages through GameBanana's list); since 0.18.0 the ticks can also be the only ones shown ("Show only them"), and "NSFW only" is there (since 0.103.0 in one list: NSFW Shown, Hidden or Only). Audio and maps: DCMM has a Sounds tab and a Maps tab, and Maps can be ticked like any category |
| Sort by downloads, rating, release date, last update | newest, last updated, likes, views, downloads (since 0.4.0 also together with a search and a category); since 0.9.0 also oldest, name (A to Z, Z to A), most commented and latest comment, with comment counts on the cards; no rating, because GameBanana has none (likes are the nearest) |
| Grid or list view (**2.4**), pages or continuous scrolling, a default sort | since 0.10.0: grid or list view (remembered), continuous scrolling as a setting (pages stay the default), and a default order in Settings that Reset goes back to; since 0.4.0 the store keeps its section, search, category, order and page, and order and category survive a restart. Since 0.17.0 the list is also put back at the scroll position you left it at |
| Mod page: image and video gallery, requirements checked against your profile, author changelog, license tab (**2.4**), comments, "View original post", "Support the author" | pictures, description, files, audio preview, credits, links; since 0.11.0 also requirements checked against the active profile, the author's changelog, comments (read-only, most popular first), a License tab with the author's terms, and buttons for the author's video and donation links. Since 0.19.0 YouTube and Vimeo videos play in the gallery after a click (nothing loads before), each comment has "Reply on GameBanana", and a mod whose author turned comments off says so. "Open on GameBanana" is DCMM's "View original post"; as in DMM, replies are counted and answered on GameBanana |
| Sound mods play from their cards, one at a time, in the store, on the dashboard and in the library | since 1.0.0.22, with the time and how far it is; before that only on the mod's page |
| Search by the number or the address of a mod | since 1.0.0.22 in the store and the library |
| A warning when a mod is switched on whose requirements are missing | since 1.0.0.22: DCMM asks, and can switch on what is only off; also for several mods at once, and as a list in the mod's window |
| Notices on a mod: outdated, obsolete, stale (many open reports), withheld by GameBanana staff, updated recently | since 0.12.0: "Obsolete" and "Outdated" flags on cards, and notices on the mod's page for obsolete, outdated, withheld and updated in the last 7 days. Not there: "stale", which counts broken-mod reports on DMM's server (**S**) |
| Author pages | since 0.13.0: the author's name on a card or a mod's page opens their picture, join date, subscribers, donation links, contacts (since 1.0.0.18) and everything they published for Deadlock, with the store's search, order and filters. Not there: the "verified author" badge, socials and Commission button, which come from DMM's own service (**S**) |
| Collections | since 0.14.0: a Collections tab with GameBanana's collections for Deadlock (search, order, size filter), a collection's page with a search inside it, and downloading all of its mods or the ticked ones in one go. Not there: DMM's "Featured this week" row, which is chosen on its server (**S**) |
| Mod of the week, trending rows, announcements (**S**: chosen on DMM's server) | since 0.15.0, in a server-less form: the dashboard's banner starts with GameBanana's own top mod of the week, a "Trending on GameBanana" row shows its top mods of today, the week and the month, and a "Featured by GameBanana" row shows what its staff featured (also a filter in the store). Since 0.20.0 also a "Latest mods" card, a "Random" hero button, and "See all" opens the store with the row's own category and order. Announcements are left out on purpose: they are news from DMM's team, which DCMM has no counterpart for |
| Locally cached catalogue from DMM's API, with download counts (**S**) | since 0.16.0, in the server-less form ZZ chose: cards show download counts, which DCMM asks GameBanana for a page at a time and remembers for a day. The list itself is still asked from GameBanana directly; a full local copy was not chosen |

## 2. Downloads

| DMM | DCMM today |
|---|---|
| Pause and resume | since 0.22.0: Pause and Resume on the Downloads page (and Resume on the mod's page); a paused download, or one cut off by the connection, continues where it stopped (HTTP Range, checked before use); unfinished downloads come back paused after a restart; every file is compared with GameBanana's MD5 checksum |
| Choose files or variants in a picker when downloading | since 0.23.0: tick several files on a mod's page and press "Download selected" (or, since 0.100.0, "Download all"; also in the window of a mod you have) (since 0.49.0 into one library entry, as its files; the first one ticked is in use); after a download with several VPKs a picker asks which to use. Unlike DMM, files that are not picked are kept, so the choice can be changed later on the mod's library page |
| Optional faster downloads in four parts; other download servers when one fails | since 0.28.0: **Settings > Mods > Faster downloads** fetches files of 8 MB or more in up to 4 parts at once from one server (a server that sends no parts gets an ordinary download; each part pauses and resumes on its own); a server that fails, goes quiet for 20 seconds or lacks the file is left for another of GameBanana's file servers (their list comes from GameBanana's API), continuing from the last byte. No server picker: DMM removed its own in 2.2.0 |
| "This is slow / GameBanana is limiting downloads" notices | since 0.29.0: a running download says when it is slow (under about 150 KB/s over ten seconds, until over 300 KB/s) and when its server has sent nothing for 5 seconds or more (DCMM moves on after 20); GameBanana limiting downloads (HTTP 429, or 503 with Retry-After from gamebanana.com) stops the download with its bytes and says when to try again, without going around the limit through other servers |

## 3. Mods Library

| DMM | DCMM today |
|---|---|
| A downloaded mod stays off until you enable it; views All / Downloaded / Installed | since 0.30.0: **Settings > Mods > Switch new mods on** (on by default, as before) keeps every new mod off until it is switched on, and its download says so (the setting has been in DCMM's settings file since 0.5.0, without a switch). The library's Enabled and Disabled filters are DMM's Installed and Downloaded views. Since 0.4.0 a new mod is switched off while Deadlock runs, since 0.5.0 switched on when the game closes |
| Manage Files: change which files of an archive are installed, "needs download" | since 0.31.0: **Manage files** on a library mod's page counts the VPKs switched on (all of an archive's VPKs are kept since 0.23.0, so any can be switched on later) and, for a GameBanana mod, lists its other files there as needs download, with Download and archived files on request. Since 0.49.0 a GameBanana page is one library entry, as in DMM: its files are listed with **Use this one** (switches the files that change the same things off), an update per file and Remove. Switching off the last VPK switches the mod off, as unticking everything does in DMM |
| (not in DMM; asked for by the user) | since 0.24.0: the library can be listed by "Recently downloaded", newest download or update first |
| Groups of mods in a profile: drag mods into them, undo, switch a whole group, copy the grouping to another profile (2.0.0), one random mod of a group at each launch (**2.4**) | since 1.0.0.6: **Groups** in the library's list of orders: sections with names of your own, by dragging, by the mod's menu or for a selection; a switch for each, folding, order, Undo, **Copy to another profile**, and "One at random" at every modded launch |
| More than 99 enabled VPKs, spread over several addon folders (2.0.0) | since 1.0.0.7: up to 990, in folders of DCMM's own beside `addons`, listed in `gameinfo.gi` only while they are needed; snapshots hold all of them |
| Hero conflict warning when a second mod for a hero is enabled: swap, keep both | since 0.32.0: switching on a skin while another skin for that hero is on (in the library, on a card or on the mod's page) asks Swap / Keep both / Cancel; **Settings > Mods > Ask when a second skin for a hero is switched on** turns it off. Conflicting files are shown as before |
| "Change Mods Order" dialog, including the order of VPKs inside one mod | the load order is set by dragging in the library list (or its arrow buttons) instead of a dialog; since 0.33.0 the VPKs inside a mod are ordered with up and down buttons under **Manage files** (the higher one wins) |
| Select several mods and enable, disable or delete them together | since 0.34.0: **Select** in the library (list and cards) with tick boxes, a click on the mod, Shift-click for a range and Select all; the bar enables, disables, updates or removes the selection, and enabling asks first when a hero would have two skins on. DMM's selection bar can also copy a list of the selected mods (see the next row) |
| Copy the mod list (enabled mods or all) to the clipboard, also for a selection | since 0.35.0: **Copy enabled mods** and **Copy all mods** below the library, and **Copy** in the selection bar: one line per mod in load order with its GameBanana page; disabled mods are marked where they are listed, local mods say so |
| Unrecognized files in `addons`: review, show in folder, delete one or all, analyze (**S**: matched against DMM's database) | since 0.36.0: **Review files** on the notice lists each unrecognized VPK with what it holds (kind, hero, files, size, chunk files), with Show in folder, Add to library and Delete (asked first), and Add all / Delete all; **Hide** keeps the notice away until the files change. Analyze needs DMM's database (**S**); instead a file added to the library can be linked to its page by comparing downloads (since 0.4.0) |
| Add Local Mod with a form (name, category, cover, hero), from a folder, several VPKs as one mod (**2.4**), bundled fonts | since 0.37.0: **Add local mod** in the library: VPK files, one archive or a folder; each VPK is read first (kind, hero, files, chunk files), the order can be changed and files left out; one mod (in the order shown) or separate mods; name, category, hero, cover picture and description. Since 0.97.0 a skin without a cover gets a picture of its 3D model. The quick ways stay (Add mod files, drop, "Open with"). Since 0.98.0 fonts in the archive, the folder or the VPKs go into the game with the mod; its page shows them and can keep them out |
| Replace the VPKs of a local mod | since 0.38.0: **Replace files** on a local mod's page: VPKs, an archive or a folder; the current and the new files are listed first (order can be changed, unreadable files are left out); the mod keeps its name, details, place and on/off state, and the old files are backed up when that setting is on. Refused while Deadlock runs. DMM wants one new VPK per installed one; DCMM takes any number |
| Batch update dialog that lists what will be installed; Force Update; Reinstall Mod | since 0.39.0: **Update all** opens a dialog with each mod's installed and new file (version, date, size), the author's notes since the installed file, a tick box to leave a mod out and **Skip** to hide an update until a newer file comes out. Since 0.40.0 **Force update** (the newest file in place of yours when no update was found) under Manage files; any other file of the mod can be downloaded into it and used (0.49.0). Since 0.41.0 **Reinstall** on a GameBanana mod's page downloads the file you have again (or the newest, if GameBanana no longer has yours) |
| Right-click menu: share source link, show installed files | since 0.42.0: right-click (or the menu key) on a library row or card: Open, Enable/Disable, Select, **Copy link**, **Show in game folder** (the mod's VPK in `addons`), Open storage folder, and Update, Reinstall and Remove where they apply |
| "Files missing" detection for files deleted outside the manager | since 0.43.0: such a mod stays in the library marked **Files missing** (badge, notice, filter, a note on its page) and is left out of the game until **Download again** (GameBanana) or **Replace files** (local) puts its files back; before, it was dropped at start without a word |
| Report a broken mod; broken counts (**S**) | since 1.1.0.2, on DCMM's own small server and without an account: how many people say that a file crashes the game, looks or sounds wrong, does nothing or works, beside the files of a mod, in the update window, the crash check and the library ("Reported"). DCMM asks once whether that is wanted; what was said can be taken back in **Settings > Shared lists** |
| Import from and export for other mod managers (Mod Interchange Format, Grimoire) | since 0.44.0: **Export for other mod managers** writes a Mod Interchange bundle (mods with every VPK, keys, origin, on/off state and order; optionally profiles and crosshair presets). Since 0.45.0 **Import from other mod managers** reads a bundle (its folder or `mod-interchange.json`), lists each mod as new, in your library or with files missing, and copies the chosen ones in with their details, origin, unused variants switched off, on/off state and order after your own mods; profiles go into one of the same name or a new one, crosshair presets join the saved ones, DCMM remembers what each bundle mod became (importing again adds nothing), and copies the other manager left in `addons` are found and can be deleted. Not taken over: reading Grimoire's own files directly (DMM's live reader) and DMM's hash lookup for imported local files (**S**); those can be linked to GameBanana by hand |
| Mod health after game updates: checks every mod against the game build and applies verified fixes (**L**) | since 0.25.0, for in-game text: every mod's copies of the game's text files are compared with the game's current files; outdated mods get a badge, a "Fix N mods" banner, Fix / Use original files on their page, a question before launching and a setting to fix automatically. The fix is a VPK of DCMM's own ahead of every mod, rebuilt when the game or the mod changes. Since 0.26.0 for hero models too: the footstep sound block of skins made before the 16 October 2026 update is renamed, and since 0.27.0 camera and aim points in the old frame are converted to the current one. Since 0.88.0 for the game's tables (heroes, abilities and items, units and so on): the mod's own changes are told from what is only old in its copy and put onto the game's current table; since 0.89.0 also those of several mods to the same table (a setting). Since 0.92.0 skins from before the 22 January 2026 update, which name none of the game's present animations, get those, with the settings and points of the camera; bones that hang elsewhere now are put together anew. Since 0.93.0 skins for a hero's former model (twelve heroes got another one since 2024) are recognized, and the fix puts them in the place of the present one. Since 0.94.0 an old copy of a skeleton file in a mod makes way for the game's own, and the skin's bones are hung where that needs them. Since 0.110.0 the mod's own animations for that copy are carried over to the game's bones. Since 0.95.0 files that a mod needs and nobody has are named on its page, and a mod that has them but is off can be switched on there. Animations whose mod brings no old copy of the skeleton still need an update from the author: nothing says which bones they are for. Since 0.105.0 the layouts of HUD mods are held against the game's, and the parts that came since are named (those left out on purpose are not) |

## 4. Hero Skins

| DMM | DCMM today |
|---|---|
| Sounds and other hero mods listed separately from skins | since 0.64.0: a hero's other mods (voice lines, effects) are counted on its card and listed below its skins, each with its own switch |
| Setting to allow several skins per hero | since 0.65.0, and by default since 0.101.0: each skin is switched by itself (**Settings > Mods > Allow several skins per hero**); before a second one goes on, DCMM says which files both change and asks which one counts |
| Skin randomizer: shuffle chosen skins at every launch | since 0.66.0: **Shuffle** in a hero's window; "Launch modded" puts another of the ticked skins on every time. Since 1.0.0.22 also for all heroes at once, and with the hero's own look among them |
| 3D preview of supported models (**L**) | since 0.78.0: a mod's models in 3D (its page, the right-click menu, Hero Skins), each variant, compared with the game's own and with all mods that are on, weapon positions and other looks, save as a picture. Since 0.91.0 the hero moves in all of the game's animations. Since 0.112.0 what hangs on a model (coats, hair, straps, chains) hangs and swings as its cloth setup says, with a switch to hold it still. Since 0.113.0 the effects a model shows by itself (a glow, sparks, smoke) move on it, and glass is see-through. Since 0.114.0 the effects of abilities play with the movements they belong to, or one by itself from a list, also for a mod that changes only effects |
| Next-match skins and hero portraits (**R**: "a penalty can't be ruled out", Windows only) | no, on purpose: it touches the running game |

## 5. Profiles

| DMM | DCMM today |
|---|---|
| A description per profile | since 0.67.0 |
| Share a profile as a Profile ID, preview and import one (**S**) | since 0.68.0, without a server: a code or file with the GameBanana mods that are on, in order; importing one shows what it holds, makes a new profile and downloads what is missing |
| Cloud backup of profiles (**S**, account) | no (needs a server) |

## 6. Customization

| DMM | DCMM today |
|---|---|
| Community crosshair library; publish your own (**S**, account) | editor, presets, and since 0.116.0 the game's own settings and share codes (a community library needs a server) |
| Autoexec command library to pick commands from | since 0.69.0: 73 commands in ten groups with what each does, each tried in the game (0.117.0) and checked against the installed one. Since 1.0.0.10 every line of the file is, and those the game no longer knows are named and can be turned into comments |
| Background image behind the app (URL or file, opacity, blur) | since 0.70.0: from a file or a link, with strength and blur; themes and the theme builder were there before |
| 18 interface languages | English |
| Customizable keyboard shortcuts (**2.4**), menu bar, zoom | since 0.71.0: shortcuts for pages, settings, launching and the window, each can be changed; zoom from 70 to 160 %. No menu bar |
| Seasonal themes (Halloween, Christmas, New Year, Lunar New Year, Easter) with small games and hidden finds, by themselves | since 1.0.0.24, with DCMM's own colors, drawings and games; DCMM asks first, or does so always or never |
| Volume for audio previews; reduced-motion and decoration switches | since 0.72.0: the volume previews start at, and Movement (as in Windows, reduced, full); the background pattern has a switch of its own |

## 7. Game setup, launch and recovery

| DMM | DCMM today |
|---|---|
| A guided setup at the first start: a notice, the game's folder, mods that are there already, the network, match data, usage statistics | since 1.0.0.23, in seven steps, also with the theme, NSFW mods, when Deadlock has mods, and the extras; DCMM collects no usage statistics, so it does not ask about them |
| "Stop Game" while Deadlock runs; a question before any change to the game folder while it runs | since 0.4.0 downloads and imports are held and a launch is refused. Since 0.46.0 **Launch modded** turns into **Stop game** while the game runs (asks first, then ends the game's processes), and with **Settings > Mods > Wait for Deadlock to close before changing its files** (on by default) every other change is saved and goes into the game folder by itself when the game closes; **Apply** asks first (Apply anyway / Cancel, DMM's "Change anyway"), and taking or deleting unrecognized files waits. DMM refuses the change instead of keeping it for later |
| `gameinfo.gi` panel: validate, create and restore a backup, reset to vanilla, open in editor | switch on/off, show search paths. Since 0.47.0 **Settings > Game** checks the file (SearchPaths block, braces, stock paths, DCMM's lines, addons listed once and with Mod/Write when first, other tools' lines), lists the kept copies (mods on/off) with **Restore** (asks; the current file is kept first; unreadable copies refused) and **Back up now**, **Open in editor** (Notepad on Windows) and **Reset with Steam** (Steam's Verify integrity of game files; DMM downloads a stock file from its server, **S**). Since 1.0.0.11 the game's own file can come back whenever Deadlock closes, so that a start from Steam has no mods |
| Custom Steam path | game folder can be chosen. Since 0.48.0 **Settings > Game > Steam folder** shows the Steam folder in use (found automatically, or the one the game was found through) and takes one chosen by hand: it must have a `steamapps` folder, its libraries are looked at first when the game is detected, and **Find it automatically** gives it up. DCMM starts the game through Steam's own `steam://` links, so the folder is not needed for launching |
| Launch options as a list of switches plus your own; vanilla-mode option | since 0.52.0: a page of its own with switches, your own options with a name each, and leaving all out for "Launch without mods"; since 1.0.0.10 options the game does not know say so |
| Launch progress with steps and cancel; map-command and map-mod warnings before launch | since 0.4.0 a launch dialog with DCMM's own steps that waits until the game is open; Cancel since 0.5.0; since 0.53.0 it asks when autoexec.cfg loads a map or map mods are on |
| Notice while Steam is updating Deadlock; patch notes from the notice | since 0.54.0: a bar with Steam's progress, a question before launching, and after the update "mods on again" and the patch notes |
| Crash check after launch with what changed since the last good session; names the mod when the crash log points at one | since 0.55.0: what is different from the last good session, each with a way back, and the mod whose file the crash report names |
| "Find a broken mod": turns mods off in rounds and narrows down the culprit | since 0.56.0: in rounds, also mods that only break together |
| Automatic `addons` backups with retention | since 0.57.0: a snapshot before several updates (or every one), how many are kept is a setting |
| Tools: clear catalogue or download cache, clear mod data, "Nuke & Reinstall" everything in order | since 0.58.0 **Settings > Storage**: what takes how much space, clearing each kind, mods on another drive, "Place again"; since 0.59.0 **Reinstall your mods** downloads all or ticked ones again in order |
| Network: proxy, download-server choice, connection test and diagnostics | since 0.60.0: connection check for every service, file servers compared and one chosen, a proxy of your own |
| Privacy & Content: likely-NSFW handling, blur strength, per-item choices | since 0.4.0 its own part of Settings (hidden, blurred or shown, plus a switch in the store); since 0.61.0 also mods whose name says NSFW, blur strength, and Show / Hide remembered per mod |
| Logging: bundle for troubleshooting, game crash dumps; a menu entry that opens the page for reports; errors sent to the makers by themselves (Sentry) | log viewer and folder; since 0.62.0 a troubleshooting bundle without personal data, and the game's crash reports. Since 1.0.0.27 **Report a problem**: on error messages, on a page that broke, after a crash of DCMM and at any time from the status bar, with one file that shows what happened and the page for reports filled in. Nothing is sent by itself, on purpose |
| Update channels (stable, nightly), "What's new" after an update, About page | automatic updates; since 0.21.0 a What's new window; since 0.63.0 an About page with third-party notices; since 0.99.0 two channels, Stable (from 1.0 on) and Experimental |

## 8. Separate features

| DMM | DCMM today |
|---|---|
| Performance configs: community `gameinfo.gi` tunings with an editor, history and `video.txt` handling (**L**, **R** experimental) | since 0.77.0: paste or open a config, look at every setting next to the game's value, use one at a time; it survives game updates and comes out without a trace. Since 0.79.0 values can be changed, settings added, and a history undoes the last step or brings older versions back. Since 0.80.0 settings for `video.txt` as well, with the game's own names; what is changed in the game since is kept or taken back. Since 0.81.0 from archives and GameBanana pages, and downloads with a config in them say so. DMM's own presets are not taken over |
| Mod Foundry: recolor and edit hero skins, 3D preview, export a VPK; Modding page with live test (**L**) | since 0.82.0: other colors for a skin or a hero's own look, picked on the 3D model and saved as a mod of its own, which can be changed again. Since 0.83.0: pictures of your own for a hero's card, portrait, minimap and top bar icon and weapon, placed in the game's frames. Since 0.84.0: sounds of your own, or silence, for everything a hero is heard with. Since 0.85.0: hiding parts of a model, found by pointing at them. Since 0.86.0: colors of the effects of each ability and of the weapon. Since 0.87.0: any mod saved as one VPK. Since 0.90.0: twelve patterns in place of a color, shown on the model before they are saved. Since 0.91.0: the 3D preview shows a hero in all of the game's animations. VPK inspector. Since 0.96.0 the page **Making Mods** follows the VPK an editor writes, or a folder of compiled files, and takes each new state into the library and the game (not into a running game, as DMM's next-match skins do). Since 0.112.0 cloth swings in the 3D preview, since 0.113.0 the effects a model always has move there, since 0.114.0 those of abilities |
| Stats: match overview, heroes, items, party, live match (**L**; live view needs a HUD mod) | hero win and pick rates; since 0.50.0 a player profile, since 0.51.0 Deadlock Wrapped (not in DMM), since 0.73.0 match details with builds over time, since 0.74.0 tabs for heroes, items and people, since 1.0.0.8 all of it for a ranked season or from one date to another, and since 1.0.0.19 pages of one's own from tiles that can be added, dragged and widened. Since 1.0.0.9 **Stats > Party** rates every line-up a party can get from the heroes its players offer. Since 0.109.0 **Stats > Live match** shows the match while it goes on, through a script in the top bar that DCMM builds of the layout in use; DMM also looks up the other players' records, DCMM does not |
| Match data sharing: from Steam's download cache, for matches that ended, and (after 2.4) through the Steam account | since 0.121.0: **Settings > Match data**, off until switched on. Since 0.122.0 also through the player's Steam account, with a QR code for the Steam app; only for the player's own matches, not for those of friends or from a list of the service |
| Server Browser with a public directory, required maps and addons check, join flow, map launch and invites (the directory is Deadworks' own) | since 1.0.0.20 the public list of community servers from Deadworks, with search, filters, ping and players, beside a list you keep yourself; since 1.0.0.21 the maps and addons a server needs, listed first and fetched after a yes; since 1.0.0.26 games people host at home stand apart; since 0.75.0 map mods open their map and give friends the command to join; since 0.76.0 whether you have a server's map and which mod brings it, and who is playing; since 1.0.0.29 the list you keep yourself takes servers behind Steam's relays, by their Steam address, and since 1.0.0.30 by a server card, which says where a server is now ([SERVER-CARD.md](SERVER-CARD.md)) |
| Server Picker: block relay locations to steer matchmaking | since 0.107.0, together with the user's own Deadlock Server Blocker: Valve's places by region with ping and the matches played there, blocks for single places, regions, a ping limit or own choices, for Deadlock alone; Windows asks for each change. DCMM takes over the Server Blocker's rules. The Server Blocker's connection analyzer (jitter, traceroute, bufferbloat) and its self-test stay there |
| Hints at features that are easy to miss | since 0.108.0: twelve of DCMM's own, one at a time beside the control, at most one in twelve hours; **Settings > Application** switches them off |
| Notifications of the system while the app is in the background, waiting during a game (after 2.4) | since 0.118.0: **Settings > Application > Notifications**, off at first; during a game they wait and come in one |
| Place of messages, and one for each operation with its progress (after 2.4) | since 0.119.0: six places to choose from in **Settings > Application**; a download has one message with its progress |
| Discord game presence | since 0.106.0: **Settings > Discord** (off until switched on) shows where the player is in Deadlock, the hero with a picture and how many mods are on. Since 0.120.0 like DMM's next version: the size of the party (can be left out), own texts and pictures for everything, for each of ten parts of the game and for each hero, two buttons, what the list of members says, presets that can be given away as a code, and what Discord refuses is said. DMM also names the kind of match; it guesses it from the number of players, so DCMM leaves it out |
| Squads and friends (**S**, account) | no |
| Plugins, mod sources, browser builders, 1-click installs from other sites (**R** experimental) | `dcmm:` links. Since 1.0.0.1 mod sources in the same format: **Settings > Mod sources**, "Mods from" in the store, and a question before every install; since 1.0.0.2 with updates for their mods, since 1.0.0.5 with the parts an author lets people choose from and with buttons for websites. Since 1.0.0.3 plugins: **Settings > Plugins**, a page each, closed off from files, the internet and DCMM but for what stands in their manifest |
| Telemetry and sign-in | none, on purpose |

## What cannot be taken over as it is

- Everything marked **S** runs on servers DMM operates: its API with the cached
  catalogue and download counts, the file-fingerprint database behind "Analyze
  Local Addons", broken-mod reports, Profile IDs, cloud backup, community
  crosshairs, squads, announcements and the mod of the week. Using that API
  from another application needs the DMM team's permission. Where a
  server-less form makes sense it is named in the table.
- Next-match skins and DMM's live test touch the running game; DMM's own page
  carries a warning. They are left out unless asked for explicitly.
- Browser builders send a mod to DMM through a bridge between DMM and certain
  websites. Those sites do not know DCMM: a VPK made there is downloaded and
  dropped into DCMM's window. A site that wants to can use DCMM's own links.
- Themes made for streamers and artists, with their pictures and names, belong to
  them and to DMM. DCMM has its own, and any theme can be made or pasted in.
- The records of the other players in a live match: DCMM shows none, on purpose.
- Passing on the keys of friends' matches, or of matches from a list of the
  service: DCMM passes on only those of the player's own.

DMM was compared for the last time on 26 December 2026: its source as of 14
December (2.4.0), its documentation page by page, its list of changes, and every
text of its interface.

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
entry with its files as variants, as in DMM. 0.50.0 and 0.51.0 were asked for
in between (player profile, Deadlock Wrapped). Group 7 went on from 0.52.0 to
0.63.0, group 4 from 0.64.0 to 0.66.0, group 5 with 0.67.0 and 0.68.0 and
group 6 from 0.69.0 to 0.72.0. Group 8 has match details (0.73.0), the player
page's tabs (0.74.0), playing maps and server checks (0.75.0 and 0.76.0),
performance configs (0.77.0 and 0.79.0 to 0.81.0), the 3D preview (0.78.0) and
other colors for a skin (0.82.0), pictures (0.83.0) and sounds (0.84.0) of
your own for a hero, hiding parts of a model (0.85.0), the colors of ability
effects (0.86.0), and saving a mod as one VPK (0.87.0). 0.88.0 went on with
the repairs for old mods: the game's tables, and 0.89.0 with several mods that
change the same one. 0.90.0 added patterns to skins, 0.91.0 animations to the
3D preview, 0.92.0 gave old skins the game's animations, 0.93.0 put skins for
former models in the place of the present ones, 0.94.0 lets old copies of
skeletons make way for the game's, 0.95.0 names files a mod lacks, 0.96.0
follows a mod while it is made, 0.97.0 makes pictures of skins that have none,
0.98.0 puts the fonts of mods into the game, and 0.99.0 has two update channels.
0.100.0 to 0.103.0 were asked for on 24 December 2026: every file of a mod at
once, two skins of a hero with a warning, the library by hero, and one list for
NSFW mods. 0.104.0 puts right what the test in the running game found, and
0.105.0 checks HUD mods, 0.106.0 shows in Discord what is played, and 0.107.0
has the server picker, 0.108.0 "Did you know" hints, and 0.109.0 the live
match. 0.110.0 carries a mod's own animations over to the game's present
skeleton, the last of DMM's repairs for old models that was left, and has the
first part of the clean-up for 1.0. 0.111.0 puts right what the tests of 0.109.0
and 0.110.0 in the running game showed, 0.112.0 lets cloth swing in the 3D
preview, 0.113.0 shows the effects there that a model always has, and 0.114.0
those of abilities. 0.115.0 is the first part of the clean-up for 1.0, and
0.116.0 puts crosshairs into the game's own settings. 0.117.0 puts right what
real downloads and a day of tests in the game found. 0.118.0 has notifications
of the system, 0.119.0 lets the place of messages be chosen, 0.120.0 has a
Discord status of one's own, 0.121.0 shares match data, and 0.122.0 has the
Steam login for it. 0.123.0 to 0.126.0 are the rest of the clean-up, and
1.0.0 is the first version on the Stable channel. After it, on Experimental
first:

1. Plugins and other sources of mods, with a warning before anything from them
   is installed (decided on 26 December 2026). 1.0.0.1 has the sources,
   1.0.0.2 updates for their mods, 1.0.0.3 plugins, and 1.0.0.5 the parts of a mod
   and buttons for websites.
2. What GameBanana's own scan says about a mod's files, looked up before the mod
   shows up in the store (asked for on the same day): 1.0.0.4.
3. What this list had missed, found by going through DMM's own list of changes up
   to 2.4.0 once more: 1.0.0.6 has groups in the library, 1.0.0.7 more than 99 VPKs
   at once, 1.0.0.8 statistics by date and ranked season, 1.0.0.9 the line-ups of a
   party, 1.0.0.10 lines and options the game no longer knows,
   1.0.0.11 mods only when the game is launched from DCMM, 1.0.0.12 extras that can be
   put away, all at once if you like, 1.0.0.13 changes made in `gameinfo.gi` outside DCMM,
   1.0.0.14 a switch for the marks of updates, 1.0.0.15 more events for plugins,
   1.0.0.16 the game's own files for plugins, 1.0.0.17 earlier versions in mod sources,
   1.0.0.18 where to find an author, and 1.0.0.19 pages of one's own on the profile.
4. What going through DMM's own documentation page by page showed after that: 1.0.0.20
   has the public list of community servers, and 1.0.0.21 fetches what such a server needs.
5. The small things that were left: 1.0.0.22 has sounds that play from their cards, the
   question about mods that others need, the shuffle for all heroes, and the search by
   number or address. 1.0.0.23 has the setup for the first start, and 1.0.0.24 dresses up
   for the seasons.

Other interface languages come last.
