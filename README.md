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
- [The Mods Store: search, order and filters](#the-mods-store-search-order-and-filters)
- [Launching the game](#launching-the-game)
- [Automatic updates](#automatic-updates)
- [While Deadlock is running](#while-deadlock-is-running)
- [Local mods and their GameBanana page](#local-mods-and-their-gamebanana-page)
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

- Browse Deadlock mods and sounds on GameBanana, search them by name, filter
  by GameBanana's categories and sub-categories, and sort by newest, updated,
  likes, views or downloads. Search, category and order work together, and the
  store remembers them (see
  [The Mods Store](#the-mods-store-search-order-and-filters)).
- The store has tabs for mods, sounds and works in progress, and an optional
  Maps tab for custom maps.
- Favorites: the bookmark on a mod's card (or "Add to favorites" on its
  page) saves it, and the store's **Favorites** button shows only what you
  saved.
- NSFW mods are hidden, blurred or shown: the default is chosen in
  **Settings > Privacy & Content**, and the store has a switch of its own.
- Install with one button: download queue with progress, pause and resume,
  cancel and retry. A paused download, or one cut off by the connection,
  continues where it stopped; downloads that were not finished when DCMM
  closed come back paused. Every file is compared with GameBanana's checksum.
  When the GameBanana file server sending a file fails, goes quiet for 20
  seconds or does not have the file, the rest comes from another of
  GameBanana's file servers, from the last byte that arrived (since 0.28.0).
  **Settings > Mods > Faster downloads** fetches files of 8 MB or more in up
  to 4 parts at once from the same server; the Downloads page shows the parts
  and the server. Since 0.29.0 it also says when GameBanana sends a file
  slowly or a server has gone silent, and when GameBanana is limiting
  downloads the download stops with what it has and says when to try again.
  On a mod's page several files can be ticked and downloaded together, and
  when a download
  holds several VPK files DCMM asks which of them to use; all of them stay
  stored, so the choice can be changed later on the mod's library page.
  There, **Manage files** (since 0.31.0) counts the VPKs that are on and lists
  the mod's other files on GameBanana, marked *needs download*, with a
  Download button for each. Since 0.49.0 a GameBanana page is **one library
  entry**: its files are listed there with **Use this one** to switch between
  variants, an update and a Remove per file, and entries made before that are
  merged when DCMM starts. Since 0.33.0 its VPKs can be
  moved up and down: the higher one wins where two change the same file.
  Archives (`.zip`, `.7z`, `.rar`) and bare `.vpk` files are supported, also by
  drag and drop, "Add mod files", or "Open with".
- Switching on a skin while another skin for the same hero is on asks:
  **Swap**, **Keep both** or Cancel (since 0.32.0; Settings > Mods can turn the
  question off).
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
- Nothing new reaches a running game: while Deadlock is open, a mod you
  download or add is installed switched off and switched on by itself once
  the game is closed, and an update waits until then (see
  [While Deadlock is running](#while-deadlock-is-running)).
- A mod that was added from a file can be given its GameBanana page: DCMM
  suggests search words from the file's name and confirms a candidate by
  comparing what is packed inside its downloads with your files (see
  [Local mods and their GameBanana page](#local-mods-and-their-gamebanana-page)).

**Profiles**

- Any number of profiles, each with its own enabled mods and load order.
  Switching a profile re-applies the game folder.

**Game**

- Finds Deadlock through Steam (registry, default folders,
  `libraryfolders.vdf`), or you choose the folder. Since 0.48.0 the Steam
  folder can be chosen by hand too (Settings > Game > Steam folder): its
  libraries are looked at first, and a folder without `steamapps` is
  refused.
- Patches `gameinfo.gi` so the game loads the `addons` folder, re-checks it
  before every modded launch (game updates reset the file), and removes
  exactly its own lines again for "Launch without mods".
- "Launch modded" / "Launch without mods" through Steam, with your launch
  options. A dialog shows each step and waits until the game is open; a launch
  is refused while Deadlock is already running (see
  [Launching the game](#launching-the-game)).
- Crosshair editor with a preview, presets and the game's own share codes; it
  writes into Deadlock's reticle settings and gives your former ones back.
- `autoexec.cfg` editor with a library of commands.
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
- **Dashboard**: a large banner that starts with GameBanana's top mod of the
  week (since 0.15.0) and then rotates through the most liked mod of each
  big GameBanana category, counters (installed, updates, in queue), "Browse
  by Hero" (since 0.20.0 with a **Random** button), and rows: "Trending on
  GameBanana" (its top mods of today, the week and the month) and "Featured
  by GameBanana" (since 0.15.0), then a "Popular in ..." row for the largest
  categories. Since 0.20.0 a **Latest mods** card lists the five newest mods,
  and each "See all" opens the store with that row's own category and order
  (for example Skins, most liked first).
  Game folder state and patch notes follow below.
- **Mods Store**: Mods / Sounds tabs, search, category and sort, and cards
  with a picture, name, author, likes, views, date and an install button
  (a switch once the mod is installed).
- **Mods Library** as cards or as a list (the list is where you drag to
  reorder), listed in load order or by **Recently downloaded** (newest
  download or update first, with how long ago; the load order itself does not
  change, and the choice is remembered), **Downloads** with All / Active /
  Completed / Failed. Since 0.34.0 **Select** picks several mods (tick boxes,
  a click on the mod, Shift-click for a range, Select all) to enable, disable,
  update or remove together. Since 0.35.0 **Copy enabled mods**, **Copy all
  mods** and the selection's **Copy** put a list of names and GameBanana
  pages on the clipboard, to share what you play with.
- **Add local mod** (since 0.37.0): a form for files from your computer
  (VPKs, one archive or a folder) that shows what each VPK holds before
  adding, lets you order them or add them as separate mods, and takes a name,
  category, hero, cover picture and description.
- **Export for other mod managers** (since 0.44.0): the library as a Mod
  Interchange bundle (the open format Deadlock Mod Manager and Grimoire use),
  with profiles and crosshair presets if you like.
- **Import from other mod managers** (since 0.45.0): brings in such a bundle
  from Deadlock Mod Manager, Grimoire or another DCMM. Each mod is listed as
  new, already in your library or with files missing before anything
  happens; the chosen ones come in with their details, GameBanana link,
  on/off state and order after your own mods, profiles go into yours of the
  same name or new ones, and copies the other manager left in the game
  folder can be deleted. Importing the same bundle again adds nothing.
- **Files missing** (since 0.43.0): a mod whose files were deleted from
  DCMM's storage outside DCMM is marked and left out of the game until its
  files are downloaded again or replaced.
- **Player profile** (since 0.50.0): the button at the right of the title bar
  connects a Steam account. **Sign in through Steam** opens Steam's own page
  in the browser (DCMM learns which account it is, never the password), or you
  pick an account Steam remembers on this PC, or search by name, Steam ID or
  profile link. The page shows rank, wins and losses, play time, KDA, streaks,
  most played heroes, the last 13 weeks and the matches, for all matches or
  per kind. Match data comes from the community Deadlock API.
- **Match details** (since 0.73.0): a click on a match of your profile opens
  it: both teams with score, souls, damage, healing and accuracy, who was
  ahead and by how much, what each team took, and every player's build at any
  moment of the match, with what was sold or built into something else.
- **Crosshairs in the game's own settings** (since 0.116.0): Deadlock no
  longer follows crosshair commands in `autoexec.cfg`; it keeps the crosshair
  in its reticle settings. DCMM writes it there now (while the game runs, once
  it is closed) and puts your former one back when you take it out. The editor
  has everything the game's menu has: line and dot size, borders with gap and
  color, whether the lines move, and whether heroes keep reticles of their own
  shape. The preview draws it as the game does. Codes are the game's own
  (`DL.…`): copy one from Deadlock's settings into DCMM or the other way round.
  Older codes made of console commands can still be loaded.
- **Safer when something goes wrong** (since 0.115.0): when DCMM is ended or
  the PC goes off in the middle of applying or updating mods, the next start
  puts it right, and the game never sees half a VPK. The lists of your mods and
  profiles and your settings have copies that take over when one is damaged.
  A VPK that another mod manager put in the place of one of DCMM's is left
  alone. A virus scanner that holds a file for a moment stops nothing.
- **Effects of abilities in the 3D preview** (since 0.114.0): a movement of a
  hero now comes with its effects: the flames of Infernus' dash, the smoke
  and the shield of Abrams' leap, the cards around Wraith. "Effect" in the
  tab View lists the effects of every ability, of the weapon and of melee, to
  look at one by itself, and says which of them a mod changes. A mod that has
  nothing but effects can be looked at in 3D as well, on the game's hero.
- **Effects in the 3D preview** (since 0.113.0): what a hero always has around
  it now moves on the model: the glow on Abrams' book, the sparks at Wraith's
  hand, the stars in Dynamo's head, the arcs on Frank's bolts. A skin that
  brings its own shows those. A switch hides them. Glass is see-through now.
  They look near enough to see what a skin does, not the same as in the game.
- **Cloth that swings** (since 0.112.0): in the 3D preview, coats, hair,
  straps and chains hang and swing while a hero moves, as the model's own
  setup ties them: they fall, stay out of the body and keep their length. A
  switch holds them still. It is near enough to look at a skin in motion, not
  the game's own cloth to the number.
- **A mod's own animations go along** (since 0.110.0): a skin that brings an
  old copy of a skeleton together with animations of its own needed an update
  from its author until now. DCMM makes those animations fit the game's
  present bones, so such a skin is fixed like the others. Inside, the code was
  tidied up on the way to 1.0; nothing else works differently.
- **Live match** (since 0.109.0): Stats > Live match shows your match while you
  play, for example on a second screen: souls, levels, kills and damage of all
  twelve players, how the lead went, and your own pace. A small script in the
  bar at the top of the game's screen writes what the bar shows into the
  game's log, and DCMM reads it there. Deadlock counts kills and assists only
  while its scoreboard is open, so they are from your last look at it. Off
  until you switch it on; it knows nothing that you do not see yourself, and
  nothing leaves your PC.
- **Messages** (since 0.119.0): Settings > Application lets you choose which
  corner or edge of the window DCMM's messages appear in. The one about a
  download shows how far it is and turns into what became of it.
- **Notifications** (since 0.118.0): Settings > Application > Notifications.
  What DCMM has to say while another window is in front (a finished download, an
  update, a problem) also comes as a notification of Windows; a click on it
  opens DCMM. During a game it waits, and comes in one when you close Deadlock.
- **Did you know?** (since 0.108.0): now and then a small hint at something that
  is easy to miss, right beside it, at most one in twelve hours. What you have
  used is not pointed at. Settings > Application switches the hints off.
- **Server Picker** (since 0.107.0): choose where Deadlock may look for
  servers. The page lists Valve's places by region, with your ping to each and
  how many of your matches of the last three months were there. "Block Europe"
  closes a whole region, a switch a single place; there are ready-made choices
  (only places up to a ping, only where you played) and your own. Windows'
  firewall does the blocking, for Deadlock alone, and Windows asks for your
  permission each time. It takes over what the Deadlock Server Blocker has
  blocked. It is no guarantee: Valve decides where a match runs, and a party
  plays in one place for everybody.
- **Share match data** (since 0.121.0): the Stats pages get their numbers from
  deadlock-api.com, which can read a match only when somebody gives it the key.
  When you open a match or a replay in Deadlock, Steam keeps such a key in its
  download cache. Settings > Match data lets DCMM pass it on, and ask for the
  matches you just played, so that they get complete details. It is off until
  you switch it on; what goes out is the number of the match and the key,
  nothing about you or your account. Since 0.122.0 it can also ask Deadlock's
  servers for the keys of all your own matches, with a Steam login of its own:
  you scan a QR code with the Steam app and allow it on your phone, DCMM never
  sees your password, and signing out ends that login at Steam as well. Such a
  login could do what Steam on your PC can, so DCMM says what it does with it
  before you sign in, and keeps it locked with your Windows account. While it
  asks, for a minute or so, Steam shows you as playing Deadlock.
- **What you play, in Discord** (since 0.106.0): Settings > Discord shows your
  friends where you are in Deadlock (a match, the queue, the hideout, a map of
  your own), your hero with a picture, how many mods are on and how large your
  party is. It is off until you switch it on, and goes only to the Discord app
  on your PC. The game's place and your hero are read from its console log,
  which a launch option switches on. Since 0.120.0 texts and both pictures can
  be your own: everywhere, for one part of the game, or for one hero. Two
  buttons can open a page of yours. Setups are kept as presets, and a code gives
  one to a friend; what is in a code you see before you add it.
- **HUD mods are checked** (since 0.105.0): a HUD mod brings its own copies of
  the game's layouts. When the game's got new parts since, the mod is marked,
  and its page names what its layouts lack and since when the game has it. What
  an author left out on purpose is not counted.
- **What Steam is doing** (since 0.104.0): while Deadlock has not opened yet,
  the launch window says whether Steam checks the game, updates it, prepares
  shaders or installs something, and when Windows may be waiting for your
  permission. DCMM goes on waiting for up to 20 minutes, and puts your mods in
  place again when the game was updated in between.
- **NSFW Shown, Hidden or Only** (since 0.103.0): the store's NSFW button is a
  list of the three. It lasts until DCMM is closed; Settings > Privacy &
  Content says what the store starts with, and whether pictures are blurred.
- **The library by hero** (since 0.102.0): a list of your mods' heroes beside
  "All kinds" shows one hero's mods. A mod belongs to a hero when it is filed
  under the hero, or when the hero's name is in the mod's name: effects for
  Nurse Harrow lie in "VFX/Particles", and are found all the same.
- **Download all** (since 0.100.0): "More files of this mod on GameBanana" in a
  mod's window fetches every file you do not have yet with one click, and so
  does the mod's page in the store. What is in use stays in use; a file that
  changes the same things arrives switched off.
- **Update channels** (since 0.99.0): *Experimental* gets every version as soon
  as it is there, *Stable* finished ones that were tried in the running game,
  from 1.0 on. DCMM looks for a new version when it or Deadlock is opened
  or closed, and a bar offers to restart into it. See [Automatic updates](#automatic-updates).
- **Fonts of mods** (since 0.98.0): the game does not find a font inside a mod.
  DCMM puts the fonts a mod brings, in its VPKs or beside them in the download,
  into the game's folder of fonts while the mod is on, and takes them out with
  it. A font of the game that has to make way is kept and comes back. A mod's
  page shows its fonts and can keep them out of the game.
- **Pictures for skins without one** (since 0.97.0): a skin you added from a
  file often has no picture. DCMM draws its 3D model for the card, in the pose
  of the hero selection, one skin after another while Deadlock is closed. A
  picture you chose or one from GameBanana is never replaced.
- **Making mods** (since 0.96.0): a page for what you are working on. Follow
  the VPK that your editor writes, or the folder that your mod is compiled
  into: each new state is packed, taken into your library and put into the
  game. While Deadlock runs it waits, and one click restarts the game with it.
- **Files a mod needs** (since 0.95.0): a skin or an effect names other files.
  When one of them has gone from the game, the mod's page says which, and that
  parts of the mod can look plain. When another of your mods has it and is
  switched off, one click switches that one on.
- **Old skeletons make way** (since 0.94.0): some skins bring a copy of the
  hero's skeleton file. When Valve adds a bone, the game's animations move the
  wrong bones of such a copy. DCMM's fix gives the game its own file back and
  hangs the skin's bones where that needs them.
- **Skins for former models show again** (since 0.93.0): twelve heroes, such
  as Abrams, Dynamo and Infernus, have got another model since 2024, and the
  game no longer looks at the old one, so a skin for it does nothing. DCMM
  says so, and its fix puts the skin in the place of the present model, with
  that one's animations, camera and footsteps.
- **Old skins move again** (since 0.92.0): in January 2026 Valve took the
  heroes' old animation files out of the game, so skins from before that stand
  stiff and slide, with a stuck camera. DCMM's fix gives them the animations,
  camera and footsteps of the game's own model, also when Valve has put the
  hero's bones together in another way since. The mod's files stay as they are.
- **Skins in motion** (since 0.91.0): the 3D preview shows a hero in the
  game's own animations. It opens in the pose of the hero selection; under
  "Pose or movement" there is everything the hero can do, from running and
  sliding to melee and each ability. Hold it still for a picture, or change
  its colors in that pose. The picture of a skin you make shows it, too.
- **Patterns on skins** (since 0.90.0): under "Change look", a color can become
  a pattern instead of another color: a fade from the feet to the head,
  stripes, tiger, camouflage, leopard, dots, marble, liquid, galaxy, cracks,
  checks or pixels, in two to four colors and any size. It goes on over the
  model from one part to the next, folds and shadows stay, and the 3D view
  shows it at once, as it will be saved. Guns get enough pixels for it, too.
- **Several mods, one list** (since 0.89.0): two mods that each change a hero
  both bring the game's whole list of heroes along, and the game reads only
  one of them. "Put them together" on either mod's page, or the switch in
  Settings > Mods, makes one list with the changes of all your mods. Where two
  change the same value, the mod higher up in the load order counts.
- **Old lists of heroes and items** (since 0.88.0): a mod that changes a hero
  or an ability ships the game's whole list, and after a game update that copy
  lacks new heroes and items and brings old values back. DCMM tells from which
  version of the game the copy is and what the mod itself changed in it, and
  the fix puts just that onto the game's current list. The mod's files stay as
  they are.
- **A mod as one VPK** (since 0.87.0): "Save as one VPK" on a mod's page or in
  its right-click menu puts all of it into one file, for a friend or another
  mod manager. A skin you made comes with the one it was made from, so it
  works for whoever gets it. Ask before you pass on the work of others.
- **Other colors for a hero's abilities** (since 0.86.0): "Hero effects" on
  the Hero Skins page lists the effects of every ability and of the weapon
  with their colors. Give all of them one color with a click, or each ability
  its own, or change single colors as on a skin. The result is a mod that
  works with any skin of the hero and can be changed later. Effects that
  other heroes or items use, too, stay as they are.
- **Hiding parts of a model** (since 0.85.0): a backpack, a hat, a cape, or
  the smoke around a head. "Change look" shows the skin in 3D; on its "Parts"
  tab the part under the pointer lights up, and a click hides it. The list
  beside it shows where each part is, also behind the rest, and brings it
  back. The skin is saved as one of its own, with other colors if you like,
  and nobody but you sees the difference.
- **Sounds of your own for a hero** (since 0.84.0): "Hero sounds" on the Hero
  Skins page lists everything a hero is heard with, by ability, weapon, voice
  lines (with what is said, so that you can search for it), pings, steps and
  so on. Listen to it, put your own MP3, WAV, OGG, FLAC or M4A in its place,
  several to take turns, or silence, for one sound or a whole list. Yours is
  made as loud as the game's, and you can turn it up or down from there. All
  of it becomes one mod that can be changed later.
- **Pictures of your own for a hero** (since 0.83.0): "Hero pictures" on the
  Hero Skins page replaces the card (also hurt and gloating), the small
  portrait, the minimap icon, the one in the top bar and the weapon. Choose or
  paste a picture, move and zoom it in the frame, use it for all of them, or
  take the view from the 3D preview. They become one mod, which stays on
  whichever skin you use and can be changed later. A skin with other colors
  can give its colors to the hero's pictures, too.
- **Other colors for a skin** (since 0.82.0): "Change look" on a mod's page
  and in its right-click menu, "Colors" in the 3D preview, and for the game's
  own look of any hero "Hero look" on the Hero Skins page. Click a color on the model, say
  what it becomes, and its shadows and folds change with it; or shift the hue,
  strength and brightness of everything, or give it all one color. What you see is what is saved: a skin
  of its own, with a picture of it, that works without the one it was made
  from and can get other colors again later.
- **Performance configs from GameBanana** (since 0.81.0): open an archive with
  configs in it or paste the address of its GameBanana page; when there are
  several, you choose one, and its `video.txt`, author and link come along.
  "Find configs" on the Performance page shows them in the Mods Store. A
  download that is a config and no mod, or a mod that brings one, says so and
  can be looked at.
- **Video settings in a performance config** (since 0.80.0): a config can
  bring settings for the game's `video.txt` along, from a file somebody
  shared or as your game has them now, shown with the names and choices of
  the game's own menu. Your values come back when the config is turned off;
  what you change in the game in the meantime stays yours, and the file from
  before the first config is kept and can be put back.
- **Your own performance config** (since 0.79.0): change the values of a
  config with a switch, a choice or a field, put one back to what it came
  with, add settings, start an empty config or keep a copy. The history lists
  every step with what changed, undoes the last one, and brings an older
  version or a deleted config back.
- **3D preview** (since 0.78.0): the models in a mod can be looked at before
  playing with them, from the mod's page, the right-click menu and Hero Skins.
  Turn it, zoom, and compare it with the game's own model or with what all
  the mods that are on make of it. Each variant of a mod can be looked at,
  also one that is off, and the picture can be saved.
- **Performance configs** (since 0.77.0): the Performance page keeps
  `gameinfo.gi` tunings other players share. Paste a whole file, its ConVars
  block or lines from a `.cfg`, see every setting next to the game's own
  value, untick what you do not want, and use it. DCMM writes one config at
  a time into the game's file next to your mods, writes it again after a
  game update and before every launch, and takes it out without a trace.
- **Servers and their maps** (since 0.76.0): the Server Browser says when you
  do not have the map a server plays, looks for it in the store, or switches
  on the mod it comes from before you join. A server's player count opens
  the list of who is playing, and the command for joining it can be copied
  for friends.
- **Play a custom map** (since 0.75.0): a map mod's page in the library names
  its maps and has **Launch map**, which starts Deadlock with your mods and
  opens the map. The launch window then shows the console command friends
  join you with, and copies an invitation with the map's page in it.
- **Player page tabs** (since 0.74.0): next to the overview, which now shows
  your form over the last 50 matches, **Heroes** (won, KDA, souls, damage,
  accuracy, headshots and MVP per hero), **Items** (how the matches with each
  item ended compared with your usual share of wins, per hero if you like)
  and **People** (who was on your team or against you most often). Each
  follows the kind of match picked above, and a column's name sorts by it.
- **Preview volume and movement** (since 0.72.0): sound previews start at a
  volume of your choice (**Settings > Mods Store**), and **Settings >
  Application > Movement** reduces animations and stops the dashboard's
  banner from moving on by itself, or keeps them whatever Windows says.
- **Keyboard shortcuts and zoom** (since 0.71.0): keys for every page,
  launching the game, the game's folders, zooming and maximizing, for example
  Ctrl+3 for the Mods Library and Ctrl+= to zoom in. **Settings > Shortcuts**
  changes, removes and resets them and sets the size everything is drawn at
  (70 to 160 %).
- **Background picture** (since 0.70.0): **Settings > Themes** puts a picture
  of your own behind the pages, from a file or from a link, with any theme.
  How strongly it shows and how much it is blurred can be set, and the
  sidebar and the bars can let it through as well. DCMM keeps its own copy;
  a link is fetched once.
- **Command library** (since 0.69.0): below the autoexec editor, 73 console
  commands with what each does, in ten groups and with a search. Set a value
  and press Add; a command that is in your file shows the value the file
  gives it and changes that line. Each was seen to count in the running game,
  and DCMM looks for the names in your installed game: a command it lacks is
  marked.
- **Share a profile** (since 0.68.0): the profile menu makes a code (or a
  file) of the mods that are on, in their order. A friend pastes it into DCMM
  and gets a profile with the same mods; the ones they lack are downloaded
  from GameBanana. No server is involved.
- **Profile descriptions** (since 0.67.0): a profile can say what it is for;
  the profile menu shows it, and an export carries it.
- **Skin shuffle** (since 0.66.0): on the Hero Skins page a hero's skins can
  take turns. "Launch modded" then puts another of the ticked skins on every
  time.
- **Several skins per hero** (since 0.65.0, on by default since 0.101.0): on the
  Hero Skins page every skin of a hero is a switch of its own, for example an
  outfit and a separate weapon. Before a second one goes on, DCMM compares the
  two and says which files both change, lets you choose which skin the game
  shows there, and asks: use both, only the new one, or neither. The same
  question comes in the Mods Library. Settings > Mods can turn off the question,
  or go back to one skin per hero.
- **A hero's other mods** (since 0.64.0): the Hero Skins page also lists mods
  made for one hero that are no skins (voice lines, effects), each with its
  own switch, apart from the choice of a skin.
- **About and third-party notices** (since 0.63.0): Settings > About says what
  DCMM relies on, shows its license, and lists every package it ships with
  that package's own license text.
- **Troubleshooting bundle** (since 0.62.0): Settings > Logging saves one zip
  with DCMM's logs, your list of mods and the state of the game folder, to
  send to someone who helps you. Your Steam account, proxy, notes and
  pictures are left out and your user folder's name is replaced. The game's
  newest crash report goes in if you tick it; the crash reports Deadlock has
  written are counted and shown there, too.
- **More NSFW options** (since 0.61.0): mods that are NSFW only by their name
  ("nude", "18+") are treated like marked ones and labelled "NSFW?"; "Show"
  and "Hide" on a single mod are remembered for that mod; the blur strength is
  a setting. All in Settings > Privacy & Content.
- **Network** (since 0.60.0): Settings > Network checks whether every service
  DCMM uses can be reached and says what may be in the way, compares
  GameBanana's file servers and lets you choose the one to download from
  first, and connects through a proxy of your own (HTTP, HTTPS or SOCKS5).
- **Reinstall your mods** (since 0.59.0): Settings > Storage downloads all of
  your GameBanana mods again, or the ones you tick, in case files were damaged
  or changed. Each mod is replaced only once its download has arrived; order,
  on/off state and variants stay, and mods of your own are left alone.
- **Storage** (since 0.58.0): Settings > Storage shows what DCMM keeps on this
  PC and how much space it takes, clears previous versions, snapshots, the
  cache and old logs, and moves your mods to another folder or drive. On
  Deadlock's drive the game folder uses links, so each mod is on the disk
  once. If the drive is not connected, DCMM says so and leaves the game folder
  alone. "Place again" puts every mod into the game folder from scratch.
- **Snapshots before updates** (since 0.57.0): DCMM copies the game's addons
  folder before several mods are updated together (or before every update, or
  never), and nothing is updated when the copy cannot be made. You choose how
  many snapshots and how many previous versions of each mod are kept.
- **Find a broken mod** (since 0.56.0): something is wrong in the game and you
  don't know which mod it is? DCMM switches some of the mods in question off,
  you launch and say whether the problem is still there, and each answer rules
  out about half of them: 12 mods take 4 to 6 launches, 100 mods 7 to 9. It
  also finds mods that only break together, says when the mods are not the
  cause, takes answers back, counts a crash as an answer, survives a restart,
  and puts every mod back at the end. Mods Library > Find a broken mod, or
  from the crash check.
- **Crash check** (since 0.55.0): when Deadlock crashes within ten minutes of
  its start, DCMM says what is different from when it last ran well (mods that
  were switched on or have other files, their order, `autoexec.cfg`, launch
  options, other files in the addons folder, a game update), with a button to
  take each change back, and names a mod when the game's own crash report
  mentions one of its files. Settings > Mods switches it off. Nothing leaves
  the PC.
- **Game updates** (since 0.54.0): a bar under the title bar says when Steam
  is updating Deadlock (with its progress when Steam writes it down), has an
  update waiting or paused, and afterwards that the game was updated: with
  **Switch mods on** when the update put `gameinfo.gi` back, and **Patch
  notes**. **Launch modded** asks first while an update is not finished,
  because the game would open without your mods.
- **Questions before a launch** (since 0.53.0): a `map` command in
  `autoexec.cfg` (Deadlock would open that map at every start) and map mods
  that are switched on are asked about first: switch them off and launch, or
  launch anyway. The question about map mods can be turned off.
- **Launch options** (switches since 0.52.0): Settings > Launch options has a
  switch for skipping the intro, the developer console, the console log, high
  priority, controllers, VSync and `autoexec.cfg`, a choice of graphics API
  and window, and options of your own with a name and a switch each. They can
  be left out of **Launch without mods**. What was typed into the old text
  field is taken over.
- **Deadlock Wrapped** (since 0.51.0): the connected player's year as a story
  that plays by itself: matches and hours per month, the hour and day played
  most, top hero and top five, match of the year, streaks, rank over the
  year, teammates, how often the game named you the best player, and how you
  play compared with everyone's matches. The last chapter is a picture (wide
  or tall) to save or copy. Open it from the profile page or its menu.
- **Right-click menu** (since 0.42.0) on a library mod: open, switch, select,
  copy its GameBanana link, show its VPK in the game folder, open its storage
  folder, update, reinstall or remove it.
- **Update dialog** (since 0.39.0): Update all lists each update with the
  file you have, the newer file and the author's notes since; leave a mod
  out, or skip an update until a newer file comes out. Since 0.40.0 **Force
  update** under Manage files puts the newest file of a GameBanana mod in
  place of yours, and since 0.41.0 **Reinstall**
  downloads the file you have again.
- **Replace files** (since 0.38.0) on a mod added from files puts newer VPKs
  in place of its own and keeps its name, details, place and on/off state.
- **Unrecognized files** (since 0.36.0): VPKs in the game's addons folder
  that DCMM did not put there get a notice with **Review files**, which shows
  what each one holds (kind, hero, files, size) with Show in folder, Add to
  library and Delete; Hide keeps the notice away until the files change.
- **Outdated mods** (since 0.25.0): every mod is checked against the current
  game. One made for an older version of Deadlock, whose copy of the game's
  text lacks lines added since, is marked **Outdated**; **Fix** (or "Fix N
  mods" for all of them) fills those lines in from the game and keeps the
  mod's own text. The fix is a VPK of DCMM's own, loaded ahead of every mod,
  so the mod files never change and **Use original files** turns it off. It
  is built again by itself when the game updates. DCMM asks before a launch
  with outdated mods, and Settings > Mods can fix them automatically. Since
  0.26.0 hero skins made before the 16 October 2026 update are checked as
  well: Fix gives back the footstep sounds of a skin whose sound block still
  has its old name, and since 0.27.0 it also moves a skin's camera and aim
  points from before the update into the current frame (a model whose
  points cannot be changed in place is marked **Needs update**).
- **Settings** has its own list on the left: Game, Autoexec.cfg, Mods Store,
  Mods, Application, Privacy & Content, Themes, Backups, Logging, Information. The
  autoexec editor and the theme builder live there, as in DMM. The search
  above the list also finds a part by what is in it ("nsfw" finds Privacy &
  Content).
- **Nocturne**, the default theme, uses DMM's night-blue surfaces, periwinkle
  buttons and pale-blue selection, with a faint pattern behind the pages
  (Settings > Application switches it off). The other themes are still there.

What is deliberately not the same: DCMM keeps its own name and logo, the
pattern and all code are its own (DMM is GPL-3.0, DCMM is MIT), and the fonts
are the open-licensed Geist and Fraunces instead of DMM's display font. DMM
features DCMM does not have are listed under
[What it does not do](#what-it-does-not-do).

## The Mods Store: search, order and filters

- **Search looks in names.** The text has to occur in the name of the mod or
  sound, as one piece, in upper or lower case, from two characters on
  (GameBanana's name filter). Category, sub-category and sort order apply to
  what is found: "Most liked" with a search and a category lists the most
  liked matching mods of that category first.
- **Sort orders**: Recently active (GameBanana's own order), Newest, Last
  Updated, Most liked, Most viewed, Most downloaded, and since 0.9.0 Most
  commented, Latest comment, Oldest, Name A to Z and Name Z to A. With one
  of the two comment orders the cards show their number of comments.
  GameBanana has no rating to sort by (likes are the nearest), and its list
  does not carry download counts, so cards cannot show them.
- **When no name contains the text**, DCMM shows GameBanana's full-text
  results instead (descriptions and author names count there) and says so
  above them. That search cannot be narrowed to a category and has only four
  orders of its own (best match, newest, last updated, popularity), so "Most
  liked", "Most viewed" and "Most downloaded" all become "popularity" there.
  Inside a category DCMM does not switch to it; it offers "Search all
  categories" instead.
- **The store remembers** section (Mods / Sounds), search, category, order and
  page while DCMM is open, so opening another page and coming back finds the
  same list. Section, order and category are also kept across restarts; the
  search text and the page are not. **Reset** returns to the defaults.
- **Browse by Hero** on the dashboard and "Find more" on the Hero Skins page
  open the hero's own GameBanana category (Skins > hero). That also lists
  skins whose name does not mention the hero; the order you chose stays.
- **Tabs.** *Mods*, *Sounds* and *Works in progress* are GameBanana's three
  sections for Deadlock. A work in progress is an unfinished mod its author
  shows early: its card says "In Development", "On Hold" or "Completed" and
  how far along it is, and only some have a file to install (the page says
  so when there is none). **Settings > Mods Store > Maps tab** adds a *Maps*
  tab that lists GameBanana's Maps category on its own; maps stay listed
  under Mods as well.
- **Grid or list, pages or scrolling (since 0.10.0).** The two buttons at the
  end of the toolbar switch between the grid of cards and a list with one
  mod per line; the choice is remembered. **Settings > Mods Store** has
  **Continuous scrolling** (the store adds the next mods when you reach the
  end of the list, in place of page numbers; a "Load more" button is there
  as well) and a **Default order**: the order the store uses until you
  choose another one there, and the one **Reset** goes back to.
- **Where you left off (since 0.17.0).** Coming back to the store, for
  example from the library or Settings, puts the list at the place you had
  scrolled to, as long as it is still the same list.
- **Filters panel.** The *Filters* button opens a panel with what
  GameBanana's list cannot filter itself: categories and heroes (tick as
  many as you like), and whether the ticked ones are **left out** or are
  **the only ones shown** (since 0.18.0); "Show only: Featured by
  GameBanana"; "Hide outdated" (not
  updated since the day set in **Settings > Mods Store**, by default 16
  October 2026, the game's last big update); and when a mod was **added** or
  **updated** (last 24 hours, 7, 30, 90 days, 12 months, or between two
  days). When the ticks fit in one GameBanana category (one category, one
  hero, or several heroes, which are all skins), DCMM asks GameBanana for
  that category; everything else DCMM applies while it reads GameBanana's
  list page by page, 50 mods at a time, so then the store shows "Load more"
  and how far it has looked ("24 results shown · looked at 150 of 7903")
  instead of page numbers. The ticks and their mode, and "Hide outdated",
  are remembered; "NSFW Only" and the date filters last until DCMM is
  closed. Ticks for categories a tab does not have (heroes in Sounds, say)
  do not apply there.
- **A mod's page (since 0.11.0).** Besides pictures, files and the
  description it shows:
  - **Requirements**: what the author says the mod needs. For the ones that
    are on GameBanana, DCMM says whether you have them ("Installed and on",
    "Installed, switched off", "Not installed") in the active profile, and
    **Show** opens that mod's page. DCMM does not install them for you.
  - **Videos in the gallery (since 0.19.0).** YouTube and Vimeo videos the
    author attached are in the gallery after the pictures. Nothing is
    loaded from YouTube or Vimeo until you press play (only YouTube's still
    picture), and the player cannot open windows or take DCMM elsewhere;
    **Open on YouTube** opens the video in your browser. Videos on other
    sites keep a **Watch the video** button that opens the browser.
  - **Support the author** buttons, when the author added donation links
    (they open in your browser).
  - Tabs: **Description**, **Changelog** (the author's update notes, the
    newest ten), **Comments** (the most popular first, 15 at a time; each
    has **Reply on GameBanana**, which opens that comment's own page, and
    says how many replies it has there; when the author turned comments off,
    the tab says so) and **License** (the licence text, and what the author
    allows, wants to be asked about, or forbids).
- **Download counts (since 0.16.0).** Cards show how often a mod was
  downloaded. GameBanana's lists do not carry that number, so DCMM asks for
  it separately: one request for all the mods of a page, remembered for a
  day. **Settings > Mods Store > Download counts on cards** switches it off.
- **Featured by GameBanana (since 0.15.0).** The Filters panel has **Show
  only: Featured by GameBanana** for the mods GameBanana's staff picked. The
  dashboard's row of the same name opens the store with it switched on.
- **Collections (since 0.14.0).** The **Collections** tab lists the
  collections GameBanana members put together for Deadlock, with a search by
  name, an order and a size filter (10, 25, 50 or 100 mods and more). A
  collection's page lists its mods, with a search inside it. **Download N
  mods** queues every mod that is not in your library yet, or only the ones
  you ticked; DCMM asks first and says how many are skipped or outdated. A
  mod with several files is not guessed at: after the download the page
  lists those mods with a button to each one's own page.
- **Author pages (since 0.13.0).** The author's name on a card or on a mod's
  page opens the store on that author alone: their picture, when they
  joined GameBanana, their subscribers and submissions, a link to their
  GameBanana profile and their donation links, and below it everything they
  published for Deadlock. Tabs, search, order, filters and favorites work
  there as in the whole store; **Back to the whole store** leaves it.
- **Notices (since 0.12.0).** A card is flagged **Obsolete** when its author
  marked it so, and **Outdated** when it was not updated since the game's
  last big update (the day in **Settings > Mods Store**). The mod's page
  says the same in words, and also when GameBanana's staff are withholding
  the mod and when it was updated in the last 7 days.
- **Favorites.** Every card has a bookmark (it appears when the pointer is
  on the card, and stays while the mod is saved); a mod's page has "Add to
  favorites". The **Favorites (n)** button in the toolbar shows only the
  saved mods of the current section, most recently saved first; search,
  category and sort order apply to them as well ("Most downloaded" orders
  them by views, because a saved favorite carries no download count). The
  list is kept in DCMM's data folder (`store/favorites.json`), up to 1000
  entries, and nothing about it is sent anywhere.
- **NSFW button.** It says what the store does with NSFW mods right now
  (hidden, blurred or shown) and switches between leaving them out and listing
  them, until DCMM is closed. The default comes from **Settings > Privacy &
  Content > NSFW mods** (Hidden / Blurred / Shown), which also applies to the
  dashboard, the hero skins and the pictures of installed mods.

Up to 0.3.0 every search went to the full-text search, which ignores the sort
order and the category. That is why "Most liked" did nothing as soon as a
search text was set, also when the text came from "Browse by Hero" on the
dashboard, and why the store forgot everything when you left it: the filters
lived in the page itself.

## Launching the game

![Launch dialog](docs/screenshots/launch.png)

Both launch buttons open a dialog that shows what DCMM does, one step after
the other:

| Step | What happens |
|---|---|
| Making sure Deadlock is closed | The process list is read. If the game is running, the launch stops here and **nothing is changed**, because the game has its mod files open. |
| Switching mods on (or off) in `gameinfo.gi` | "Launch modded" makes sure DCMM's lines are in the file; "Launch without mods" takes exactly those lines out. |
| Putting your mods into the addons folder | Only for "Launch modded": the folder is made to match the active profile. The step says how many mod files are in place. |
| Asking Steam to start Deadlock | `steam://run/1422450`. With launch options, `steam.exe -applaunch 1422450` and the options: a link that carries options makes Steam ask for confirmation at every start. |
| Waiting for Deadlock to open | DCMM looks for the game's process every 1.5 seconds, for up to 20 minutes, and says what Steam is doing in the meantime (from Steam's own log). |

When the game is open the dialog says so and closes by itself. If a step
fails, it is marked with the reason and nothing after it is done. If the game
does not appear within two minutes (Steam is updating it, or asks something),
the dialog says that and goes on waiting.

**Hide**, the X and Escape put the dialog away without stopping the launch:
the launch button shows a spinner and brings the dialog back, and the outcome
arrives as a message.

**Cancel** stops the launch before the next step, as long as Steam has not
been asked yet; what DCMM had already prepared (`gameinfo.gi`, the addons
folder) stays, it is what the next launch would do again. Once Steam has the
request, Cancel only stops the waiting, and the dialog says that Deadlock may
still open.

## Automatic updates

DCMM keeps itself up to date. A copy that was installed with the setup
program on Windows:

1. looks for a newer version on four occasions: when DCMM is opened, when
   Deadlock is opened, when Deadlock is closed, and when DCMM is closed. The
   window disappears at once then, and DCMM ends as soon as it has looked;
2. downloads the new setup program in the background and checks it (see
   below); a bar at the top then says that it is ready;
3. installs it when you click **Restart now** there, or else the next time you
   start DCMM. That takes a second or two, and DCMM opens in the new version
   with a **What's new** window: what was added, changed and fixed in every
   version since the one you had, newest first. "Got it" (or Escape) closes it,
   and it does not come back for the same version. A newer version installed by
   hand shows it too.

**Two channels** (since 0.99.0). Settings > Application > Update channel says
which versions a copy gets:

- **Experimental**: every version as soon as it is published. New things first,
  and now and then one that does not work yet. Every copy starts here and stays
  until you choose otherwise.
- **Stable**: finished versions that were tried in the running game. Fewer
  updates, and what is new comes later. The first one will be 1.0.

A new choice is looked at right away. Going from Experimental to Stable never
takes you back to an older version: DCMM stays as it is until a newer one is
Stable. An Experimental version that was downloaded and is not installed yet is
dropped.

Settings > Application has the switch ("Update DCMM automatically", on by
default), the current state, "Check for a new version", and "Restart and
install now" for when you do not want to wait. Its **What's new** button
lists every version's notes.

Copies that were not installed by the setup program (a
[portable copy](#portable-mode), a development build, Linux, macOS) only
announce a newer version; they never run an installer over themselves.

**Where updates come from.** The `updates` branch of
<https://github.com/ZHUM-REPO/dcmm> holds `latest.json` (version, size and
SHA-256 of the installer, and a signature), `stable.json` with the same for
the newest Stable version, and the installers. The updater talks to
`raw.githubusercontent.com` only and follows no redirects.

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
is repeated on the next of these occasions. "Check for Updates" in the
status bar is about mods; DCMM's own check is in Settings > Application.

**Getting DCMM.** The [page of the `updates` branch](https://github.com/ZHUM-REPO/dcmm/tree/updates)
links the setup program of the newest Stable version and of the newest one.
Run it once; from then on that copy updates itself.

## While Deadlock is running

Deadlock keeps the VPK files it loaded open, so changing the `addons` folder
under a running game can fail halfway. With **Settings > Mods > Keep new mods
out of a running game** (on by default) DCMM does not go there:

- A **new mod** that arrives while the game is open, from a download, a
  `dcmm:` link or a file, is added to the library **switched off**. Nothing in
  the game folder changes. DCMM says so in a note ("Added switched off because
  Deadlock is running. It is switched on when you close the game."), not as a
  warning, and the Downloads page keeps the note.
- **When the game is closed**, those mods are switched on in the active
  profile and applied, a few seconds later, and DCMM says which ("Deadlock is
  closed: ... is switched on now"). Until then the library marks them "Waits
  for the game to close". Switching such a mod on or off yourself ends the
  waiting. If DCMM is closed first, it catches up at its next start.
  **Settings > Mods > Switch held mods on when Deadlock closes** turns this
  off; the mods then stay off until you enable them.
- With **Settings > Mods > Switch new mods on** turned off (since 0.30.0;
  on by default), every new mod stays off until you switch it on, game
  running or not, as in Deadlock Mod Manager; nothing is held back then.
- An **update** of a mod that is already installed is downloaded and then
  **waits**: its row on the Downloads page says "Waiting for Deadlock to
  close" and can be cancelled. When the game is closed the update is installed
  and applied as usual. DCMM looks every few seconds while something waits.
  If DCMM is closed first, the waiting download is dropped and the mod is
  still marked as having an update.
- With the setting off, mods are installed and applied at once, as before.

The game counts as running when a process is called `project8.exe` or
`deadlock.exe`, when a process runs from the `game` folder of the Deadlock
installation DCMM uses, or (Proton) when a process was started with the game's
executable as an argument. The list of processes is read with the
[`sysinfo`](https://crates.io/crates/sysinfo) crate when a mod arrives, when
a change would go into the game folder, while something waits, and every few
seconds for the title bar. If the list cannot be read, DCMM behaves as with
the setting off. The log names the process it found.

Since 0.46.0 the other changes wait too, with **Settings > Mods > Wait for
Deadlock to close before changing its files** (on by default):

- Switching mods on or off, reordering, removing, switching profiles and the
  other library changes are **saved in DCMM at once**, but the game folder is
  left alone while the game runs. DCMM says so once ("Deadlock is running:
  your changes are saved and go into the game when you close it."), and the
  title bar shows **Apply N changes** with an hourglass.
- **When the game is closed** the changes are applied by themselves, a few
  seconds later ("Deadlock is closed: your changes are in the game now.").
- **Apply** while the game runs asks first (**Apply anyway** or Cancel), as
  Deadlock Mod Manager's protection does; taking unrecognized files from the
  `addons` folder into the library, or deleting them, waits for the game to
  close.
- With the setting off, changes go into the game folder at once, as before.

While Deadlock runs, **Launch modded** in the title bar turns into **Stop
game**, which closes the game at once after asking (a match in progress is
left), like ending it in the Task Manager; the launch buttons come back when
the game is closed.

## Local mods and their GameBanana page

A mod added from a `.vpk` or archive has no GameBanana page, so DCMM cannot
show its picture or check it for updates. **Find on GameBanana** in the mod's
dialog (the library's **Local** filter lists the mods this applies to) finds
the page in two steps, because GameBanana has no way to look a file up:

1. **Suggest.** DCMM searches GameBanana with words taken from the file's
   name (`Cool_Haze-Skin_v2_dir.vpk` becomes "cool haze skin"; `pak01_dir.vpk`
   gives nothing, then the hero found in the files is used). You can type
   other words, switch between Mods and Sounds, or paste the page's address.
2. **Confirm.** *Compare* downloads the files of the page you picked, reads
   what is packed inside them and compares it with your mod, file by file
   (path, checksum and size from the VPK's own directory). Downloads whose
   name resembles your file come first, then the other current ones, then
   replaced ones; at most six files, 768 MB each. Every download is deleted
   as soon as it has been read, and a comparison can be cancelled.

| Result | Meaning | When linked |
|---|---|---|
| Match | every VPK of your mod has an identical VPK in one download | the exact file and its date are known; updates work as for any GameBanana mod |
| Probably another version | at least half of your packed files are identical | the newest upload of that download is offered as an update |
| Not a match (same game files) | the same paths, different contents: usually another mod for the same thing | only after a second confirmation; the page's newest file is offered as an update |
| Not a match | almost nothing in common | as above |

Linking changes nothing about the files or the game folder. The mod gets the
page's name (unless you renamed it), author, picture, description and version,
and "GameBanana page" opens it. **Unlink** in the mod's dialog makes it a plain
local file again, with the name it had. Installing an offered update replaces
the files with the download, keeps the previous version as a backup (setting),
and makes the mod a regular GameBanana mod.

How sure a link is comes from the comparison DCMM ran itself. A link made
without a comparison, or against one, is recorded as such and shown that way.

## What it does not do

A full comparison with Deadlock Mod Manager, group by group, is in
[docs/FEATURES-VS-DMM.md](docs/FEATURES-VS-DMM.md).

DCMM was written from scratch after looking at what
[Deadlock Mod Manager](https://deadlockmods.app) offers. These parts of that
application are **not** in DCMM:

- What needs DMM's own servers or an account there: cloud backup of profiles,
  a community crosshair library, squads, reports of broken mods, and a hosted
  server directory (DCMM's server page is a list you maintain yourself).
- Plugins, mod sources besides GameBanana, and an interface in other languages
  than English.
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
# 4. copy out/latest.json and out/DCMM-x.y.z-setup.exe to the `updates` branch,
#    write its README, and push
packaging/release/downloads.sh /path/to/updates-branch
```

Every version goes out as Experimental first. A finished one that was tried in
the running game is announced as Stable, with the installer that is already on
the branch. The first one is 1.0.0; nothing goes to Stable before:

```bash
DCMM_UPDATE_KEY=/path/to/dcmm-update-private.pem \
  packaging/release/make-update.sh /path/to/updates-branch/DCMM-x.y.z-setup.exe /path/to/updates-branch "What changed" stable
packaging/release/downloads.sh /path/to/updates-branch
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

Since 0.47.0, **Settings > Game** has tools for the file, as Deadlock Mod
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

After that the game folder holds the same files with the same bytes as before
DCMM was used. A test in the core checks exactly this.

### Installing safely

- Downloads are accepted from GameBanana only, and the address is always
  built from the file's id, never taken from a link.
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
| `store/` | custom themes, crosshair presets, saved servers |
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
cargo test -p dcmm-core     # 605 unit and scenario tests for the Rust core
cargo test -p dcmm          # 80 tests of the desktop shell (process scan, downloads, linking, store search, updater)
npm run test:ui             # 298 interface checks in a real browser
npm run screenshots         # regenerate docs/screenshots
```

The core tests build fake game folders and real archives (zip, 7z, RAR5, VPK)
in temporary directories and cover patching, deployment, conflicts, updates,
backups, hostile archives, and comparing and linking local mods.

The shell tests start a pretend game process and look for it in the real
process list, and run the comparison download against a small HTTP server on
the same machine (size limits, a transfer that is cut off, cancelling).

The UI checks drive the built interface with
[Playwright](https://playwright.dev) (typing, clicking, dragging, keyboard) on
the stand-in backend in `src/lib/mock.ts`. They need Chrome or Edge; set
`DCMM_BROWSER_PATH` to the browser's executable if it is not found.

## Status

Version 0.122.0. The test suites above pass, and the real application was run in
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
| Crosshair in the game's reticle settings, `autoexec.cfg` in the real `cfg` folder | written, edited and removed again without leftovers |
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

**Version 0.4.0** (new mods held while Deadlock runs, linking local mods,
store filters, launch dialog, NSFW default) was run on that PC as a portable
test copy with live data, with Deadlock closed:

| Checked on Windows (0.4.0) | Result |
|---|---|
| Adding a local `.vpk` | the process list was read ("looked at 225 running program(s): Deadlock is not running"), the mod was installed switched on and deployed by hard link |
| "Find on GameBanana" for that mod | searched the live GameBanana with words from the file name; linking without a comparison asked first, and Escape closed only that question |
| Removing the last mod | the then empty `addons` folder was removed as well |
| Store, "Most liked": alone in a category (HUD: 425, 262, 181, 129, ...), in a hero's category (Haze: 171, 167, 153, ...), with a search inside it ("fox": 153, 72, 4) | ordered by likes every time; the requests in the log carry name filter, category and order together |
| Store, a text that is in no mod's name | GameBanana's full-text results, with the notice above them |
| Store, leaving and coming back; closing DCMM and starting it again | search, category and order were still there; after the restart category and order |
| "Browse by Hero" > Haze | opened Skins (5410) > Haze (212) |
| Settings search "nsfw"; NSFW mods Hidden / Blurred; the store's NSFW button | found Privacy & Content only; hidden mods were left out and counted ("5 hidden (NSFW)"); the store's button listed them blurred again |
| Log of these runs | no warning or error |

The installed 0.3.0 on that PC then found the published 0.4.0 by itself
("DCMM 0.4.0 is downloaded and will be installed the next time you start
DCMM", with the release notes), and "Restart and install now" brought it back
as 0.4.0 ("DCMM 0.4.0 is the newest version"). `gameinfo.gi` was not touched
by any of this: same size and modification time as before.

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
  the app on Windows, and Deadlock was not started with a mod in place. For
  0.4.0 that leaves three things seen only in tests and in the browser
  preview: the hold with the real game running, a real comparison download,
  and the launch dialog (pressing a launch button starts Deadlock).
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
