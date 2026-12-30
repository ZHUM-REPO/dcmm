# What DCMM can do

Everything, by subject. The short list is in the [README](../README.md).

- [Finding and installing mods](#finding-and-installing-mods)
- [Your library](#your-library)
- [Skins](#skins)
- [Making your own](#making-your-own)
- [Keeping old mods working](#keeping-old-mods-working)
- [Launching the game](#launching-the-game)
- [When something goes wrong](#when-something-goes-wrong)
- [Deadlock's settings](#deadlocks-settings)
- [Statistics](#statistics)
- [Servers and maps](#servers-and-maps)
- [The app itself](#the-app-itself)

## Finding and installing mods

- **Mods Store**: tabs for mods, sounds, works in progress and collections,
  search, category and order, and cards with a picture, name, author, likes,
  downloads, date and an install button (a switch once the mod is installed).
- **Downloads** are listed on a page of their own, with progress, pause, resume,
  cancel and retry. A paused download, or one the connection cut off, goes on
  where it stopped, also after a restart of DCMM. Every file is compared with
  GameBanana's checksum. When a file server of GameBanana fails or goes quiet,
  the rest comes from another one. **Settings > Mods > Faster downloads** fetches
  large files in up to 4 parts at once.
- **GameBanana's virus scan** decides what the store shows. GameBanana looks through
  every file that is uploaded; DCMM asks for the result before a card appears, and
  again right before a download. Mods that passed have a small green shield. One in
  which the scan found something is left out; its place says so and can show it, but
  DCMM does not download the file. A file GameBanana has not finished with, or could
  not look into (a damaged or locked archive), is marked "Not scanned yet" or "Not
  scanned", and is downloaded only after a question. An update is offered once its file
  has been scanned. DCMM itself never runs anything from a mod.
- **Several files, several VPKs**: on a mod's page more than one file can be
  ticked and downloaded together. When a download holds several VPKs DCMM asks
  which of them to use; all of them stay stored, and the choice can be changed
  later. Archives (`.zip`, `.7z`, `.rar`) and bare `.vpk` files can also be
  dropped on the window or added with "Add mod files". Archives inside an archive are
  opened, too, when there is no VPK beside them: some authors pack one per version.
- **NSFW Shown, Hidden or Only**: the store's NSFW button is a list of the
  three. It lasts until DCMM is closed; Settings > Privacy & Content says what
  the store starts with, and whether pictures are blurred.
- **More NSFW options**: mods that are NSFW only by their name ("nude", "18+")
  are treated like marked ones and labelled "NSFW?"; "Show" and "Hide" on a
  single mod are remembered for that mod; the blur strength is a setting. All in
  Settings > Privacy & Content.
- **Download all**: "More files of this mod on GameBanana" in a mod's window
  fetches every file you do not have yet with one click, and so does the mod's
  page in the store. What is in use stays in use; a file that changes the same
  things arrives switched off.

- **Mods from other sites**: **Settings > Mod sources** adds a site that lists
  mods in the open "dmm-source" format (sites made for Deadlock Mod Manager work
  too). DCMM first shows what the site says about itself and every web address it
  uses; only then it can be added. "Mods from" at the top of the store switches
  between GameBanana and your sources; each has a search, categories, heroes, two
  orders and the NSFW button. See [Mod sources](#mod-sources).

### Mod sources

- **Nobody checks them.** GameBanana has moderators and scans its files; another
  site is only as good as whoever runs it. So DCMM asks before every install from
  a source. The question's tick box, or the switch "Ask before installing a mod
  from it" in the settings, ends that for one source. Files from GameBanana
  install as they always did.
- **What DCMM asks a source for**: its description and its list, when you open it
  in the store and the last time is more than half an hour ago, when you press
  "Read again", and when DCMM looks for updates and you have mods from it. Only the
  addresses you saw are asked; a source that wants to use others is not read until
  you have looked at it again.
- **The files** are compared with the size and the checksum the source gives. One
  that is something else is thrown away. The mod's page says whether there is a
  checksum.
- **NSFW**: a source says for each mod whether it is NSFW. Where it does not, the
  picture is veiled like an NSFW one ("NSFW?"), and with NSFW mods hidden the mod
  is left out; the store says how many are.
- **Earlier versions**: where the source tells about them, a mod's page lists them with
  what changed in each. DCMM installs the newest one.
- **In your library** such a mod carries the name of its source. "Its page" opens
  it in the store, "Reinstall" fetches it again. Removing a source keeps its mods.
- **Updates**: "Check for updates" asks your sources as well, and a newer version
  is offered like one from GameBanana, with what the source says about it under
  "What's new". Before mods of a source that DCMM asks about are updated, there is
  one question for all of them; "Only the others" leaves them out. A source that is
  removed or switched off is not asked.
- **Parts to choose from**: some authors say which pieces of a mod belong together,
  for example one of three colors and any of the extras. Its page then asks for that
  instead of listing files, and DCMM fetches what your choice needs. Choose again there
  whenever you like; what is in your library already is only switched. An update keeps
  your choice, and asks you to choose again if the author does not offer it any more.
- **Buttons on websites** can open DCMM on a source or on one of its mods. A source you
  do not have is shown with its addresses first, as if you had typed it in, and nothing
  is installed until you press Install.
- **Making a source**: [a small one to copy](mod-source/README.md), which you can
  also add to see how all this works.

### Search, order and filters

- **Search looks in names.** The text has to occur in the name of the mod or
  sound, as one piece, in upper or lower case, from two characters on
  (GameBanana's name filter). Category, sub-category and sort order apply to
  what is found: "Most liked" with a search and a category lists the most
  liked matching mods of that category first.
- **The address or number of a page** on GameBanana, pasted into the search,
  opens that page. The search of the Mods Library knows both as well.
- **Sort orders**: Recently active (GameBanana's own order), Newest, Last
  Updated, Most liked, Most viewed, Most downloaded, Most commented, Latest
  comment, Oldest, Name A to Z and Name Z to A. With one of the two comment
  orders the cards show their number of comments. GameBanana has no rating to
  sort by; likes are the nearest.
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
- **Grid or list, pages or scrolling.** The two buttons at the
  end of the toolbar switch between the grid of cards and a list with one
  mod per line; the choice is remembered. **Settings > Mods Store** has
  **Continuous scrolling** (the store adds the next mods when you reach the
  end of the list, in place of page numbers; a "Load more" button is there
  as well) and a **Default order**: the order the store uses until you
  choose another one there, and the one **Reset** goes back to.
- **Where you left off.** Coming back to the store, for
  example from the library or Settings, puts the list at the place you had
  scrolled to, as long as it is still the same list.
- **Filters panel.** The *Filters* button opens a panel with what
  GameBanana's list cannot filter itself: categories and heroes (tick as
  many as you like), and whether the ticked ones are **left out** or are
  **the only ones shown**; "Show only: Featured by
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
- **A mod's page.** Besides pictures, files and the
  description it shows:
  - **Requirements**: what the author says the mod needs. For the ones that
    are on GameBanana, DCMM says whether you have them ("Installed and on",
    "Installed, switched off", "Not installed") in the active profile, and
    **Show** opens that mod's page. DCMM does not install them for you.
  - **Videos in the gallery.** YouTube and Vimeo videos the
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
- **Download counts.** Cards show how often a mod was
  downloaded. GameBanana's lists do not carry that number, so DCMM asks for
  it separately: one request for all the mods of a page, remembered for a
  day. **Settings > Mods Store > Download counts on cards** switches it off.
- **Featured by GameBanana.** The Filters panel has **Show
  only: Featured by GameBanana** for the mods GameBanana's staff picked. The
  dashboard's row of the same name opens the store with it switched on.
- **Collections.** The **Collections** tab lists the
  collections GameBanana members put together for Deadlock, with a search by
  name, an order and a size filter (10, 25, 50 or 100 mods and more). A
  collection's page lists its mods, with a search inside it. **Download N
  mods** queues every mod that is not in your library yet, or only the ones
  you ticked; DCMM asks first and says how many are skipped or outdated. A
  mod with several files is not guessed at: after the download the page
  lists those mods with a button to each one's own page.
- **Author pages.** The author's name on a card or on a mod's
  page opens the store on that author alone: their picture, when they
  joined GameBanana, their subscribers and submissions, a link to their
  GameBanana profile and their donation links, and below it everything they
  published for Deadlock. Tabs, search, order, filters and favorites work
  there as in the whole store. **Back to the store** brings back the list you
  came from, with its search and filters, where you left it.
  Where the author gave contacts on GameBanana, they are there as well: a page opens in
  the browser, a name such as one on Discord is copied.
- **Notices.** A card is flagged **Obsolete** when its author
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

## Your library

- **Mods Library** as cards or as a list (the list is where you drag to
  reorder), listed in load order or by **Recently downloaded** (newest download
  or update first, with how long ago; the load order itself does not change, and
  the choice is remembered). The search, the filters and the place in the list
  stay until you close DCMM; **Reset** lists every mod again. A click on the
  conflicts or updates in the status bar lists just those mods. **Select** picks
  several mods (tick boxes, a click on the mod, Shift-click for a range, Select
  all) to enable, disable, update or remove together. **Copy enabled mods**, **Copy all mods** and the selection's
  **Copy** put a list of names and GameBanana pages on the clipboard, to share
  what you play with.
- **NSFW mods in the library**: when some of your mods are NSFW, a list beside the heroes shows
  them with the others, leaves them out, or shows nothing else, and says how many there are.
  Mods marked on their page count, and those whose name says it. Leaving them out changes only
  the list: they stay installed and switched on.
- **The library by hero**: a list of your mods' heroes beside "All kinds" shows
  one hero's mods. A mod belongs to a hero when it is filed under the hero, or
  when the hero's name is in the mod's name: effects for Nurse Harrow lie in
  "VFX/Particles", and are found all the same.
- **Groups**: choose Groups in the list beside the filters, and the library shows
  your mods under names of your own, such as "Announcers" or "Try these". Drag a mod
  into a group in the list view, or right-click it and choose **Group** (several at
  once with Select). A group folds, has one switch for all of it, and can put **one of
  its mods on at random** at every "Launch modded". A mod is in one group; the load
  order stays one list for everything. Each profile has groups of its own: **Copy to
  another profile** hands them over, and the message after a change can undo it.
- **More than 99 VPKs at once**: the game loads 99 from its addons folder. What goes
  beyond that is placed in folders of DCMM's own beside it (`addons_dcmm2` and so on,
  up to 990 VPKs in all), which the game loads after the first, in your load order.
  They are gone again when they are not needed.
- **Mods that need others**: some authors list other mods that theirs does not
  work without. DCMM reads that list with each file it fetches and each time it
  looks for updates. When you switch such a mod on and the other one is off or
  not in your library, it says so and offers to switch both on or to look at the
  missing one; the mod's window lists what it needs. Settings > Mods can turn the
  question off. Something an author asks for from outside GameBanana is only on
  the mod's page in the store.
- **Right-click menu** on a library mod: open, switch, select, group, copy its
  GameBanana link, show its VPK in the game folder, open its storage folder,
  update, reinstall or remove it.
- **Add local mod**: a form for files from your computer (VPKs, one archive or a
  folder) that shows what each VPK holds before adding, lets you order them or
  add them as separate mods, and takes a name, category, hero, cover picture and
  description.
- **Replace files** on a mod added from files puts newer VPKs in place of its
  own and keeps its name, details, place and on/off state.
- **Unrecognized files**: VPKs in the game's addons folder that DCMM did not put
  there get a notice with **Review files**, which shows what each one holds
  (kind, hero, files, size) with Show in folder, Add to library and Delete; Hide
  keeps the notice away until the files change. A mod that is added stays where
  the game has it, and in the same order. With big mods on another drive that
  takes a while: DCMM shows how far it is, and you can go on meanwhile.
- **Files missing**: a mod whose files were deleted from DCMM's storage outside
  DCMM is marked and left out of the game until its files are downloaded again
  or replaced.
- **Update dialog**: Update all lists each update with the file you have, the
  newer file and the author's notes since; leave a mod out, or skip an update
  until a newer file comes out. **Force update** under Manage files puts the
  newest file of a GameBanana mod in place of yours, and **Reinstall** downloads
  the file you have again.
- **Marks of updates**: mods with a newer file say so on their cards and in the list,
  those that are switched off as well. **Settings > Mods > Mark mods that have an
  update** takes the marks away; the status bar and the Updates filter stay.
- **Snapshots before updates**: DCMM copies the game's addons folder before
  several mods are updated together (or before every update, or never), and
  nothing is updated when the copy cannot be made. You choose how many snapshots
  and how many previous versions of each mod are kept. A snapshot put back takes the
  place of what is in the folder; files you put there by hand are kept in another
  snapshot first. That one says "1 file of yours", and does not go with age while
  the file is nowhere else.
- **Reinstall your mods**: Settings > Storage downloads all of your GameBanana
  mods again, or the ones you tick, in case files were damaged or changed. Each
  mod is replaced only once its download has arrived; order, on/off state and
  variants stay, and mods of your own are left alone.
- **Share a profile**: the profile menu makes a code (or a file) of the mods
  that are on, in their order. A friend pastes it into DCMM and gets a profile
  with the same mods; the ones they lack are downloaded from GameBanana. No
  server is involved.
- **Profile descriptions**: a profile can say what it is for; the profile menu
  shows it, and an export carries it.
- **Export for other mod managers**: the library as a Mod Interchange bundle
  (the open format Deadlock Mod Manager and Grimoire use), with profiles and
  crosshair presets if you like.
- **Import from other mod managers**: brings in such a bundle from Deadlock Mod
  Manager, Grimoire or another DCMM. Each mod is listed as new, already in your
  library or with files missing before anything happens; the chosen ones come in
  with their details, GameBanana link, on/off state and order after your own
  mods, profiles go into yours of the same name or new ones, and copies the
  other manager left in the game folder can be deleted. Importing the same
  bundle again adds nothing.

### Local mods and their GameBanana page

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

## Skins

- **Several skins per hero**: on the Hero Skins page every skin of a hero is a
  switch of its own, for example an outfit and a separate weapon. Before a
  second one goes on, DCMM compares the two and says which files both change,
  lets you choose which skin the game shows there, and asks: use both, only the
  new one, or neither. The same question comes in the Mods Library. Settings >
  Mods can turn off the question, or go back to one skin per hero.
- **A hero's other mods**: the Hero Skins page also lists mods made for one hero
  that are no skins (voice lines, effects), each with its own switch, apart from
  the choice of a skin.
- **Skin shuffle**: on the Hero Skins page a hero's skins can take turns.
  "Launch modded" then puts another of the ticked skins on every time. The
  default look can be ticked too, so that Deadlock's own look takes its turn, and
  **Shuffle** at the top of the page does it for all heroes at once.
- **Pictures for skins without one**: a skin you added from a file often has no
  picture. DCMM draws its 3D model for the card, in the pose of the hero
  selection, one skin after another while Deadlock is closed. A picture you
  chose or one from GameBanana is never replaced.
- **3D preview**: the models in a mod can be looked at before playing with them,
  from the mod's page, the right-click menu and Hero Skins. Turn it, zoom, and
  compare it with the game's own model or with what all the mods that are on
  make of it. Each variant of a mod can be looked at, also one that is off, and
  the picture can be saved.
- **Skins in motion**: the 3D preview shows a hero in the game's own animations.
  It opens in the pose of the hero selection; under "Pose or movement" there is
  everything the hero can do, from running and sliding to melee and each
  ability. Hold it still for a picture, or change its colors in that pose. The
  picture of a skin you make shows it, too.
- **Cloth that swings**: in the 3D preview, coats, hair, straps and chains hang
  and swing while a hero moves, as the model's own setup ties them: they fall,
  stay out of the body and keep their length. A switch holds them still. It is
  near enough to look at a skin in motion, not the game's own cloth to the
  number.
- **Effects in the 3D preview**: what a hero always has around it now moves on
  the model: the glow on Abrams' book, the sparks at Wraith's hand, the stars in
  Dynamo's head, the arcs on Frank's bolts. A skin that brings its own shows
  those. A switch hides them. Glass is see-through now. They look near enough to
  see what a skin does, not the same as in the game.
- **Effects of abilities in the 3D preview**: a movement of a hero now comes
  with its effects: the flames of Infernus' dash, the smoke and the shield of
  Abrams' leap, the cards around Wraith. "Effect" in the tab View lists the
  effects of every ability, of the weapon and of melee, to look at one by
  itself, and says which of them a mod changes. A mod that has nothing but
  effects can be looked at in 3D as well, on the game's hero.

## Making your own

- **Other colors for a skin**: "Change look" on a mod's page and in its
  right-click menu, "Colors" in the 3D preview, and for the game's own look of
  any hero "Hero look" on the Hero Skins page. Click a color on the model, say
  what it becomes, and its shadows and folds change with it; or shift the hue,
  strength and brightness of everything, or give it all one color. What you see
  is what is saved: a skin of its own, with a picture of it, that works without
  the one it was made from and can get other colors again later.
- **Patterns on skins**: under "Change look", a color can become a pattern
  instead of another color: a fade from the feet to the head, stripes, tiger,
  camouflage, leopard, dots, marble, liquid, galaxy, cracks, checks or pixels,
  in two to four colors and any size. It goes on over the model from one part to
  the next, folds and shadows stay, and the 3D view shows it at once, as it will
  be saved. Guns get enough pixels for it, too.
- **Hiding parts of a model**: a backpack, a hat, a cape, or the smoke around a
  head. "Change look" shows the skin in 3D; on its "Parts" tab the part under
  the pointer lights up, and a click hides it. The list beside it shows where
  each part is, also behind the rest, and brings it back. The skin is saved as
  one of its own, with other colors if you like, and nobody but you sees the
  difference.
- **Pictures of your own for a hero**: "Hero pictures" on the Hero Skins page
  replaces the card (also hurt and gloating), the small portrait, the minimap
  icon, the one in the top bar and the weapon. Choose or paste a picture, move
  and zoom it in the frame, use it for all of them, or take the view from the 3D
  preview. They become one mod, which stays on whichever skin you use and can be
  changed later. A skin with other colors can give its colors to the hero's
  pictures, too.
- **Sounds of your own for a hero**: "Hero sounds" on the Hero Skins page lists
  everything a hero is heard with, by ability, weapon, voice lines (with what is
  said, so that you can search for it), pings, steps and so on. Listen to it,
  put your own MP3, WAV, OGG, FLAC or M4A in its place, several to take turns,
  or silence, for one sound or a whole list. Yours is made as loud as the
  game's, and you can turn it up or down from there. All of it becomes one mod
  that can be changed later.
- **Other colors for a hero's abilities**: "Hero effects" on the Hero Skins page
  lists the effects of every ability and of the weapon with their colors. Give
  all of them one color with a click, or each ability its own, or change single
  colors as on a skin. The result is a mod that works with any skin of the hero
  and can be changed later. Effects that other heroes or items use, too, stay as
  they are.
- **A mod as one VPK**: "Save as one VPK" on a mod's page or in its right-click
  menu puts all of it into one file, for a friend or another mod manager. A skin
  you made comes with the one it was made from, so it works for whoever gets it.
  Ask before you pass on the work of others.
- **Making mods**: a page for what you are working on. Follow the VPK that your
  editor writes, or the folder that your mod is compiled into: each new state is
  packed, taken into your library and put into the game. While Deadlock runs it
  waits, and one click restarts the game with it.

## Keeping old mods working

- **Outdated mods**: every mod is checked against the current game. One made for
  an older version of Deadlock, whose copy of the game's text lacks lines added
  since, is marked **Outdated**; **Fix** (or "Fix N mods" for all of them) fills
  those lines in from the game and keeps the mod's own text. The fix is a VPK of
  DCMM's own, loaded ahead of every mod, so the mod files never change and **Use
  original files** turns it off. It is built again by itself when the game
  updates. DCMM asks before a launch with outdated mods, and Settings > Mods can
  fix them automatically. Hero skins made before the 16 October 2026 update are
  checked as well: Fix gives back the footstep sounds of a skin whose sound
  block still has its old name, and it also moves a skin's camera and aim points
  from before the update into the current frame (a model whose points cannot be
  changed in place is marked **Needs update**).
- **Skins for former models show again**: twelve heroes, such as Abrams, Dynamo
  and Infernus, have got another model since 2024, and the game no longer looks
  at the old one, so a skin for it does nothing. DCMM says so, and its fix puts
  the skin in the place of the present model, with that one's animations, camera
  and footsteps.
- **Old skins move again**: in January 2026 Valve took the heroes' old animation
  files out of the game, so skins from before that stand stiff and slide, with a
  stuck camera. DCMM's fix gives them the animations, camera and footsteps of
  the game's own model, also when Valve has put the hero's bones together in
  another way since. The mod's files stay as they are.
- **Old skeletons make way**: some skins bring a copy of the hero's skeleton
  file. When Valve adds a bone, the game's animations move the wrong bones of
  such a copy. DCMM's fix gives the game its own file back and hangs the skin's
  bones where that needs them.
- **A mod's own animations go along**: a skin that brings an old copy of a
  skeleton together with animations of its own needed an update from its author
  until now. DCMM makes those animations fit the game's present bones, so such a
  skin is fixed like the others. Inside, the code was tidied up on the way to
  1.0; nothing else works differently.
- **Old lists of heroes and items**: a mod that changes a hero or an ability
  ships the game's whole list, and after a game update that copy lacks new
  heroes and items and brings old values back. DCMM tells from which version of
  the game the copy is and what the mod itself changed in it, and the fix puts
  just that onto the game's current list. The mod's files stay as they are.
- **Several mods, one list**: two mods that each change a hero both bring the
  game's whole list of heroes along, and the game reads only one of them. "Put
  them together" on either mod's page, or the switch in Settings > Mods, makes
  one list with the changes of all your mods. Where two change the same value,
  the mod higher up in the load order counts.
- **HUD mods are checked**: a HUD mod brings its own copies of the game's
  layouts. When the game's got new parts since, the mod is marked, and its page
  names what its layouts lack and since when the game has it. What an author
  left out on purpose is not counted.
- **Files a mod needs**: a skin or an effect names other files. When one of them
  has gone from the game, the mod's page says which, and that parts of the mod
  can look plain. When another of your mods has it and is switched off, one
  click switches that one on.
- **Fonts of mods**: the game does not find a font inside a mod. DCMM puts the
  fonts a mod brings, in its VPKs or beside them in the download, into the
  game's folder of fonts while the mod is on, and takes them out with it. A font
  of the game that has to make way is kept and comes back. A mod's page shows
  its fonts and can keep them out of the game.

## Launching the game

- **Launch options**: Settings > Launch options has a switch for skipping the
  intro, the developer console, the console log, high priority, controllers,
  VSync and `autoexec.cfg`, a choice of graphics API and window, and options of
  your own with a name and a switch each. They can be left out of **Launch
  without mods**. What was typed into the old text field is taken over. Options of
  your own that your version of Deadlock does not know, such as `-windowed`, say so.
- **Questions before a launch**: a `map` command in `autoexec.cfg` (Deadlock
  would open that map at every start) and map mods that are switched on are
  asked about first: switch them off and launch, or launch anyway. The question
  about map mods can be turned off.
- **Mods only when launched from DCMM** (Settings > Game, off until you switch it
  on): whenever Deadlock closes, DCMM gives it its own `gameinfo.gi` back, so starting
  it from Steam gives you the game without mods, and **Launch modded** the one with
  them. If DCMM is closed by then, it does so the next time it opens.
- **What Steam is doing**: while Deadlock has not opened yet, the launch window
  says whether Steam checks the game, updates it, prepares shaders or installs
  something, and when Windows may be waiting for your permission. DCMM goes on
  waiting for up to 20 minutes, and puts your mods in place again when the game
  was updated in between.
- **Game updates**: a bar under the title bar says when Steam is updating
  Deadlock (with its progress when Steam writes it down), has an update waiting
  or paused, and afterwards that the game was updated: with **Switch mods on**
  when the update put `gameinfo.gi` back, and **Patch notes**. **Launch modded**
  asks first while an update is not finished, because the game would open
  without your mods.

### What the launch window shows

![Launch dialog](screenshots/launch.png)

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

### While Deadlock is running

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
- With **Settings > Mods > Switch new mods on** turned off (on by default), every new mod stays off until you switch it on, game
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

The other changes wait too, with **Settings > Mods > Wait for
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

## When something goes wrong

- **Report a problem**: at the bottom of the window, and as **Report** on an error
  message or a page that broke. DCMM asks what you did, saves one file in your Downloads
  folder that shows what happened (the error, the last steps before it, the log, the list
  of your mods, the state of the game folder), and opens the page on GitHub where its
  problems are collected, with your words and the error filled in. You drag the file in
  and send it; until then nothing leaves your PC. Everybody can read that page. For a chat,
  DCMM copies the same as text, and "Only save the file" is enough. Your Steam account,
  passwords, notes and pictures are not in it, and the names of your Windows folder, your
  PC and your Steam profile are replaced. It is plain text, so you can look into it first.
- **When only DCMM's window crashes**, DCMM opens its page again by itself. Downloads and
  changes to your mods go on meanwhile. A bar says so and offers a report.
- **When Windows keeps DCMM out**: with the protection against ransomware on (Windows
  Security > Virus & threat protection > Ransomware protection), unknown programs may not
  write to the desktop, to Documents, or to folders you added. DCMM says so when it meets
  that. Allow it there under "Allow an app through Controlled folder access", or keep a
  portable copy in another folder.
- **When DCMM itself crashes**, or hangs and you end it, a bar says so at the next start
  and offers the same report. If DCMM cannot open its window at all, a message says why
  and can save the file with the log.
- **Crash check**: when Deadlock crashes within ten minutes of its start, DCMM
  says what is different from when it last ran well (mods that were switched on
  or have other files, their order, `autoexec.cfg`, launch options, other files
  in the addons folder, a game update), with a button to take each change back,
  and names a mod when the game's own crash report mentions one of its files.
  Settings > Mods switches it off. Nothing leaves the PC.
- **Find a broken mod**: something is wrong in the game and you don't know which
  mod it is? DCMM switches some of the mods in question off, you launch and say
  whether the problem is still there, and each answer rules out about half of
  them: 12 mods take 4 to 6 launches, 100 mods 7 to 9. It also finds mods that
  only break together, says when the mods are not the cause, takes answers back,
  counts a crash as an answer, survives a restart, and puts every mod back at
  the end. Mods Library > Find a broken mod, or from the crash check.
- **How mods work for others**: people who use DCMM can tell each other when a file of a
  mod crashes the game, looks or sounds wrong, does nothing, or works. DCMM asks once
  whether you want that (later: **Settings > Shared lists**). Then the number of people
  who said what stands beside the files on a mod's page, in the window with updates and
  in your library, where a mod that several people call broken has the mark "Reported".
  **How does it work?** beside a file says it yourself; the result of "Find a broken mod"
  and the crash check have **Tell others**. Nobody signs in. What is sent is your answer,
  the numbers of the mod and its file on GameBanana, the version of Deadlock and a
  scrambled number that only shows a second answer about the same file from the same PC.
  The settings list what you said and take it back, one by one or all at once. A newer
  file of a mod starts without answers, "it works" counts for one version of Deadlock,
  and every answer goes after 120 days. The numbers are what people pressed, nobody
  checks them, so they are a hint and never stop an installation.
- **Safer when something goes wrong**: when DCMM is ended or the PC goes off in
  the middle of applying or updating mods, the next start puts it right, and the
  game never sees half a VPK. The lists of your mods and profiles and your
  settings have copies that take over when one is damaged. A VPK that another
  mod manager put in the place of one of DCMM's is left alone. A virus scanner
  that holds a file for a moment stops nothing.
- **The log**: Settings > Logging shows it. Everything you do in DCMM leaves a
  line that says how it went and how long it took, or why it failed; also a
  step that never ends, every message you saw, and a crash with the place in
  the program. An **error** is something that went wrong in DCMM itself; what was
  refused for a reason, such as no connection or a wrong entry, is a **warning**.
  "Debug" adds the small steps in between.
- **Troubleshooting bundle**: Settings > Logging saves the same file without a report, to
  look into it yourself or to send it to someone who helps you. The game's newest crash
  report goes in if you tick it; the crash reports Deadlock has written are counted and
  shown there, too.

## Deadlock's settings

- **Crosshairs in the game's own settings**: Deadlock no longer follows
  crosshair commands in `autoexec.cfg`; it keeps the crosshair in its reticle
  settings. DCMM writes it there now (while the game runs, once it is closed)
  and puts your former one back when you take it out. The editor has everything
  the game's menu has: line and dot size, borders with gap and color, whether
  the lines move, and whether heroes keep reticles of their own shape. The
  preview draws it as the game does. Codes are the game's own (`DL.…`): copy one
  from Deadlock's settings into DCMM or the other way round. Older codes made of
  console commands can still be loaded. What you design stays while you look at other
  pages, until DCMM is closed; when you load another crosshair, **Undo** brings yours
  back.
- **Command library**: below the autoexec editor, 73 console commands with what
  each does, in ten groups and with a search. Set a value and press Add; a
  command that is in your file shows the value the file gives it and changes
  that line. Each was seen to count in the running game, and DCMM looks for the
  names in your installed game: a command it lacks is marked.
- **Lines that do nothing**: game updates take commands away, and the game skips what
  it does not know without a word. When you open or save `autoexec.cfg`, DCMM looks up
  every command in it, those behind keys and aliases as well, in the files of your
  installed game and names the lines it no longer has. One click puts `//` in front of
  those that do nothing at all.
- **Performance configs**: the Performance page keeps `gameinfo.gi` tunings
  other players share. Paste a whole file, its ConVars block or lines from a
  `.cfg`, see every setting next to the game's own value, untick what you do not
  want, and use it. DCMM writes one config at a time into the game's file next
  to your mods, writes it again after a game update and before every launch, and
  takes it out without a trace.
- **Your own performance config**: change the values of a config with a switch,
  a choice or a field, put one back to what it came with, add settings, start an
  empty config or keep a copy. The history lists every step with what changed,
  undoes the last one, and brings an older version or a deleted config back.
- **Video settings in a performance config**: a config can bring settings for
  the game's `video.txt` along, from a file somebody shared or as your game has
  them now, shown with the names and choices of the game's own menu. Your values
  come back when the config is turned off; what you change in the game in the
  meantime stays yours, and the file from before the first config is kept and
  can be put back.
- **Changes you make in `gameinfo.gi` yourself**, by hand or with another program,
  are lost with the next game update. DCMM notices them, says so when it starts and on
  the Performance page, and keeps them as a config with one click: then it writes them
  again after every update. Or leave them as they are, and it does not ask again.
- **Other launchers**: the Deadworks launcher and other mod managers write lines of their
  own into `gameinfo.gi`. DCMM leaves them where they are, with and without mods.
- **Performance configs from GameBanana**: open an archive with configs in it or
  paste the address of its GameBanana page; when there are several, you choose
  one, and its `video.txt`, author and link come along. "Find configs" on the
  Performance page shows them in the Mods Store. A download that is a config and
  no mod, or a mod that brings one, says so and can be looked at.

## Statistics

- **Player profile**: the button at the right of the title bar connects a Steam
  account. **Sign in through Steam** opens Steam's own page in the browser (DCMM
  learns which account it is, never the password), or you pick an account Steam
  remembers on this PC, or search by name, Steam ID or profile link. The page
  shows rank, wins and losses, play time, KDA, streaks, most played heroes, the
  last 13 weeks and the matches, for all matches or per kind. Match data comes
  from the community Deadlock API.
- **Player page tabs**: next to the overview, which now shows your form over the
  last 50 matches, **Heroes** (won, KDA, souls, damage, accuracy, headshots and
  MVP per hero), **Items** (how the matches with each item ended compared with
  your usual share of wins, per hero if you like) and **People** (who was on
  your team or against you most often). Each follows the kind of match picked
  above, and a column's name sorts by it.
- **Pages of your own**: the plus behind the tabs makes a page you put together
  yourself. It starts with a few tiles; **Change this page** adds more (rings, single
  numbers, one hero, your form, best heroes, days of the week, items, people, matches),
  each can be dragged by its grip, made wider or narrower, and taken off again. The
  page that was open last opens first the next time.
- **A time of your choice**: beside the kinds of match, everything on the page can be
  limited to a ranked season or to the days from one date to another.
- **Match details**: a click on a match of your profile opens it: both teams
  with score, souls, damage, healing and accuracy, who was ahead and by how
  much, what each team took, and every player's build at any moment of the
  match, with what was sold or built into something else.
- **Deadlock Wrapped**: the connected player's year as a story that plays by
  itself: matches and hours per month, the hour and day played most, top hero
  and top five, match of the year, streaks, rank over the year, teammates, how
  often the game named you the best player, and how you play compared with
  everyone's matches. The last chapter is a picture (wide or tall) to save or
  copy. Open it from the profile page or its menu.
- **Party**: Stats > Party rates what you and your friends queue with. Each player
  gets up to three heroes they offer, and DCMM shows every line-up the queue can
  make of them, best first, with the share of matches such a one wins, for the days
  and ranks you choose. For two players that is how often these two heroes won
  together. Larger line-ups were hardly ever played twice, so they are estimated from
  how their heroes do alone and two by two. It also names the one change per player
  that would help most.
- **Live match**: Stats > Live match shows your match while you play, for
  example on a second screen: souls, levels, kills and damage of all twelve
  players, how the lead went, and your own pace. A small script in the bar at
  the top of the game's screen writes what the bar shows into the game's log,
  and DCMM reads it there. Deadlock counts kills and assists only while its
  scoreboard is open, so they are from your last look at it. Off until you
  switch it on; it knows nothing that you do not see yourself, and nothing
  leaves your PC.
- **Share match data**: the Stats pages get their numbers from deadlock-api.com,
  which can read a match only when somebody gives it the key. When you open a
  match or a replay in Deadlock, Steam keeps such a key in its download cache.
  Settings > Match data lets DCMM pass it on, and ask for the matches you just
  played, so that they get complete details. It is off until you switch it on;
  what goes out is the number of the match and the key, nothing about you or
  your account. It can also ask Deadlock's servers for the keys of all your own
  matches, with a Steam login of its own: you scan a QR code with the Steam app
  and allow it on your phone, DCMM never sees your password, and signing out
  ends that login at Steam as well. Such a login could do what Steam on your PC
  can, so DCMM says what it does with it before you sign in, and keeps it locked
  with your Windows account. While it asks, for a minute or so, Steam shows you
  as playing Deadlock.

## Servers and maps

- **Community servers**: the Server Browser has the public list of servers that players
  run, with their own maps and rules: name, map, how many are on it, country and ping.
  Search it, keep only those with players, with room, without a password or with a map
  you have, and sort by players, ping or name. A click on the number shows who is
  playing, **Join** goes in through Steam, and the bookmark puts a server into **Your
  list**, where you can also add one by its address. The list comes from Deadworks, the
  project most of these servers run on. For the ping DCMM asks each server, so whoever
  runs it can see your IP address, as when you join; **Ping: on** switches that off.
  Much of that list is games somebody started on their own PC. They have no name, and
  hardly any lets people in from outside, so they stand below the servers, behind
  **Show them**.
- **Files of a server**: many community servers have maps and addons of their own. When
  you press **Join**, DCMM asks the server what it needs. If something is not here, a
  window lists each file with its size and says from whose computer it comes, before
  anything is fetched. **Download and join** gets them, checks each against the
  checksum the server gave, and puts them into folders beside your mods; **Join without
  them** goes in as you are. You choose whether your mods are loaded there as well.
  The game looks for such files only when it starts, so with Deadlock open **Join** offers
  to close it and to start it again for the server.
  The game looks into those folders only while you play on such a server. **Settings >
  Storage** shows how much space they take and deletes them.
- **Servers with another version of Deadlock**: after an update of the game, community
  servers run the old version until whoever hosts them updates them. The game connects to
  such a server, is turned away, and opens the hideout. DCMM compares the game's own map
  with the one the server names: a server that differs has the mark **Other version** in
  the list, and **Join** says so first.
- **Servers behind Steam's relays**: a server on somebody's own PC often has no open port.
  Players reach it through Valve's relays then, which also keeps the host's IP address
  private, and its address looks like `[A:1:3481551874:53236]`. **Your list > Add server**
  takes that, or the whole command for the game's console that a friend sent you
  (`connect [A:1:...]`). Such a server answers no questions from outside the game: the list
  says *Steam relay* where the ping would be, and cannot tell whether it is on. If it has a
  password, say so when you add it. An address that begins with `[A:` is a new one after
  every start of the server; the pencil beside a server of your list changes it.
  **Join** starts Deadlock for the server. If the game is open already, DCMM offers to close
  it first, or copies the command for the game's console.
- **Servers with a card**: a host whose server has a new address after every start can keep
  a *server card* on the web, a small file that says where the server is now
  ([for hosts](SERVER-CARD.md)). Add the https address of the card once; for one on GitHub
  the page you see there will do, of the file or of the whole repository. From then on
  **Join** reads the card again each time and goes to where the server is. The list shows
  the name, the map and when the server started. Whether it still runs nobody can say, so
  the list does not either. If the card names files the server needs, DCMM lists them
  first, as for any community server. A card starts nothing and downloads nothing by
  itself. If it cannot be read, DCMM says why and offers the last address it knows.
- **A card on a secret page**: it can lie on a page of GitHub (a gist) that only those find
  who have its link. Whoever has the link finds the server, so treat it like a password.
  DCMM does: its log, reports about problems and the list on your screen say
  `gist.github.com` and no more.
- **Small mods in a card**: a card can bring some for the server's players, for something
  its mode shows. DCMM asks before it uses them, and again when the host has put in another
  version. The game has them on that server only: DCMM puts them in place when you join and
  takes them out when the game was closed. Forget the server, and they are gone.
- **When joining does not work**: DCMM reads in the game's console log what became of it
  and says why: another version, a wrong password, a full server, no answer. It can do
  that when DCMM starts the game for the server, which happens with your launch options,
  or when "Write a console log" is on in them.
- **Servers and their maps**: the Server Browser says when you do not have the
  map a server plays, looks for it in the store, or switches on the mod it comes
  from before you join. A server's player count opens the list of who is
  playing, and the command for joining it can be copied for friends.
- **Play a custom map**: a map mod's page in the library names its maps and has
  **Launch map**, which starts Deadlock with your mods and opens the map. The
  launch window then shows the console command friends join you with, and copies
  an invitation with the map's page in it.
- **Server Picker**: choose where Deadlock may look for servers. The page lists
  Valve's places by region, with your ping to each and how many of your matches
  of the last three months were there. "Block Europe" closes a whole region, a
  switch a single place; there are ready-made choices (only places up to a ping,
  only where you played) and your own. Windows' firewall does the blocking, for
  Deadlock alone, and Windows asks for your permission each time. It takes over
  what the Deadlock Server Blocker has blocked. It is no guarantee: Valve
  decides where a match runs, and a party plays in one place for everybody.

## The app itself

- **Setup**: the first time it starts, DCMM goes through what matters in seven
  small steps: the game's folder, when Deadlock has your mods (always, only when
  you launch it from DCMM, or not yet), mod files that are already in the game's
  folder or in another mod manager, a theme and what to show of NSFW mods, and
  which extras you want. At the end it says what is set and whether GameBanana
  answers. Each step can be passed over, and Settings > Application opens the
  setup again.

  ![The setup of the first start](screenshots/setup.png)

- **Seasons**: for Halloween, Christmas, New Year, Lunar New Year and Easter DCMM
  can dress up, with colors (dark or light, as your theme is), something in the
  air behind the pages, eight small things hidden at the edges of its pages, and
  a small game: a house full of ghosts, an Advent calendar with something worth
  knowing behind each door, a night sky to light up with rockets, a game of
  pairs, and an egg to paint. When a season begins, the dashboard asks. Its name
  in the status bar opens its window, where it can be put away until next time or
  shown in the colors of your theme. Settings > Application can always dress up or
  never, and shows each season at any time. Nothing moves while Deadlock runs,
  while another window is in front, or with less movement asked for.
- **Its own window frame.** The title bar holds the profile chip on the left and
  "Launch without mods", "Launch modded", an "Apply" button while changes are
  waiting, and the window buttons on the right. Drag the window by it;
  double-click to maximise.
- **Sidebar**: *General* (Dashboard, Downloads, Settings), *Mods* (Mods Library
  with the number installed, Mods Store), *Servers* (Server Browser, Server
  Picker) and *Customization* (Crosshairs, Hero Skins, Performance, Stats, Making
  Mods). "Collapse menu" shrinks it to icons.
- **Status bar** at the bottom: small indicators for the game, the mod switch
  and the enabled mods (hover for the words; anything that needs attention is
  written out), and "Check for Updates" on the right.
- **Dashboard**: a large banner that starts with GameBanana's top mod of the
  week and then rotates through the most liked mod of each big GameBanana
  category, counters (installed, updates, in queue), "Browse by Hero" (with
  a **Random** button), and rows: "Trending on GameBanana" (its top
  mods of today, the week and the month) and "Featured by GameBanana", then a
  "Popular in ..." row for the largest categories. A **Latest mods** card lists
  the five newest mods, and each "See all" opens the store with that row's own
  category and order (for example Skins, most liked first). Game folder state
  and patch notes follow below.
- **Settings** has its own list on the left, from Game to About. The autoexec
  editor and the theme builder live there, too. The search above the list also
  finds a part by what is in it ("nsfw" finds Privacy & Content).
- **Extras**: **Settings > Extras** lists what DCMM does beside looking after mods
  (servers, crosshairs, hero skins, performance, statistics, your profile, making
  mods). One that is put away leaves the menu; what it put into the game stays, and
  the page says so. **Only mods** puts all of them away at once and pauses Discord,
  plugins and sharing match data. Switched off again, everything is as it was.
- **Themes**: Nocturne, night blue with a faint pattern behind the pages
  (Settings > Application switches it off), is the first of ten. **Settings >
  Themes** also builds one of your own from four colors, and imports and exports
  them. Quiet text is made strong enough to be read on the colors you choose.
- **Background picture**: **Settings > Themes** puts a picture of your own
  behind the pages, from a file or from a link, with any theme. How strongly it
  shows and how much it is blurred can be set, and the sidebar and the bars can
  let it through as well. DCMM keeps its own copy; a link is fetched once.
- **Keyboard shortcuts and zoom**: keys for every page, launching the game, the
  game's folders, zooming and maximizing, for example Ctrl+3 for the Mods
  Library and Ctrl+= to zoom in. **Settings > Shortcuts** changes, removes and
  resets them and sets the size everything is drawn at (70 to 160 %). Where that
  leaves little room, the menu on the left folds to its icons.
- **Preview volume and movement**: sound previews start at a volume of your
  choice (**Settings > Mods Store**), and **Settings > Application > Movement**
  reduces animations and stops the dashboard's banner from moving on by itself,
  or keeps them whatever Windows says.
- **Messages**: Settings > Application lets you choose which corner or edge of
  the window DCMM's messages appear in. The one about a download shows how far
  it is and turns into what became of it.
- **Notifications**: Settings > Application > Notifications. What DCMM has to
  say while another window is in front (a finished download, an update, a
  problem) also comes as a notification of Windows; a click on it opens DCMM.
  It is off until you switch it on. During a game it waits, and comes in one
  when you close Deadlock, unless DCMM is what you see then. **Show one** tries
  it, and says so if Windows has "Do not disturb" on: then notifications only
  go to its notification center (Windows key + N).
- **Did you know?**: now and then a small hint at something that is easy to
  miss, right beside it, at most one in twelve hours. What you have used is not
  pointed at. Settings > Application switches the hints off.
- **What you play, in Discord**: Settings > Discord shows your friends where you
  are in Deadlock (a match, the queue, the hideout, a map of your own), your
  hero with a picture, how many mods are on and how large your party is. It is
  off until you switch it on, and goes only to the Discord app on your PC. The
  game's place and your hero are read from its console log, which a launch
  option switches on. Texts and both pictures can be your own: everywhere, for
  one part of the game, or for one hero. Two buttons can open a page of yours.
  Setups are kept as presets, and a code gives one to a friend; what is in a
  code you see before you add it.
- **Storage**: Settings > Storage shows what DCMM keeps on this PC and how much
  space it takes, clears previous versions, snapshots, the cache and old logs,
  and moves your mods to another folder or drive. When a move cannot get to its end,
  or the PC goes off in the middle, everything goes back to where it was. On
  Deadlock's drive the game
  folder uses links, so each mod is on the disk once. If the drive is not
  connected, DCMM says so and leaves the game folder alone. "Place again" puts
  every mod into the game folder from scratch. DCMM keeps 4 MB of the
  disk for itself (`reserve.bin`): when the disk is full it can still save your changes,
  and take mods away to make room.
- **Network**: Settings > Network checks whether every service DCMM uses can be
  reached and says what may be in the way, compares GameBanana's file servers
  and lets you choose the one to download from first, and connects through a
  proxy of your own (HTTP, HTTPS or SOCKS5).
- **About and third-party notices**: Settings > About says what DCMM relies on,
  shows its license, and lists every package it ships with that package's own
  license text.

### Plugins

A plugin is a small program by somebody else that adds a page to DCMM, with an entry
in the menu on the left. **Settings > Plugins** has them. They are off until you
switch **Run plugins** on.

A plugin comes as a `.zip` file. **Look at a plugin…** reads it and shows who made it
and everything it may do before you add it:

- see your mods and profiles;
- switch mods on and off and change the profile;
- add mods it makes (DCMM asks you about each one);
- know whether Deadlock is running;
- keep working while its page is closed;
- exchange data with web addresses, which it has to name.

What is not in that list it cannot do. Nobody checks plugins, so they run closed off:
without your files, without the internet but for the addresses they named, and without
DCMM itself. What a plugin may see, it can also pass on to those addresses, so add only
plugins from people you trust. The line above its page says whose it is; a plugin never
needs your password.

For a newer version, look at its file in the same way. DCMM marks what it wants to do
more than the one you have, and keeps what the plugin remembered. The switch beside a
plugin turns it off, **Remove** deletes it and all it kept.

An example is [Session Log](plugins/session-log.zip): it writes down when you played and
which mods were on, and shows what changed since the time before. How to make one is in
[plugins/README.md](plugins/README.md).

### Automatic updates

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

**Two channels**. Settings > Application > Update channel says
which versions a copy gets:

- **Experimental**: every version as soon as it is published. New things first,
  and now and then one that does not work yet. Every copy starts here and stays
  until you choose otherwise.
- **Stable**: finished versions that were tried in the running game. Fewer
  updates, and what is new comes later. The first one is 1.0.

**What the numbers say.** 1.2.0 is a version for Stable, and 1.2.1 is the same
with the first bugs fixed that were reported. A fourth number is an Experimental
version: 1.2.1.19 is the nineteenth one after 1.2.1. A higher number is always
newer. Until 1.0.0.30 there were three numbers, and each version had a middle one
of its own: 1.0.0.28 was called 1.28.0 then.

A new choice is looked at right away. Going from Experimental to Stable never
takes you back to an older version: DCMM stays as it is until a newer one is
Stable. An Experimental version that was downloaded and is not installed yet is
dropped.

Settings > Application has the switch ("Update DCMM automatically", on by
default), the current state, "Check for a new version", and "Restart and
install now" for when you do not want to wait. Its **What's new** button
lists every version's notes.

Copies that were not installed by the setup program (a
[portable copy](../README.md#what-it-touches-and-what-goes-out), a development build, Linux, macOS) only
announce a newer version; they never run an installer over themselves.

**Where updates come from.** The `updates` branch of
<https://github.com/ZHUM-REPO/dcmm> holds `channels/experimental.json` (version,
size and SHA-256 of the installer, and a signature), `channels/stable.json` with
the same for the newest Stable version, and the installers. (`latest.json` and
`stable.json` beside them are for copies from before 1.0.0.30, which count
versions in the old way.) The two version files also say where DCMM's own small server for the
shared lists is, signed with the same key. The updater talks to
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

A start through a `dcmm:` link or with a mod file does not install a waiting
update, because the link or file would be lost; the next plain start does. A
check that fails (no connection) is repeated on the next of these occasions.
"Check for Updates" in the status bar is about mods; DCMM's own check is in
Settings > Application.

**Getting DCMM.** The [page of the `updates` branch](https://github.com/ZHUM-REPO/dcmm/tree/updates)
links the setup program of the newest Stable version and of the newest one.
Run it once; from then on that copy updates itself.
