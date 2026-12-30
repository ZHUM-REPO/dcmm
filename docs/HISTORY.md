# How DCMM came to be

What each version brought, how it works inside and how it was checked, newest first from "One feature per version" on. It is written along the way and not changed afterwards: what a version says about itself was true then. How DCMM stands now is in [DESIGN.md](DESIGN.md).

One thing was changed afterwards: since 1.0.0.30 versions are counted as `major.stable.fixes.experimental`, and the ones after 1.0.0 got their numbers of today here. What is called 1.0.0.1 to 1.0.0.28 was released as 1.1.0 to 1.28.0.

## One feature per version (from 0.5.0)

Requested on 17 December 2026: add everything Deadlock Mod Manager has, one
feature per version, each released as soon as it is finished, the next one
started while the release builds. The order is the list in
[FEATURES-VS-DMM.md](FEATURES-VS-DMM.md) from the top. Each version is run
once on the Windows test PC (portable copy, the new feature looked at) before
it goes to the `updates` branch.

**0.5.0: held mods switch on by themselves; Cancel in the launch dialog.**

- A mod that is added switched off because the game runs is marked
  (`InstalledMod.held`, saved with the library). `services/hold.rs` runs one
  watch while anything is held: every four seconds it looks for the game, and
  once it is gone `Manager::release_held` switches the held mods on in the
  active profile, the change is applied like any other, and the UI gets the
  library and a message. The watch is started after a held install, at start
  (mods held in an earlier run) and after a settings change. Switching a mod
  by hand (also "enable all", a bulk change, picking a hero's skin) clears
  its mark. Setting `releaseHeldMods`, on by default.
- `launch_game` looks at a cancel flag before `gameinfo`, `apply` and `steam`
  and stops with the code `cancelled`; `cancel_launch` sets the flag. After
  Steam was asked the interface only stops waiting and says that the game
  may still open (DMM's cancel does the same: "Once Steam has the launch
  request the game may still start; this only stops waiting for it").
- Already in the code but not shown yet, for the versions that add them:
  closing the game (`stop_game`), switching and removing several mods at once,
  reinstalling a mod, a setting that leaves new mods switched off.

**0.6.0: favorites.** A favorite is a copy of the mod's list entry (name,
author, one picture, counts, categories) with the time it was saved, kept by
the interface in the small JSON store `favorites` (now one of the five
allowed names; 1000 entries at most, well under the store's 1 MB limit).
Keeping a copy means the favorites view needs no request and still shows a
mod that GameBanana no longer lists; whenever the store shows a saved mod
again, the copy is refreshed. `storeFilters.favorites` switches the store to
that list; search, category and order are applied to it in the page
(`favoritesPage`), with the same meaning as for the live list.

**0.7.0: works in progress and maps.** GameBanana's third section for
Deadlock is `Wip` (checked live on 17 December 2026: `Wip/Index` takes the
same sort, category and name filters; 120 entries; categories Audio, Maps,
Other/Misc, Skins; every entry carries `_sDevelopmentState` and
`_iCompletionPercentage`). It is now a model next to `Mod` and `Sound`
(`gamebanana::MODELS`). Two differences are handled: the profile page of a
work in progress has no file list, so `commands/gamebanana.rs::details` reads
the files with a second request (most have none, and the list's `_bHasFiles`
is true regardless); and that request must not ask for `_sVersion`, which is
an error for this section. Maps are not a section on GameBanana but the
"Maps" category of mods (56 entries), so the Maps tab is the Mods section
narrowed to the category of that name; the setting `storeMapsTab` (off by
default) shows the tab.

**0.8.0: leaving out categories and heroes, outdated mods, dates.**
GameBanana's list has no filter for any of this (`Mod/ListFilterConfig`,
17 December 2026: name, one category, submitter, featured, release type,
content ratings; several categories, a negated category and date filters are
answered with 400). DMM filters a catalogue it keeps locally; DCMM has none,
so `lib/storeFilter.ts` decides per mod (`keeps`) and `Browse.tsx::scanList`
reads the list in pages of 50 until 24 more matches are found, six pages
were read, or the list ends; "Load more" continues. Earlier pages come from
the HTTP cache when the scan starts over. With "Newest" and an "added since"
filter the scan stops at the first older mod. "Outdated" is DMM's rule (not
updated since the game's last big update, 16 October 2026) with the day as a
setting (`outdatedBefore`), because a built-in day goes stale.

**0.9.0: more sort orders.** `Mod/ListFilterConfig` (17 December 2026) names
twelve orders; the store offered six. Added: oldest, name in both directions,
most commented, latest comment (`Sort` in `gamebanana.rs`; the test
`every_sort_order_names_one_of_gamebananas` pins each to its `Generic_` name).
"New and updated" and "Latest updated" are left out because they list almost
the same as "Recently active" and "Last Updated". A rating order does not
exist on GameBanana, and list records carry no download count, so neither is
shown. Cards show the comment count (`_nPostCount`) only with a comment order,
to keep the other cards as they were. When no name contains a search text and
full-text results stand in, only "Most commented" has a counterpart there
(popularity); the other new orders leave those results in GameBanana's order.

**0.10.0: list view, continuous scrolling, a default order.** DMM has a
grid/list switch in the store's search bar and two settings, "default sort"
and "mods store pagination" (read from its source: `get-mods-data.tsx`,
`settings-search.ts`, `slices/mods.ts`). In DCMM the list view is the same
card laid out as a row by CSS (`.mod-grid.as-list`), so both views share
every behaviour; the choice is a UI preference (`store-view`). Continuous
scrolling (`storeScrolling`, off by default so nothing changes unasked)
reads the list from page 1 through the current page (`readThrough`; earlier
pages come from the list cache), drops a mod that turns up on two pages,
and an invisible mark 420 px before the end asks for the next page when it
scrolls into view. With the Filters panel on, the mark presses "Load more"
only while each step still adds something, so filters that match rarely do
not read the whole list unasked. The default order (`storeDefaultSort`) is
what Reset returns to; the store's remembered order is written down only
when it differs from the default, so changing the default shows in the
store at once and after a restart.

**0.11.0: the mod page.** Everything comes from GameBanana's own API
(checked live on 17 December 2026 for mods, sounds and works in progress):
the profile page carries `_aEmbeddedMedia` (video links), `_aRequirements`
(pairs of a name and a link), `_aSubmitter._aDonationMethods`,
`_aLicenseChecklist` (yes / ask / no) and `_nUpdatesCount`;
`<Model>/<id>/Updates` lists the author's update notes and
`<Model>/<id>/Posts` the comments, always 15 to a page. The core keeps a
link only when it is `https` (`parse_details`, test
`the_mod_page_extras_are_read_and_only_https_links_are_kept`), and a
requirement is checked against the profile only when its link is a
GameBanana mod, sound or work in progress (`parse_item_url`); anything else
is linked, not judged. Changelog and comments are requested when their tab
is first opened, so opening a mod's page costs no more requests than
before. Their HTML goes through the same sanitiser as the description; the
interface check plants a script in a comment and asserts that it is gone.
Videos are not embedded: an embedded player would load third-party pages
inside the app, so the button opens the browser. Requirements are not
installed automatically, because a file still has to be chosen.

**0.12.0: notices on a mod.** `lib/notices.ts::modNotices` builds them from
what GameBanana already sends: `_bIsObsolete` (in list records and on the
profile page), `_bIsWithheld`, and the update time against the "outdated"
day from 0.8.0. "Updated recently" means a change within 7 days that came
at least a day after the upload, so a new mod is not called updated. Cards
carry only the two that warn (obsolete, outdated); the page lists all, the
most serious first. DMM's "stale" notice counts reports sent to its own
server, which DCMM has no equivalent for. Also in 0.12.0: a licence text
longer than 400 characters (some authors paste a whole licence) is folded
away under the author's terms; seen with a real mod on the Windows test
copy of 0.11.0.

**0.13.0: author pages.** GameBanana's list filters by submitter
(`_aFilters[Generic_Submitter]=<member id>`, checked live on 16 and 17
December 2026) and `Member/<id>/ProfilePage` carries name, picture, join
date, subscriber count, core statistics and donation methods. So an author's
page is the store with one more filter (`ListQuery.author_id`,
`StoreFilters.author`) and a header (`AuthorHeader.tsx`) on top; tabs,
search, order, the Filters panel and favorites need nothing extra. The
full-text fallback of the name search is switched off there, because that
search knows no author. Submission counts in the header are for all of
GameBanana (the header says so); the count for Deadlock is the size of the
list. DMM's verified-author badge and Commission button belong to DMM's own
service and are not copied.

**0.14.0: collections.** GameBanana's API has them (checked live on 17
December 2026): `Collection/Index` with the game filter, a name filter and
ten orders (no views or downloads), `Collection/<id>/ProfilePage`, and
`Collection/<id>/Items`, always 15 to a page. About 1,550 collections
exist for Deadlock, most of them small, and the API cannot filter by size:
with a size filter DCMM reads the list 50 at a time and drops the small
ones, as the store's Filters panel does. A collection can hold requests,
tutorials and items for other games; only mods, sounds and works in
progress for Deadlock are listed and the rest is counted
(`parse_collection_items`). The bulk download (`downloadCollection`) asks
for each mod's files one after the other and queues a mod only when it has
exactly one file; a mod with several files, a mature mod while NSFW is not
set to "show", a removed one and a RAR without RAR support are left for
their own page and listed afterwards. Nothing is switched on differently
from a single download: the same queue and the same hold-while-the-game-runs
rule apply.

**0.15.0: top mod of the week, trending and featured rows.** DMM's "mod of
the week" and trending rows are chosen on its server. GameBanana has its own
(checked live on 17 December 2026): `Game/20948/TopSubs` lists three top
submissions each for today, the week, the month and longer periods, and
`_aFilters[Generic_WasFeatured]=true` narrows a list to what GameBanana's
staff featured (about 1,000 mods). The dashboard's banner now starts with
the week's first top mod and the start of its description; a "Trending on
GameBanana" row shows today's, the week's and the month's entries, each
once; a "Featured by GameBanana" row shows the newest featured mods, and
its "See all" opens the store with the new featured filter. Top-list
records have no dates, so their cards show none. Announcements are not
built: they are news from DMM's own team, and ZZ decided to skip them.

**0.16.0: download counts on cards.** DMM gets download counts from its
own catalogue server. GameBanana's list records have none, but
`<Model>/Multi?_csvRowIds=<ids>&_csvProperties=_idRow,_nDownloadCount`
answers for up to 50 submissions at once (checked live on 17 December 2026
for mods, sounds and works in progress; one id that no longer exists makes
GameBanana refuse the whole list, so a refused list is halved and asked
again, `gb_download_counts`). Each card asks for its own count
(`wantCount`); the asks of 120 ms are gathered into one request per section,
so a page of 24 costs one request. Counts are kept for a day in the UI
store `counts` (at most 4,000 mods) and a mod without an answer is
remembered as unknown, so it is not asked for again on every page. ZZ chose
this form over a full local copy of GameBanana's list. Also in 0.16.0: the
banner's picture of the week's top mod was the small one from the top list,
blown up (seen on the Windows test copy of 0.15.0); the banner now asks for
that mod's own pictures.

**0.17.0: the store's scroll position.** The page element is remounted for
every page of the app, so the store always opened at its top. `Browse`
now remembers the last scroll position together with a key of the list it
belonged to (section, order, category, search, page, author, filters) and
puts it back after the cards are laid out; a different list opens at its
top. With this the last item of DMM's store rows that needs no server is
there; what remains in section 1 is marked **S** or was decided against
(announcements).

**0.18.0: "Show only them" and NSFW only.** DMM's filter panel has a mode,
Include or Exclude, for the categories and heroes ticked in it (read from its
interface text, `filters.mode`). DCMM's `Narrowing` now keeps the ticks as
`categories` and `heroes` with a `mode`; the names saved by 0.8.0 to 0.17.0
(`hideCategories`, `hideHeroes`) are read as "exclude". A mod passes "Show
only them" when its top-level category or its hero is ticked, so a category
and a hero from another category add up instead of excluding each other.
GameBanana's list filters by one category only, so `includedCategory` finds
the one category that holds every tick: one category, one hero (its own
sub-category), several heroes (Skins), or Skins with heroes (Skins). When
that category holds nothing else and no other filter is on, the store asks
GameBanana for it and keeps its page numbers; otherwise it reads the list
page by page as before, starting from that category when there is one.
Ticks for categories a tab does not have are not applied there
(`effectiveNarrowing`): with "Show only them" they would otherwise empty the
tab. "NSFW only" is applied by DCMM too, because GameBanana's content-rating
filter takes one rating at a time (checked live, 17 December 2026); ticking
it while NSFW is hidden also switches the store's NSFW button to visible.

**0.19.0: videos in the gallery; Reply on GameBanana; comments off.** DMM
plays YouTube and Vimeo videos in its gallery, click to play (read from its
`video-embed.tsx`: the player loads only after a click, from
youtube-nocookie.com or player.vimeo.com). DCMM does the same:
`parse_video` in the core accepts only the link shapes of the two sites and
ids of the exact form each uses (YouTube: 11 letters, digits, `-`, `_`;
Vimeo: digits, and an alphanumeric key), because the id goes into the
player's address (test `video_links_are_recognised_strictly`). The
gallery's player is an iframe with `sandbox="allow-scripts
allow-same-origin allow-presentation"`, so it can play and go full screen
but cannot open windows or navigate DCMM; the window's content security
policy now allows exactly those two players as frames (`frame-src`) and
nothing else. "Open on YouTube/Vimeo" goes through the system browser
instead of the player's own popups. Of 50 popular Deadlock mods (checked
17 December 2026) 29 links were YouTube watch links and one was Vimeo.
GameBanana gives each comment a page of its own (`https://gamebanana.com/
posts/<id>`, its `_sProfileUrl`), which "Reply on GameBanana" opens. A mod
whose author hides comments has `_sCommentsMode: "hidden"` and GameBanana
answers its comment list with an error (`COMMENT_MODE_HIDDEN`), which the
Comments tab showed as "could not be loaded"; it now says the comments are
turned off and asks for nothing. The interface checks answer YouTube's and
Vimeo's addresses themselves (`openApp` in `tests/ui/lib.mjs`), so they never
reach the internet.

**0.20.0: the dashboard's latest mods, Random hero and See all.** DMM's
dashboard has a "Latest mods" card (the five newest), a "Random" button in
Browse by Hero, and "See all" on each row that opens the store with that
row's filters (read from its dashboard components and interface text).
DCMM's "See all" of a "Popular in ..." row opened the store as it was; it
now opens it as the store starts, plus the row's category and "Most liked"
(`browseStore`, which "Featured by GameBanana" uses too). The Latest mods
card asks GameBanana for the eight newest mods and shows five, so that
mature mods left out while NSFW is hidden do not shorten it; its "See all"
is the store, newest first.

**0.21.0: What's new.** Asked for directly ("a popup announcement that
says what has changed, updated or added"); DMM has the same idea, a dialog
after an update that also lists skipped versions, plus a menu entry (read
from its `whats-new-dialog.tsx` and `whats-new-versions.ts`; nothing of it
is used). DCMM's notes live in `src/lib/changelog.json`, newest first, one
entry per version with added, changed and fixed lines in DCMM's own words;
every release adds its entry, and an interface check fails when the newest
entry is not the version in `package.json`. `planWhatsNew` decides at start:
when the start finished an update, the notes since the version before it
are shown; otherwise the newest version whose notes were seen (interface
preference `whats-new-seen`) counts, which covers a newer version installed
by hand; a first run, or no known earlier version, shows nothing and
records the running version. The update counts first because another copy
of DCMM that uses the same storage (any copy that is not portable) may
already have marked the version as seen; a portable copy keeps its own
storage in `dcmm-data`. Closing the window in any way marks it seen;
an older copy never lowers the mark. Settings > Application > What's new
lists every version. The browser preview now runs as the version in
`package.json` (Vite `define`), so the update checks use real numbers.
Also: a download count asked for while an earlier request for it was still
on its way was asked for again; such counts now wait for that answer.

**0.22.0: pause and resume.** First item of the Downloads group. DMM
pauses by stopping a transfer and keeping a part file with the server's
validators, continues with a Range request whose answer it checks, and
compares GameBanana's MD5 checksum when a file is complete (read from its
`download_manager`; nothing of it is used). DCMM keeps a download's bytes in
`downloads/parts/<file id>.part` with a record of the size, ETag and
Last-Modified the server gave (`dcmm_core::resume::PartRecord`). Resume sends
`Range: bytes=<part size>-` with `If-Range` (a strong ETag, else the date)
and `Accept-Encoding: identity`; `resume::judge` accepts the answer only when
it is a 206 whose `Content-Range` starts at the part's end, runs to the last
byte, has the recorded total and matches its length. A 200 (the server
ignores ranges, or the file changed) replaces the part; a 416 at the
recorded size means the part is complete; any other 206 drops the part and
fetches the file whole, once. A part that could be checked neither by
`If-Range` nor by a checksum is not continued. A connection that breaks
mid-way keeps its part, so Retry continues it too, as do 408, 429 and 5xx
answers; other errors, a size beyond the file's and a checksum mismatch drop
it. The MD5 comes with the request (`DownloadRequest.md5`, also kept on an
update record). Downloads that have not arrived are written to
`downloads/queue.json` at every change of state and listed as paused at the
next start, those that were running with a note; the start no longer
empties `downloads/` but removes only what no listed download needs. Pausing
a running download sets a flag that the transfer reads after writing each
chunk, so what arrived stays on disk; a paused download frees its slot.
Installing a file that is paused (Install on a card or the mod's page)
resumes it. Tested in the shell against a local HTTP server that honours or
ignores ranges, sends a wrong range, changes the file, cuts the connection
and stops at an exact byte so a pause lands there on any machine (10 tests);
the rules in `resume.rs` have 5 tests of their own.

**0.23.0: choosing files and VPKs.** DMM opens one dialog to pick several
of a mod's GameBanana files for download and another, after a download, to
pick which VPKs of an archive to install (read from its
`multi-file-download-dialog.tsx` and `file-selector-dialog.tsx`; nothing of
them is used). DCMM's mod page shows tick boxes when at least two of its files
can be downloaded (not installed, not on their way, readable) and queues the
ticked ones with "Download selected". DCMM kept one library entry per
GameBanana file until 0.49.0 (see there), so when two files of one mod end up in the library the new
entry is called "Mod (label)", the label being the author's short file
description or the file name without GameBanana's appended code
(`fileLabel`). After a new mod is installed, the interface queues it in
`filePicks`; a mod with one VPK is let go silently, one with several opens
"Choose which files to use" with the installed switches preselected (only
the first variant on). DMM installs only the picked VPKs; DCMM keeps them all
in storage and applies the choice with `Manager::set_units` in one step
(one save, one apply), so the library's per-file switches can change it
later without downloading again. "Keep as it is" and closing leave the mod
as installed.

**0.24.0: Recently downloaded.** Asked for directly ("organize the mods
into recently downloaded"); not a DMM feature. The Mods Library has an Order
choice next to the kind filter: Load order (as before) or Recently
downloaded, which lists the same mods by `updatedAt` (set at every install
and update; `installedAt` breaks ties), newest first, and shows "downloaded 3
hours ago" ("added" for a mod from a file) on every row and card. It only
changes how the list is shown: positions in the load order stay, and
dragging and the move buttons are off until Load order is chosen again. The
choice is an interface preference (`library-order`).

**0.25.0: Mod health, and the fix for old copies of the game's text.**
Asked for directly ("DMM had some kind of fix for older mods ... find out
how they do it"). What DMM does, from its own documentation: the check runs
on the user's computer with rules shipped in the app; it runs again after a
game update (DMM reads the build from `steam.inf`), when mods change and
when the rules change. Mods get a status (works, fixable, partly fixable, fixed, original
files, needs an update by its author, not covered), a "Fix N mods" banner,
a question at launch and a setting to fix automatically after game updates.
Fixes go into a separate VPK placed before the addons, with a record of
what was fixed; the mod files are never touched, and "Use original files"
turns a fix off. Its repairs cover outdated copies of the game's text files
and VData tables, the attachment points of hero models that the "Paint the
Town" update of 16 October 2026 moved (camera and aim of skins made before
it), the footstep sound class renamed in that update, and more skeleton and
animation fixes. DCMM 0.25.0 has the check, the statuses, the banner, the
question, the setting and the first repair: text.

A mod that changes text ships a whole copy of a file such as
`resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt`
(Valve KeyValues, "lang" > "Tokens"). In the game the copy replaces the file
whole, so every line Valve added since is missing. On the PC the game keeps
these files loose in `game/citadel/resource/localization` (11 groups; the
largest, `citadel_generated_vo_english.txt`, is 5.8 MB with 78,437 lines).
`langfile` reads them (UTF-8 with or without a byte order mark, UTF-16, `//`
comments), and a no-change merge of each of the game's ten English files gives
back the same bytes. The check (`health::Checker`) compares, for every mod,
each text file in its switched-on VPKs (found through the mod's file index)
with the game's current file: lines the game has and the copy lacks (keys
without regard to case, as the game reads them) make the mod outdated. It
keeps what it parsed and reads a file again only when its size or time
changes, so a game update is noticed without reading `steam.inf`, and a
check after the first one costs a few file times.

The fix is `merge(game, [winning copy])`: the game's current file with the
mod's values put in place of the game's, and lines only the mod has added
before the Tokens block's closing brace. Without the old game file DCMM
cannot tell a line the mod changed from one it copied unchanged, so a copied
line keeps its old wording, exactly as when the mod's file is used as it
is; only missing lines come back. Only the copy that wins in the game is
fixed: when two switched-on mods ship the same file, the one earlier in the
load order wins as before, and a winner set to "original files" keeps the
fix out of that file even if a later mod is set to be fixed. The fixed files
go into `fixes/dcmm_fixes.vpk` in the data folder, deployed as the first unit
(`pak01`, ahead of every mod; a VPK placed there by hand keeps its number and
still wins). `fixes.json` keeps the choices ("ask" is not stored) and a key
of what the VPK holds (rules version, files, mods, and the sizes and times
of the VPKs and game files involved): deploying with an unchanged key writes
nothing, a changed key builds the VPK again, and the status shows changes
pending until then. With nothing left to fix the VPK is removed. A launch
with mods always deploys, so the game never starts with a fix that is older
than its own files. Choices are by mod id and go when the mod is removed.

**0.26.0: old skins.** The second part of DMM's fix, for hero models
(`models/heroes*/*.vmdl_c`). A compiled model is a Source 2 resource: a
header, a block table and blocks, most of them binary KeyValues3 (KV3).
`resource` reads and writes the container (blocks are placed on 16-byte
boundaries as the compiler places them; every block but the changed one is
copied byte for byte). `kv3` reads versions 4 and 5: values in four lanes by
size, a string table, a stream of type bytes and, in version 5, a second
buffer with the main lanes and object sizes; LZ4 and Zstandard come from
pure Rust crates (`lz4_flex`, `ruzstd`), so the Windows build needs no C
compiler. Decoding insists that every byte of every lane and of the type
stream is read; on the game's own Haze, Chrono and Nano models every KV3
block without binary blobs (DATA, MDAT, CTRL, RED2, ASEQ, AGRP: 17 to 32 per
model) decodes, is written again and decodes to the same values. Blocks
with binary blobs (ANIM, PHYS, DSTF) are refused, which costs nothing: no
repair touches them.

Footsteps: a model's metadata text (`m_modelInfo.m_keyValueText`, a KV3
text document kept as one string of the DATA block) binds its animation
sounds in `TaggedSoundSettings_t`; models compiled before the update call
the block `CitadelTaggedSoundSettings_t`, which the game no longer reads.
`modelfix` renames it when the current name is absent, the old one appears
once with exactly that spelling and its block holds only a list of
`resource:"scripts/tagged_sounds/*.vdata"` tables (or empty slots); a
multi-line string or a header anywhere but at the start makes the scanner
decline. The new name is padded with seven spaces (allowed before `=`), so
the string keeps its length, the KV3 block keeps its exact layout (only the
string's bytes change), and the block is compressed again with LZ4 as
before. The renamed text is read back before use. The fixed model goes into
the fixes VPK like a fixed text file: only the model that wins in the game,
only when its mod is set to be fixed. Checked on a copy of the game's Haze
model with the block given its old name, and in a manager test with a small
model built by a test-only KV3 writer.

Camera and aim: the update moved the camera and aim attachment points on
the `root_motion` bone into a frame turned by 120 degrees. In the current
hero models (Haze, Chrono and Nano checked) `standing_pivot` and
`crouching_pivot` have no rotation; a mesh whose pivot is turned more than
60 degrees from that is in the old frame, and the mod is reported as
"Needs update" (out of date, nothing DCMM can fix). Converting the points
(DMM applies the inverse of the known old basis rotation to the mod's own
offsets and rotations) waits for a real old skin to check the rotation
against. The banner and the question before a launch count only mods with
something DCMM can fix.

**0.27.0: old camera and aim points converted.** With a real skin made
before the update ("Tec-9 bobbyakimbo Haze Refreshed", uploaded in August
2026, downloaded with ZZ's permission into the PC test copy) the old frame
could be measured instead of guessed. Its `standing_pivot` and
`crouching_pivot` carry the rotation (-0.5, -0.5, -0.5, 0.5) (120 degrees
about the diagonal), and every attachment on `root_motion` is the current
Haze model's turned by it: offsets (x, y, z) are stored as (y, z, x).
Applying the inverse rotation (0.5, 0.5, 0.5, 0.5) to the skin's offsets
(rotating the vector) and rotations (multiplying in front) gives the
current game's values for all 17 such attachments, to 0.00003. The
conversion therefore changes the mod's own numbers rather than copying the
game's, which keeps a skin's custom camera positioning.

A mesh is converted only when its pivots are within 30 degrees of the old
rotation; pivots near no rotation mean it is current, pivots in neither or
both frames leave it alone, and a mesh without pivots is left as authored.
Attachments blended over several bones are not touched. The numbers are
packed 32-bit floats in KV3's auxiliary lane (typed arrays of
`ARRAY_TYPE_AUXILIARY_BUFFER` elements), so `kv3` now records where each
32-bit float lies (`Value::F32`) and `Block::set_f32` changes it in place;
the layout and the type stream stay the same, and the mesh is read back
before use (its pivots must then be current). A model whose numbers are not
all stored that way is reported as "Needs update". `RULES_VERSION` went to
2, so fixes built by 0.26.0 are built again. An older skin from December
2024 (KV3 version 4) shows neither problem: it predates both the footstep
block and the pivots, which is DMM's territory of deeper repairs.

**0.27.0 in the running game (19 December 2026).** With ZZ's permission,
Deadlock was started once from the 0.27.0 test copy on the PC, main menu
only, with two mods switched on: a homemade copy of the hero names file
without the Infernus and Lady Geist lines and with Haze renamed "DCMM TEST
HAZE", and the Tec-9 Haze skin from August 2026 (old footstep block and old
camera points), both set to Fix. The fixes VPK went in as `pak01` ahead of
both. The game loaded to the main menu without an error model or a crash.
The Builds page (B) read "Default DCMM TEST HAZE Build" for Haze (the mod's
own value, kept by the merge) and "Default Infernus Build" for Infernus,
whose lines the mod lacks: the game read DCMM's merged file. The hero shown
in the menu was switched to Haze, which showed the skin's two Tec-9s and a
normal third-person camera, then back to Bebop, as it was. Footstep sounds
could not be heard from here and no match was played, so the in-match camera
and aim are not seen. The launch dialog gave up waiting after two minutes
("Deadlock has not appeared"), although the game came up a little later:
Steam took longer than that to start it on this PC. Afterwards the test mods
were removed and Load mods was switched off; `addons` is gone and
`gameinfo.gi` lists the stock search paths.

**0.28.0: faster downloads in parts, and other servers when one fails.**
What DMM does, from its changelog and settings text: an opt-in "faster
downloads" that fetches large files in four parts at once from the same
server, with an ordinary download when the server cannot, and a download that
moves to another GameBanana file server when one fails, stalls or lacks the
file (DMM dropped its server picker in 2.2.0). What GameBanana does, checked in
ZZ's Chrome on 19 December 2026: `gamebanana.com/dl/<file id>` redirects to
`files.gamebanana.com/<section>/<stored name>`, which redirects to one of the
file servers (`filecache43.gamebanana.com` that time). `apiv11/Util/Fileservers`
lists 21 servers (`filecache20` to `filecache54`; 18 "up", 3 "terminated")
with their traffic in the last hour. One file had the same size and
Last-Modified on four servers, and a server answered `Range: bytes=0-0` with
206.

`dcmm_core::fileservers` reads that list (servers that are up, the most
active first; names that are not plain host labels are dropped) and builds a
file's address on a server: `https://<server>.gamebanana.com/<mods|sounds|
wips>/<stored name>`. The transfer (`transfer.rs`, split off `downloads.rs`)
starts with the standard link as before. A server that cannot be reached,
answers with an error, sends nothing for 20 seconds (`Transfer::stall`; a
waiting connection looks at the pause and cancel buttons every 200 ms) or
ends the connection early is left for the next address, which continues from
the last byte on disk with `Range` and `If-Range` as a resume does. The list
is read only when the first server fails (cached for an hour) and leaves out
the hosts that failed; four servers are tried in one go, then the download
fails with its bytes kept. An error from gamebanana.com itself (404, 403:
the file is withdrawn) ends the download instead: a withdrawn file is not
fetched from a cache. Every file is still compared with GameBanana's MD5, so
bytes from two servers cannot go unnoticed.

Pieces: with the setting on and a file of at least two pieces' worth
(`MIN_PIECE` = 4 MiB, so from 8 MB; four pieces from 16 MB), the first request
asks only for the first piece. A 206 with the expected range gives the real
size; the rest is split behind it (`resume::split_after`) and asked for from
the server that sent the first piece, all at once, each into
`<file id>.part.<n>`. The record (`PartRecord.pieces`, `.source`) keeps the
plan, so a pause or a restart continues each piece where it stopped (the
restore counts what the piece files hold). Each piece moves to other servers
on its own. A 200 to the first request, or an odd range, gives an ordinary
download; a 200 to a later piece (the file changed, `If-Range` failed)
throws the pieces away and fetches the file whole. Complete pieces are joined
into the part, which is then checked as before. A download goes on the way it
began even if the setting changes meanwhile. The Downloads page shows "4
parts from <server>" and, after a move, why and where to.

Tested in the shell against servers on this machine that fail, go quiet,
lack the file, ignore ranges, honour only a first range, or hold an answer
at an exact byte so a pause lands there: 21 transfer tests (13 new: other
servers, four pieces, pausing and continuing pieces, a quiet piece moving to
another server, a piece answered whole, cancel), plus tests of the list, the
addresses, the split and the range rules in `dcmm-core`. Not yet seen
against GameBanana's real servers failing.

**0.29.0: notices on running downloads.** What DMM shows, from its
interface text: that GameBanana is sending a file slowly (busy servers or a
speed limit on their side; the download goes on and can be paused), that it
is waiting for the server (nothing for a few seconds; it reconnects by itself
and continues), that GameBanana is limiting downloads (wait, then Retry, with
the wait when GameBanana gives one) and that the server stopped responding
after several reconnects. DCMM's transfer now reports, with every update,
how long the server has sent nothing (`Progress::quiet`; a waiting connection
reports every 200 ms, so the speed also drops to zero instead of keeping its
last value) and whether the download is slow (`SlowWatch`: under 150 KB/s
over the last ten seconds, and slow until it is over 300 KB/s, so the notice
does not flicker; a download in parts is measured as a whole). The Downloads
page shows the silence from 5 seconds on, naming the server and saying that
DCMM goes on from another server after 20, and otherwise the slowness with
the speed. The wording does not blame GameBanana alone: a slow connection
looks the same from here. Paused, failed and finished downloads show
neither.

HTTP 429 from any GameBanana server, and 503 with `Retry-After` from
gamebanana.com itself, now stop the download with its bytes kept: going to
another file server around a limit GameBanana set would not be fair to it.
The message gives the wait from `Retry-After` in minutes (seconds only; a
date there is not read), or says to wait a few minutes. In 0.28.0 a 429 was
treated as a failing server. When no server is left, the message says how
many were tried. Tested with a server that answers 429 with Retry-After (no
other server is asked), one that holds an answer for three seconds (the
silence is reported, nothing moves) and the slowness rule on made-up
timings; two interface checks show the notices.

**0.30.0: new mods can stay off.** DMM leaves a downloaded mod switched
off until it is enabled, with library views All, Downloaded and Installed.
DCMM has switched new mods on since 0.1 and had a `enable_new_mods` setting
in its settings file since 0.5.0 (honoured by downloads and local files),
but no switch for it. Settings > Mods now shows it as "Switch new mods on",
on by default so nothing changes for those who do not touch it. Off, every
new mod is added switched off in the active profile (an update keeps the
mod's state, as before), the download's row says so with where to switch it
on, and adding local files says "Added ... switched off". "Switch held mods
on when Deadlock closes" is greyed out then: with nothing switched on there
is nothing to hold back. DMM's Downloaded and Installed views are the
library's Disabled and Enabled filters.

**0.31.0: Manage files.** DMM's Manage Files dialog chooses which
variants and files a mod installs, says how many are selected, marks files
that are not on disk "needs download" (fetched from their archives on
Apply), and disables the mod when nothing is left selected. DCMM keeps every
VPK of an archive (0.23.0) and made each GameBanana file a library entry of
its own (until 0.49.0), so the same choices sit on the library mod's page under "Manage
files": the VPKs of this download with their switches and "N of M switched
on", and, for a GameBanana mod, the submission's other files (from the same
details request the store's mod page makes), each marked In your library
(Show opens that entry), on its way (Resume for a paused one) or needs
download, with Download queueing it as its own entry named after its file,
as "Download selected" does. Archived files are listed on request. Switching
off the last VPK that is on switches the mod off in the active profile
instead of being refused, and the VPK stays chosen for next time; the
backend's rule that one VPK stays selected is unchanged. Two interface
checks.

**0.32.0: the hero conflict question.** DMM, with "Hero Conflict
Warning" on, asks when another mod for the same hero is enabled: swap mods,
keep both, or cancel. DCMM asks in `toggleMod`, which every switch for one
mod goes through (library rows and cards, store cards, the mod's page), when
the mod is a skin with a hero and another skin for that hero (same
`heroKey`, which leaves out "The", case and punctuation) is on in the active
profile. Swap uses the Hero Skins page's own call (`select_hero_skin`), which
switches the hero's other skins off and this one on in one change; Keep both
switches it on as before; Cancel changes nothing. Switching on many mods at
once (Enable all, a collection, a profile) does not ask, nor does a new mod
that "Switch new mods on" switches on as it arrives (with that setting off,
as in DMM, the question comes when it is switched on), nor the Hero Skins
page, which always swaps. The setting
(`hero_conflict_warning`, on by default) is in Settings > Mods. One
interface check goes through Cancel, Keep both, Swap and the setting.

**0.33.0: the order of VPKs inside a mod.** DMM's load order dialog also
orders the VPKs inside one mod (author order by default). In DCMM a mod's
VPKs are deployed in the order of its `units`, one slot each, so the first
one gets the lower `pakNN` and wins in the game. `Manager::move_unit` moves
one VPK, saves the library and moves the mod's file index entry along (the
index lists the VPKs in the same order; when it is not loaded it is deleted
and rebuilt from the VPKs on next use). Manage files has up and down buttons
for each VPK and says which one wins.

Moving VPKs found a gap in how deployments are matched: a slot was known by
mod, VPK position, size and time. Two VPKs of one archive can have the same
size and, where archives keep coarse file times, the same time, so after a
swap the deployment would have left both slots as they were. A deployed
unit now also records the name of its file in the mod's storage folder
(`DeployedUnit::src_file`); manifests written before 0.33.0 have none, so
their units are placed once more on the first apply after the update
(instant with hard links). Tested: two look-alike VPKs that trade places,
an old manifest, and a manager scenario that moves a VPK and checks the
slots, the file list and a reopened library; one interface check.

**0.34.0: selecting several mods.** DMM's library has a selection mode
whose bar acts on the chosen mods. In DCMM **Select** in the library's
toolbar turns it on: each row (in place of its drag handle) and each card
(on its picture) gets a tick box, and a click on the mod itself selects it
instead of opening its page. Shift-click selects every mod shown between
the last one clicked and this one, following the order on screen (load
order or newest download). The bar counts the selection and offers Select
all (everything shown, so a search narrows it) or Clear selection, then
Enable (n) and Disable (n) for the selected mods that are off or on,
Update (n) for those with an update, and Remove (n), which asks first and
lists the mods. Esc (when no dialog is open), Done, the X or leaving the
page ends selection mode; dragging is paused while it is on, and removed
mods leave the selection. The backend calls already existed
(`set_mods_enabled_many`, `remove_mods`); `update_mods` now also takes a
list of ids.

Enabling a selection could switch on two skins for one hero without the
question 0.32.0 asks for a single switch, so it asks once before: which
heroes would have more than one skin on, with Enable or Cancel (no Swap: it
is unclear which of the new ones should win). The same setting turns it
off. Tested: which mods an update goes to (a shell test), two interface
checks (a Shift range, a click selecting, Disable and Enable, the hero
question and its Cancel, Select all, Clear, Esc, Remove with Cancel and
then for real, a card selected and its update downloaded).

**0.35.0: copying the mod list.** DMM can copy the library as text, enabled
mods only or all of them, and its selection bar copies the selected mods.
DCMM has the same three ways in: Copy enabled mods and Copy all mods below
the library, and Copy (n) in the selection bar. `modListText` writes one
line per mod in load order: the name, "(disabled)" for a mod that is off
where the list holds both, and the GameBanana page, or "(local file)" for a
mod added from a file (it has no page). The clipboard is written by
`copyText`, which falls back to a hidden text area where the webview
refuses the clipboard API. Tested by an interface check that reads back
what the page put on the clipboard: both library lists and a selection.

**0.36.0: reviewing unrecognized files.** DMM warns about VPKs in the
addons folder that it does not know and lets them be reviewed, shown in the
folder and deleted one by one or all together; its Analyze matches them
against DMM's own database, which DCMM does not have. DCMM listed such
files (deploy's `unmanaged_files`: `pakNN_dir.vpk` names the manifest does
not own) with one Import button. Now `Manager::unmanaged_details` describes
each: its chunk files (`deploy::unmanaged_chunks`: `pakNN_000.vpk` and on
with the same number, minus any the manifest owns), size, time, and from
its directory the kind, hero and file count; a file that is not a VPK is
listed with the reason. `delete_unmanaged` deletes such files with their
chunks and refuses any other name before touching anything, and
`reveal_unmanaged` shows one selected in the file manager (only such files,
so the call cannot be used to show other paths). The notice is one
component on the Dashboard and in the library, with Review files, Add to
the library and Hide; hiding stores the list of names, so the notice comes
back when the files change. The review dialog lists the files with Show in
folder, Add to library (not for unreadable files), Delete (a question that
says it cannot be undone) and, for several, Add all and Delete all.
`import_unmanaged` uses the same chunk rule now. Tested: two core tests
(review with a chunked skin and a file that is no VPK, deleting with chunk
files and refusing other names; the chunk rule with the manifest) and two
interface checks.

**0.37.0: the Add local mod form.** DMM adds local files through a form:
files, folders or one archive, then name, category, cover and hero, with
several VPKs as one mod or as separate mods. In DCMM the form is a dialog
in the library. Choosing files or a folder first calls `preview_local_mod`:
an archive is only named (it is read when it is added, as before), while
VPKs and folders go through `archive::plan_vpk_parts`, which keeps the
order chosen, sorts a folder's VPKs with their paths inside it
(`Red/pak01_dir.vpk`), attaches chunk files to their `*_dir.vpk` (a chunk
chosen without it is refused), refuses an archive among other files and
gives a VPK whose name was already taken its folder's name in front. Each
VPK's directory is read for its kind, hero and file count; one that cannot
be read is shown and left out. `add_local_mod` then installs the archive,
or the parts as one mod (`Manager::install_parts`, through
`archive::copy_vpk_parts`, so the units keep the order shown and all start
switched on, unlike an archive's alternatives), or each part as a mod of
its own named after its file (a numbered `pakNN_dir.vpk` after its folder).
Name, category, hero, description and the cover go into the new mod; the
cover is made in the window (the picture is drawn into a canvas at 640
pixels at most and kept as a JPEG data URL, which the content policy
already allows, so no file path is involved). The service adds the mods
the way file imports are added: switched off while the game runs or when
Switch new mods on is off. Tested: two archive tests (planning with
folders, chunks and clashes, copying in another order; refusals), two
manager tests (preview, one mod in the order chosen with all units on and
the details, deploy order; separate mods with one failing, refusals, an
archive) and two interface checks.

**0.38.0: replacing a local mod's files.** DMM can swap the VPKs of an
installed mod for new ones (one new file per installed one, refused while
the game runs). DCMM uses its update path: `Manager::replace_local`
installs the new files with the mod as the one to replace, so the mod keeps
its id (and with it its place in every profile and its on/off state), its
name, hero, details and notes, a VPK of the same name keeps its own on/off
state, and the old folder goes to the mod backups when "Keep the previous
version when updating a mod" is on. The new files are given as "Add local
mod" takes them (`preview_local_mod` first, then an ordered list of parts or
one archive), so any number of VPKs works. Only mods added from files can
be changed this way: a GameBanana mod would no longer match the file DCMM
checks for updates. `replace_local_mod` is refused while Deadlock runs, as
the game holds the files. On the mod's page, Replace files lists the
current and the new files side by side, with the order to change, files
that cannot be read left out, and a line about the backup. Tested: a
manager test (details, order, state, backup, deploy with the new files,
GameBanana mods and bad requests refused, an archive) and an interface
check.

**0.39.0: the update dialog.** DMM's Update All shows a dialog of the
mods with updates, with the installed and the new version, the author's
changelog since the install, a way to skip an update and a backup note.
DCMM's Update all now opens such a dialog (on the Dashboard and in the
library). Each row shows the installed GameBanana file (name, version,
upload date) and the newer one (name, version, date, size); What's new
loads the author's update notes (`gb_updates`) and shows those posted after
the installed file was uploaded; a tick box leaves a mod out; the footer
says whether the old versions are kept. Update downloads the ticked mods
through `update_mods` with their ids (0.34.0). Skip calls `skip_update`,
which stores the skipped file's id on the mod (`skipped_update`) and clears
the update; `set_update`, the one place updates are recorded, does not
record that file again, while a newer file is offered as usual, and
installing anything into the mod ends the skip. Tested: a manager test
(skip, the same file found again and after a restart, a newer file,
installing) and an interface check; the two older checks that pressed
Update all go through the dialog now.

**0.40.0: Force update.** DMM's Force Update opens its update dialog for
one mod with all of the mod's files, so one can be installed in place of
the current file even when no update was found. DCMM puts this into the
list of the mod's other files (Manage files, 0.31.0): **Force update**
appears when no update is recorded but the newest current file of the mod
is not the one installed, and **Use instead** sits next to Download on
every other file. Both ask first, naming the file, its size and date, what
the mod keeps and whether a backup is kept, then queue the file as a
download that replaces the mod (`replaceModId`), the same path an update
takes; while such a download is on its way the buttons wait. "You have the
newest file of this mod" shows when nothing is newer. The preview's
in-place update now also records the downloaded file on the mod, as the
real backend does. Tested by an interface check (Force update, the newest
file installed, Use instead asked and cancelled).

**0.41.0: Reinstall.** DMM's Reinstall deletes a mod's files and downloads
them again, then puts the mod back as it was. DCMM has had the action in
its store since 0.5.0 without a button: it asks GameBanana for the mod's
files, takes the installed file (or, if GameBanana no longer has it, the
newest current one, which the question says), asks first, and downloads it
as a replacement of the mod (`replaceModId`), so the mod keeps its id,
place and on/off state and the old files go to the backups when that
setting is on. The button is in the footer of a GameBanana mod's page; a
mod added from a file has Replace files (0.38.0) instead. Tested by an
interface check.

**0.42.0: the right-click menu.** DMM's library has a context menu with
Share (copy the mod's link), Open Location in Game and Select. DCMM's menu
opens on right-click or the menu key on a row or card, at the pointer (or
at the mod for the key), kept inside the window. It holds Open, Enable or
Disable (through `toggleMod`, so the hero question still comes), Select
(selection mode with that mod ticked), Copy link (the GameBanana page; off
for a mod added from a file), Show in game folder, Open storage folder,
and Update, Reinstall and Remove where they apply. Show in game folder
calls `reveal_deployed`: `Manager::deployed_paths` reads the deploy
manifest for the mod's slots and the file manager shows the first
`pakNN_dir.vpk` selected; a mod that is switched off (or not applied yet)
is not in the game folder and says so. The menu is a `role="menu"` list:
the first item has the focus, the arrow keys move it, Esc, a click outside,
the mouse wheel or resizing close it (not any scroll: the page scrolls the
mod into view as the menu opens, which closed the menu at once in one run
of the interface checks). Tested: a manager test (the paths, a mod
switched off, an unknown mod) and an interface check.

**0.43.0: files missing.** DMM marks mods whose files were deleted outside
it. DCMM's start-up repair used to drop such a mod from the library and
its profiles without telling anyone. Now `repair` keeps it (an entry with
no VPK at all is still dropped) and `Manager::missing_files` lists the mods
whose VPK or chunk files are gone from their storage folder. Such a mod is
left out of `desired_units` (so applying never fails on it), out of the
conflict list and out of the health check, and the library state carries
the list (`missing`). The library marks the mods (a badge on rows, a flag
on cards), has a notice with Show them and a Files missing filter, and the
mod's page explains it with Download again (a reinstall, 0.41.0) for a
GameBanana mod or Replace files (0.38.0) for a mod added from files; an
install into the mod brings it back, and Remove takes it out everywhere.
Tested: the old repair test now expects the mod kept and marked, deployed
without it, and removable; a new test deletes one VPK, finds the mod left
out and brings it back by installing in place; an interface check covers
the marks, the filter, Download again and Replace files.

**0.44.0: export for other mod managers.** DMM and Grimoire move libraries
between each other with the Deadlock Mod Interchange format, an open,
documented format: a folder with `mod-interchange.json` and the VPKs under
`files/`. DCMM's `interchange` module has the document's types (written
from the published description; unknown fields are ignored on reading, as
the format asks) and `interchange::export`, which makes a new
`deadlock-mods-export-<time>` folder and writes:
- every mod once, in the active profile's order (then mods it does not
  hold), with its on/off state there, name, author, category, hero,
  description, NSFW flag, a web thumbnail (a cover made in DCMM is a data
  URL and stays out), the GameBanana link and origin (submission type and
  id, file id and name) or a local origin with DCMM's id;
- the key `gamebanana:mod:<id>` or `gamebanana:sound:<id>`, or
  `local:<DCMM id>` for a mod added from files and for a second library
  entry made from the same submission (keys must be unique);
- every VPK, copied with its SHA-256 and size under `files/<index>-<slug>/`
  (a folder per VPK when a mod has several, since variants often share the
  name `pak01_dir.vpk`), chunk files named after their directory file, and
  VPKs that are switched off marked `selected: false`;
- DCMM's mod id under `extensions["deadlock-custom-mod-manager"]` (since
  0.45.0 with the names of its VPKs, `labels`);
- if chosen, every profile (keyed `profile:<id>`, its mods by key with
  their state and order) and the saved crosshair presets as
  `citadel_crosshair_*` convars, with `contents` saying which sections are
  there;
- mods whose files are missing are left out, listed in the result and as a
  warning in the document.
The document is written last; a failed export removes its folder. The
dialog (bottom of the library) shows what will be included, and afterwards
the result with Open folder (`open_export_folder` opens only folders named
like an export). Tested: the document's shape both ways, slugs, and a
manager test that exports variants, a GameBanana mod, a mod switched off
and a mod with missing files, checks keys, order, origins, paths, the
hashes, the profiles and the crosshair, and an export without the optional
sections; an interface check covers the dialog.

**1.0.0.26: what a day on the test PC showed.** 1.0.0.16 to 1.0.0.25 were looked at there on
26 December, on a PC where the Deadworks launcher was in use as well.

- DCMM took two lines of the Deadworks launcher out of `gameinfo.gi`. That launcher
  writes its block above the first `Game` line, each time it starts and before each
  launch. With mods on, that line is DCMM's, so the block came to stand between DCMM's
  markers, and everything there went when the mods were switched off. Now a line there
  is only taken out if it is one DCMM writes and does not stand between somebody else's
  comments. `Mod citadel` and `Write citadel` stay with them: the other launcher leaves
  them out when it finds DCMM's, and without them the game would write into its folder.
  While DCMM needs nothing else it leaves the shared block as it is; moving the lines
  out would have both programs rewrite the file at every launch.
  Tried with the whole program, a stand-in for the game and the launcher's real lines:
  the setting "Mods only when launched from DCMM" on and off, a launch, a launch after the
  other launcher's, a visit to a server, mods off; and with its lines gone the file is as
  before, byte for byte.
- The public list of servers had 48 entries that evening. 44 were called "Deadlock", as
  every game is until its host gives it a name: games people had started on their own
  PC. None of them answered; the four with a name did. Sorted by players, the 44 stood on
  top. They are folded below the servers now, and not asked for a ping until they show.
- The search by address (1.0.0.22) opened a mod for another game, with an Install button
  and a remark about Deadlock's last update. GameBanana names the game of each page;
  DCMM says it, and neither installs nor links such a mod.
- The lights of the Christmas look (1.0.0.24) hung behind the titles and tabs. A theme that
  is picked in the setup is seen during a season too, as on the Themes page.
- Smaller things: no count of the whole store on an author's page while it loads, a
  3D preview that knows when the fix for an old skin is on, "+1 bot", one color for all
  tick boxes.

Seen on the PC without anything to correct: the setup, all five seasons, sounds from
their cards, the shuffle for all heroes, an author's page, a page of one's own on the
profile, a 2024 skin that moves in the 3D preview, ping and countries of the servers.
Three games of 47, 6 and 67 minutes were played there with six mods on while DCMM stood
open; its log has no warning from these fifteen hours.

**1.0.0.25: clean-up.** Nothing new to use; what a version for Stable should be without.

- `chrono`, which read and wrote dates in the core, is no longer maintained
  (RUSTSEC-2026-0543), and `jiff` took its place. Both were asked side by side for the
  offset of the PC's clock at 126,442 moments from 2023 to 2030, in eight time zones on
  Linux and in five as a Windows program (in Wine): no difference. A time as Steam
  writes it in its logs differed twice a year. For the hour that comes twice when the
  clocks go back, `chrono` took the later one on Linux; now it is the first everywhere,
  as was meant. For the hour that is left out in spring there was no answer; now there
  is one.
  What RustSec still lists of DCMM's 544 crates: `curve25519-dalek`, whose fault is in a
  backend that only the nightly compiler builds, and three parts of the library that
  shows notifications on Linux, which are no longer maintained.
- An error of the core reaches the window as a sentence, with a capital letter and a
  period, at the one place where all of them come in. A name in front
  (`gameinfo.gi: ...`) stays as it is written.
- In the log an error is a fault of DCMM's: a file that could not be written, something
  nobody expected. What was refused with a reason (no connection, a wrong entry, the game
  is running) is a warning. One run of the random tester had left thirty "errors", nearly
  all of them the same wrong code pasted again and again.
- Lists of names inside a sentence are made in one place: three names and "4 more".
- The random tester has a companion for the real program, with a copy of a real library.
  980 steps in five runs: no crash, no error that nobody caught. The checks that
  drive the interface on GitHub have three times as long there, and those that fail are
  named on the page of the run.
- The README says and shows what DCMM is now; its pictures were from 0.4.0.

**1.0.0.24: seasons.** DMM dresses up by itself around five holidays, with a small game each.
DCMM has the same occasions with a look, drawings and games of its own, and asks before it
changes anything: somebody who opens a mod manager to change a skin should not have to
wonder where the colors went. Everything is drawn by code, one canvas behind the pages at
30 pictures a second at most, and none while nobody can see it. The games are a file of
their own that is read when the window is opened. What was decided, found and played is a
preference of the window, for the last ten seasons. Lunar New Year goes by a list of
dates up to 2040: the browser's own Chinese calendar is a day off in 2027 and 2030, when
the new moon falls next to midnight in Beijing (checked on 26 December 2026 against
several published lists).

**1.0.0.23: a setup for the first start.** Until now a window with two questions, the game's
folder and `gameinfo.gi`. With mods only from DCMM (1.0.0.11), files that are there already,
other mod managers, extras (1.0.0.12) and sharing match data there is more to choose, and
most of it was only to be found by somebody who looked through Settings. The setup changes
nothing by itself except what its own step is about, uses the same switches as Settings,
and marks what is set. `gameinfo.gi` is only written when "Next" leaves its step. The
connection is looked at while the first steps are read, so nobody waits for it. No account
and no usage data are asked for: DCMM has neither.

**1.0.0.22: small gaps.** What the last comparison with DMM had left over, none of it large
enough for a version of its own. GameBanana's `_aRequirements` holds pairs of a name and an
address; it can be asked for together with the files of a mod or a sound, but for a work in
progress the whole request is an error, so it is left out there. About 2 % of the most
downloaded mods list something, and some of that is a joke without an address: only what has
its own page on GameBanana counts. `lackingOf` follows the chain of what is only off, so
one question covers it. The hero's own look takes part in a shuffle as `own-look`; since
nothing being on means that look, the draw knows it from what is on. A clip is one audio
element for the whole window, and only the card it belongs to is drawn again while it
plays. Checked: the list of requirements from the API to the library and back, the own look
in a shuffle and all heroes at once (core); the questions, the lists, the clips and the
search in the interface.

**1.0.0.21: files of community servers.** Deadworks describes how a server tells its players
what they need: rules that a server answers with (`dw_maps`, `dw_addons`, `dw_fastdl`),
and files packed with zstd or bzip2 under names that contain their checksum.
`server_files.rs` reads that, believing nothing: names are letters, digits and `_`, sizes
are limits, the checksum and the size decide, and a map that DCMM did not put there is
never replaced. It keeps a record of the files with their checksums, so that a map of
300 MB is read once and not at each visit. The shell fetches exactly the list it showed,
stays out of the home network also after redirects and after a name was looked up (unless
the server is there itself), and stops at 4 GB per file and 16 GB per server. If the
host's file is another build than the server's, the player decides. Deadworks' small
additions to the game's interface belong to it for all servers and come from Deadworks.
For a visit `gameinfo.gi` lists `citadel/deadworks_mods` above the mods and names
`citadel/deadworks_addons` as the place for addons; both lines go when the game closes, or
the next time DCMM opens, and the mods are on or off as they were before
(`manager/visits.rs`).

**1.0.0.20: the public list of community servers.** The comparison with DMM said that its
list of servers needs its own server. That was wrong: DMM's server only passes on what the
Deadworks project publishes, and Deadworks' documentation tells launchers how to use it.
DCMM asks Deadworks itself: Steam's list with Deadworks' mark says who is up, and the list of those that
registered adds the country (`community.rs`; the values are written by whoever runs a
server, so each is checked and cut). The names of players, the ping and whether there is a
password come from the servers themselves, as for one's own list. That tells their hosts
the player's address before joining, which the page says, with a switch beside it. Steam
counts bots beside the players and not among them. The page has two tabs now; joining, the
row and the maps are shared by both.

**1.0.0.19: pages of one's own on the profile.** DMM's statistics can be put together from
pieces. Here they are further tabs behind the four that DCMM has, so nobody has to build
anything to see something, and a new page starts with seven tiles for the same reason. A
tile has one to three widths that suit it, out of four columns; there is no free height,
because rows of different heights leave holes. What is on the pages is kept in a document
of its own (`player-pages.json`); a tile that this version does not know is left out and
not the page. The tiles show what the tabs show, from the same numbers, so a page follows
the kind of match and the time chosen above it. While a page is changed, a click on a tile
is meant for the tile and opens nothing.

**1.0.0.18: where to find an author.** A member's profile on GameBanana has a list of
contacts that the member wrote: a name at a site it knows, which it turns into a link in
HTML, a whole address, or a bare name (Discord). Only the address in that link is taken,
and only `https` pages become links; the rest is text that can be copied. DMM's own
accounts for authors, with a button for commissions, need its server.

**1.0.0.17: earlier versions in mod sources.** The format lets a source tell about them
(`capabilities.releaseHistory`), at an address of each mod or by one pattern for all.
They are read when somebody opens the list on a mod's page and are not kept. There is no
button to install one: the format promises nothing about their files, and an update
would take the newest at once. A version that cannot be read is left out, not the list.

**1.0.0.16: the game's own files for plugins.** A plugin names kinds of files in its
manifest (`"gameFiles": ["vdata_c"]`), somebody sees them in words before adding it, and
the shell checks each request against that list, not the window. `gamefiles.rs` reads from
Deadlock's archive and the engine's and from nowhere else: a path cannot lead out of an
archive, mods and the player's settings are not in one, and what is in there everybody
who has the game has as well. The files come as they are, compiled; making something of
them is the plugin's business.

With it came a repair in the 3D preview. A skin from before the present animations is
shown in those of the game's own model, and the game's archive was taken to be the last
one of the list. Behind it is the archive every game of the engine has, though, which
knows no heroes: such skins stood still. An archive says now whether it is the game's
(`Archive::game`), and nothing depends on the place in the list any more.

**1.0.0.15: what plugins are told.** `library` said only that something had changed, and a
plugin had to compare lists to find out what. `plugins/happened.ts` compares the window's
state before and after for all of them: `mods` names what was added, removed, updated and
switched, `profile` the profile that is used now (which is no switching of mods, although
other ones are on afterwards), and `download` each download that began or is in another
state. How far one has come changes many times a second and is asked for instead. The
downloads are a permission of their own.

**1.0.0.14: marks of updates.** The library always marked mods with a newer file, those
that are switched off as well, and an update leaves a mod switched off that was. What
the comparison had missed was only that somebody may not want to see the marks. The
status bar and the Updates filter do not change with the setting: they are where one
looks for updates.

**1.0.0.13: `gameinfo.gi` changed outside DCMM.** `perf/outside.rs` keeps the game's file
without DCMM's lines and with the version of the game it belongs to. What differs from
that in the same version, compared setting by setting as a shared config is, was changed
by somebody; another version brings a file of its own, and comments and the order of
lines say nothing. Keeping it leaves the file as it is: the config has the same values,
so there is nothing to write until an update puts the game's own file there. The text
from before an accepted change is kept as well, because going back to it (by hand or
with Steam's check of the files) is no change that anybody wants to keep.

**1.0.0.12: extras that can be put away.** `lib/extras.ts` lists what DCMM does beside
looking after mods, by page. One that is put away has no entry in the menu and no
shortcut; what leads to it from somewhere else still opens it, so there are no dead
links. Nothing in the game changes with it: the page of the extras asks whether a
crosshair, a config, a closed region, a shuffle or the live view is still at work and
says so. "Only mods" is a switch of its own and not a list of all of them, so that
switching it off brings back exactly what was there; Discord, plugins and sharing match
data keep their settings and pause.

**1.0.0.11: mods only when launched from DCMM.** `services/vanilla.rs` sets `gameinfo.gi`
back when the watch over the game sees it close, when DCMM opens, after a launch that
came to nothing, and when the setting is switched on. The watch looks every ten seconds,
so somebody who closes the game and presses **Launch modded** at once would have had the
file taken away under the launch: a launch marks itself first, and nothing is set back
until the game was open (or 25 minutes went by). With the setting on, neither the status
bar nor the dashboard calls the game's own file a fault.

**1.0.0.10: what the game does not know.** The look into the game's program files that
marks commands of the library now goes over every name in the user's own text: of each
statement, of the commands given to keys and aliases, and of the variables behind
`toggle` and its kin; names the text makes itself are left out. Only the saved text is
asked about, or each letter typed would be a name of its own and read 130 MB. Launch
options are not in the files as text: the engine asks for them by a number made of the
name (MurmurHash2), and that number stands in the code. All switches DCMM offers were
found that way, and `-windowed`, `-preload`, `-refresh` or `-d3d9ex` of old guides were
not. The console does not tell large letters from small ones, so the look does not either
any more.

**1.0.0.9: line-ups of a party.** `lineups.rs` takes the API's record of every two heroes
on one team and the win rates of the heroes alone. In log-odds, a line-up is the sum of
its heroes plus what each two of them add to that; for two heroes this comes back to
their own record. A pair is drawn towards what its heroes do apart by a weight of 200
matches, so that ten lucky ones say little. Records of three heroes exist as well, but
the answer has 900 KB and most rows a handful of matches. The advice tries every free
hero in each place of a player and compares the means over all line-ups, because nobody
knows which one the queue will make.

**1.0.0.8: statistics by time.** `Which` (kind, since, until) replaces the bare kind of
match in the commands of the player page: the history is filtered here, and the numbers
per hero, item and person are asked with the API's own limits (its last second counts,
ours does not). The seasons come from the API's list of them, which has the present one
and those before it.

**1.0.0.7: more than 99 VPKs.** The engine mounts `pak01` to `pak99` of a search path, so
one folder ends there. `deploy_all` cuts the list of VPKs into what each folder has room
for and makes a deployment of its own out of each share, with a manifest in each folder:
nothing about placing, renaming and repairing had to change. A mod at the border moves
from one folder to the other, which with links costs nothing. The further folders are
called `addons_dcmm2` and so on, not `addons2`, which Deadlock Mod Manager uses: what it
left there would be loaded as well. `gameinfo.gi` lists a further folder only while there
is a VPK in it, which `ensure_patched` reads off the disk, so a deployment that needs one
more or one less is followed by it. Snapshots keep the files of a further folder in one
of the same name.

**1.0.0.6: groups in the library.** Going through Deadlock Mod Manager's list of changes
once more showed that `FEATURES-VS-DMM.md` had missed some of them; this is the first.
A profile has groups (`groups.rs`): a name, the mods in it, and whether one of them is
to be on at random. The window hands the whole list over each time and the core tidies
it (each mod in one group, known mods only, a name for each), so there is one command
and an Undo that needs nothing else. Groups say nothing about the load order: dragging
in the Groups view changes the group, dragging in Load order the order. The random mod
is the skin shuffle's (`shuffle_now`), which now takes pools of any mods; a skin that
takes part in its hero's own shuffle is left to that.

**1.0.0.5: parts to choose from, and buttons on websites.** The rest of the "dmm-source"
format that people meet. An author can name the VPKs in the files as parts, some always
there, others in groups with how many of each may be chosen; DCMM read these since 1.0.0.1
and did nothing with them. Now the mod's page shows them (`SiteParts.tsx`),
`Choices::vpks` says which VPKs of which files a choice needs, and the downloads carry
that list (`FromSite.vpks`), so that whichever file arrives, exactly these VPKs are in
use afterwards (`Manager::use_vpks`). What was chosen is not written down anywhere: it
is read back from what is in use (`Choices::chosen`), also for an update.
`dcmm://sources/add` and `dcmm://sources/install` take the same values as Deadlock Mod
Manager's links (`sites::button`); like all links they only show something. The example
source has a second mod with parts.

**1.0.0.4: what GameBanana's scan says.** Wanted on 26 December 2026: every file from
GameBanana is to be scanned before its mod shows up. DCMM cannot look into a file it
has not downloaded, but GameBanana does, and tells: each file in its answers has the
state and the result of two looks, one whether the archive can be read and is what its
name says (`_sAnalysisState`, `_sAnalysisResult`), one by a virus scanner (`_sAvState`,
`_sAvResult`). Seen that day: "ok" and "clean" for all of 804 files of 400 Deadlock
mods, sounds and works in progress; elsewhere on the site also "extraction_error",
"mime_mismatch", "pending", "skipped" and one "infected". `dcmm_core::gamebanana::Scan`
makes four of it: clean, waiting, unscanned, found; a word nobody has seen counts as a
finding, and no words as unscanned. The request for the download counts of the cards
(`gb_facts`, 50 mods at once) now brings the files as well, and a card waits for the
answer. The result is asked for once more when a download begins (`services::scans`),
whoever asked for it: the store, an update, a shared profile, a link. Without a result
it ends there unless somebody was told and wants it (`unscanned` in the request);
with a finding it always does.

**1.0.0.3: plugins.** Wanted on 26 December 2026 together with the mod sources, with
a warning. A plugin is a `.zip` with a manifest and one script
(`dcmm_core::plugins` reads and keeps them; `docs/plugins` has the format and an
example). The first design showed the plugin's own page in a sandboxed frame. A page
made to break out of it did not get to DCMM or the files, but in Chromium it did
reach the internet: through WebRTC, a `<link rel="prerender">` and the address of an
inner frame, none of which a Content-Security-Policy stops before the connection. So
the script runs in a worker, where none of these exist and `fetch` and the like are
stopped by the policy, and the frame's page is DCMM's own
(`src-tauri/src/services/plugin/stage.js`): it takes HTML from the worker, builds it
anew from a list of elements and attributes, and changes only what is different. The
same attempts now reach nothing; Chromium's net log names no host. Messages are
answered in the window (`src/lib/plugins/answers.ts`), which looks at the manifest
for each of them; hosts are checked once more in the shell, also after redirects
(`services::plugins::ask`). A plugin that never stops sending is ended; one that
never stops computing slows nothing down but itself.

**1.0.0.2: updates for mods from other sites.** "Check for updates" (and the check at
the start) reads the lists of the sites that mods of the library came from again,
unless that was done in the last five minutes, and `dcmm_core::sites::updates` holds
them against what is installed. A site says itself when files changed: it gives them
another revision. The new file is the one with the same name for programs; where a
site gives new ones with each version, the one with the same name for people, or the
only one of an only one. The update is noted as every other is (`UpdateInfo`, with
the site's name for the file in `remote`), so the badge, "Update all", Skip and the
copy of the former version work as they are. It is fetched as the site has it at that
moment. Before mods of a site that DCMM is to ask about are updated there is one
question (`mayUpdate` in the store's `siting.ts`), which can also leave them out.

**1.0.0.1: mod sources.** Wanted on 26 December 2026, together with plugins, with a
warning before anything from them is installed. Mods from other sites, in the
format Deadlock Mod Manager documents for them ("dmm-source", version 1.0), so that a
site works in both. Written from that description of the format; none of DMM's code.
- *Reading.* `dcmm_core::sites` reads the description of a site, the pages of its
  list and the details behind them, and decides what may be asked: every address
  has to be https, on a host with a name, and one of those the site named for this
  use (lists, files, pictures). `services/sites.rs` does the asking, with a client
  that checks every redirect the same way (`Http::for_site`), through the proxy of
  the settings. The limits are those the format has its sites made for: 10,000 mods,
  1,000 documents each time. What did not change since the last time (`updatedAt`)
  is not asked for again. An entry that cannot be read is left out, with the reason
  in the log; the list as a whole is only replaced when all of it arrived.
- *Trust.* A site is looked at first (`site_look`) and added with the addresses that
  were shown (`site_add` compares them, as the site could change them in between).
  A refresh reads the description again; other addresses than before stop it until
  somebody has taken them over, and then the question before installs is back.
- *Installing.* A download names the site, its mod and the file (`FromSite`); where
  it is fetched from is looked up in the site's list when it starts, so a saved
  queue cannot send DCMM anywhere. Size and SHA-256 or MD5 are compared. A site has
  no other servers, and the messages say so. In the library the mod is a
  `ModSource::Site`; a page of a site is one entry, as on GameBanana, and its files
  are known by the site's names, so a newer version takes the old one's place. Mods
  of a site get numbers above 2^48, which no GameBanana number reaches, so that
  everything that goes by numbers goes on working.
- *Texts.* Descriptions in Markdown are turned into HTML by `lib/markdown.ts`, which
  shows HTML in them as text, and then go through the same sanitizing as
  GameBanana's. Pictures in them come from the site's own hosts or become links.
- `docs/mod-source` is a small working source to copy; a test reads it.
- Left for later versions: a search for updates, the parts an author lets one
  choose from, older releases, and adding a source with a link.

**1.0.0: the first version on the Stable channel.** The program is 0.126.0 with
another number; new are the pictures in the documents and what the documents say
about Stable. Approved on 26 December 2026 ("publish when ready"). It was built,
checked and tried on the Windows test PC like every version before it, and then
announced twice from the same installer: `latest.json` for Experimental, where
every copy starts and stays unless somebody chooses otherwise, and `stable.json`
for Stable, which had been empty until then. Features go on as 1.0.0.1, 1.0.0.2 and
so on, on Experimental; Stable gets a version when it is finished and tried.

**0.126.0: clean-up for 1.0, part 5: the log, damaged files, a slow PC.**
Asked for on 26 December 2026: a line in the log for everything, to see that it
works, and no error without one.
- *Commands.* Errors were in the log already, successes only where the Rust side
  mentions them, or at detail level "Debug". Every command the interface sends
  now leaves a line at every level from "Normal" on: `call` in `lib/api.ts` tells
  how each one went (`watchCommands`), and `logCommands` in `lib/log.ts` writes it
  down, with the time it took, why it failed, or that it has not answered after
  ten seconds. The two questions that are asked every four seconds only get a
  line when they are slow or fail, and the same command many times in a row, as a
  dragged slider sends it, is counted after the fifth. Actions that finished, pages and the messages
  somebody saw have lines, too. "Warnings" and "Errors only" now also hold for the
  interface's lines, which ignored them.
- *Errors nobody heard of.* Some forty places removed a file that was not needed
  any more and did not look whether that worked. They go through
  `util::discard_file` and `discard_dir` now, which say in the log what was left
  behind; two places that give a file its old name back after a failed change
  (`util::put_back`) say so either way.
- *Damaged files, once more*, now also whole mods as the 3D preview
  and the colors read them. A program outside of this repository changed bytes in
  real files, at random and where sizes and counts stand, and gave them to every
  reader of `dcmm-core`, compiled with its checks for overflows on. Of some
  80,000 files none made a reader panic, hang or ask for an unreasonable amount
  of memory.
- *A slow PC.* All interface checks ran at a third of the speed while a Windows
  build ran beside them. `useDraft` filled a form one picture too late, so the
  autoexec page began empty and "not saved"; forms are filled before the page is
  painted now. A hint could be counted as ignored twice, because the timer that
  follows it fired again before the page was drawn without it.
- *Notifications.* Windows 11 puts them into its notification center without
  showing them while "Do not disturb" is on, which it also switches on by itself
  during a game. `notify` tells that to the interface (`NotificationMode`).
- *Setup.* The uninstaller says that mod files moved to another folder stay.
  Installing and uninstalling was run again in Wine: files, shortcuts and
  registry entries come and go, the data stays unless somebody agrees.

**0.125.0: clean-up for 1.0, part 4: every window looked at.**
Some sixty pictures of pages, tabs and windows were gone through by eye, and the
style sheets were searched for names that two parts of the window share.
- *Filters panel.* The ticks for categories and heroes were as wide as the panel
  and stood below each other. Since 0.23.0 the window for picking files had its
  own rule for `.pick-list`, a name the panel used already. The panel has a name
  of its own now, and fits on one screen again. Four more rules that were
  written twice are written once.
- *The store's tabs* stood below the heading or to the right of it, depending on
  how long the line beside them was. They have a row of their own.
- *The library* forgot its search and filters whenever it was left, which the
  store had been cured of in 0.5.0. They are kept in the app's state now, for as
  long as DCMM is open, with a Reset button and the place in the list
  (`libraryFilters`, `usePlace`). What the status bar counts, conflicts and
  updates, is what a click on it lists (`openLibrary`).
- *Updates.* A start through a `dcmm:` link or with a mod file installed a waiting
  update and lost the link or file, because the installer cannot hand it on. The
  update now waits for the next plain start (`at_start` in `updater.rs`).
- The stand-in for Steam in the checks waits until the window had time to show
  each step, so that a busy computer does not fail them.

**0.124.0: clean-up for 1.0, part 3: small windows, large text, the keyboard.**
Every page and most dialogs were looked at in the smallest window (1024×640), at
120 % and at 160 %, the largest size there is, which leaves 640×400; and the
contrast of every text was measured in all ten themes. `tests/ui/looks.mjs` does
both again, and looks for controls without a name.
- *Settings* scrolled as one page. The end of its list could only be seen at the
  end of what was open next to it, another part opened wherever the one before
  had been scrolled to, and above 110 % in the smallest window the list stood
  on top with the contents below the window's edge. The list and the contents
  now scroll by themselves, side by side at every size; a part opens at its
  beginning with its entry in view.
- *Places in lists* (`lib/place.ts`). "Next" in the store showed the end of the
  next page, because the page kept its scroll position. A list that turns into
  another begins at its beginning; one that is opened again, or gone back to,
  stands where it was left. Going back from an author's page also brings back
  the search, the filters and the page (`storeBeforeAuthor`).
- *Colors.* The quietest text had a contrast of 2.3 to 3.8 to 1. A theme's text
  and signal colors are now pulled towards its strong color only as far as it
  takes to reach 4.5 to 1 on each surface they stand on (`legible` in
  `lib/themes.ts`), so this holds for a theme somebody builds as well. Labels in
  a solid color choose black or white letters.
- *Little room.* Below 780 px the menu folds to its icons by itself, the store's
  buttons wrap, a mod's page keeps picture and files side by side, and a
  setting's choice goes below its text.
- *Keyboard.* A dialog that a busy button opened gave the focus to nothing when
  it closed, because a disabled button cannot have it.
- The log no longer warns of "no server" before the first one was tried, nor of
  what somebody cancelled.

**0.123.0: clean-up for 1.0, part 2: slow disks, failing requests, random hands.**
The preview can now be slow and unreliable on request: `?latency=400` answers in
up to so many milliseconds and in another order than asked, `?flaky=15` lets so
many requests of a hundred fail, `?slowsave` and `?slowstore` hold back one kind.
`DCMM_UI_QUERY=latency=400 npm run test:ui` runs every interface check like that,
and `tests/ui/monkey.mjs` clicks, types and switches at random and looks for a
crashed page, an error nobody caught and a window wider than its frame. What
they found:
- *Lists of the window* (favorites, servers, crosshairs, themes, shortcuts). A
  server added before the list was read took the place of the whole list, and a
  list that could not be read counted as empty, so the next change replaced it.
  Now nothing can be added until the list was read (`useStoredList`), the shell
  refuses to write over a list it could not read, and says so, and each has a
  copy that takes the place of a damaged one, as the list of mods has had since
  0.115.0 (`keeping.rs`).
- *Settings.* Two changes outside of the queue in which settings are saved (the
  proxy, looking for the game again) could have undone one that was on its way.
  They go through the same queue now (`alterSettings`).
- *Clicks that did nothing.* When a page or a folder could not be opened, only
  the log knew. Whatever the shell refuses and nobody waited for is told now
  (`installGlobalErrorLogging`). A request that failed after the window was open
  could close it again with "DCMM could not start"; it stays open.
- *Made-up answers.* Every reader of what GameBanana, deadlock-api.com, Valve's
  relay list, game servers and Steam send was fed with answers made of the names
  it asks for and odd values, and with damaged packets, codes and console logs:
  millions of rounds. Three sums could run over; they stop at the largest number.
- *Packages.* Of the Rust packages two had an entry in the RustSec database that
  counts: the unpacker for Zstandard, with which a small damaged file could fill
  the memory (now 0.9.1), and one in the check of signatures that concerns only
  builds with a nightly compiler, which DCMM's are not. npm knows of none.
- *A linter* for the interface (`npm run lint`, Biome), in the checks online as
  well. Text from GameBanana is put into the page in one place only
  (`components/Rich.tsx`).

**0.122.0: a Steam login of DCMM's own, for the player's matches.** The second of
DMM's ways to a match's salt: Deadlock's servers tell it to an account that took
part. The user asked for it ("add this and a way to do a steam login"). It is
offered only while match data is shared, and says what it means before a code is
shown.
- *The line* (`steamnet/`, `services/steam_line.rs`) is a WebSocket to one of
  Steam's own servers, named by `ISteamDirectory/GetCMListForConnect`; other names
  than `*.steamserver.net` and `*.steampowered.com` are not called. Messages are
  protocol buffers, written and read by DCMM itself: a dozen messages do not need
  a generated library of thousands. The tests compare every message, sent and
  received, byte by byte with samples made from Valve's published definitions.
- *Signing in* uses Steam's QR code (`BeginAuthSessionViaQR`). The code is drawn
  dark on white in every theme, changes when Steam changes it, and is allowed on
  the phone, so DCMM never sees a password. It is a token for a client, because
  one for the web is not let near a game's servers.
- *The token* could do what the Steam client can. On Windows it is locked with
  DPAPI, so that only the same Windows account can open it, elsewhere the file is
  readable by its owner only (`store/steam-login.bin`). It never gets into a log,
  and goes to nobody but Steam. Signing out deletes it first and then has Steam
  revoke it (`RevokeToken`); if Steam does not confirm that, DCMM says so.
- *A session* has a LoginID of its own, so that it does not end that of the Steam
  client on the same PC. Deadlock's servers answer only an account that plays, so
  DCMM says that it plays Deadlock, for the seconds the questions take: friends
  see that, and Steam counts it. It never does so while the player plays (Steam
  says when another session of the account plays, and DCMM looks for the game
  itself), because an account can play in one place at a time only.
- *Questions.* Up to five pages of the list of matches, less those DCMM knows of;
  the service is asked which salts it has, and only the rest is asked for, one
  every 1.5 seconds and at most 40 in 24 hours, as in DMM. "Too many" ends it for
  the day. DMM also fetches matches of friends and from a list of the service;
  DCMM asks for the player's own only.

**0.121.0: sharing match data, without an account.** Valve keeps a file about
every match; its address has a number in it, the salt, which only the game is
told. deadlock-api.com reads a match once it has the salt. DMM collects them in
two ways; this is the first (`match_keys.rs`, `services/match_data.rs`):
- *Steam's download cache* (`appcache/httpcache`) keeps what the game loaded when
  a match or a replay was opened, with the address within the first 200 bytes of
  the file: `replay404.valve.net`, then `/1422450/<match>_<salt>.meta.bz2` for the
  details or `.dem.bz2` for the replay. DCMM reads the first 1024 bytes of files
  that were written since its last look, and takes nothing else from them.
- *What goes out* is `match_id`, `cluster_id` and the salts, a hundred at a time,
  to `POST /v1/matches/salts`, with "DCMM" as the name of the sender. When the
  service refuses a package, its keys are sent one by one, and one that is
  refused by itself is not offered again.
- *Matches that just ended* are named in the console log ("Lobby … for Match …
  destroyed"). The service is asked for each; it looks for one that it does not
  know, and that it has none yet is the usual answer.
- *When:* 25 seconds after DCMM opened, when Deadlock closes, and on a click. What
  was given on is kept in `store/shared-matches.json`; after a failure the same
  files are looked at again.

It is off until the player switches it on, in Settings or from a match without
details. DMM has it on from the start.

*Forms.* A form that is changed first and saved then keeps its draft with
`useDraft` (`lib/hooks.ts`): a new saved value takes the draft's place only while
nothing was changed since it was sent. Before, what was typed while an earlier
change was still being saved was thrown away when the answer came, in the
autoexec editor, the proxy and the Discord status. The checks of 0.120.0 found it
on a slow machine; `?slowsave` makes the preview as slow.

**0.120.0: a Discord status of one's own.** DMM's next version lets its status
be set up: pictures, buttons, the list of members, presets. In DCMM
(`presence/setup.rs`, `lib/discord.ts`):
- *Scopes.* Texts and both pictures can be set for everything (`all`), for one of
  ten parts of the game (`match`) and for one hero (`hero:Haze`). What is empty in
  the closest scope is taken from the next: hero, part of the game, everything,
  and then the usual. So a hero can have a picture without the texts being
  written again.
- *Pictures* are the hero, DCMM's logo, Deadlock's from Steam, none (the small
  one) or an address on the web, which Discord loads. A hero that is not known,
  or not to be told, leaves the logo, and the same picture is not shown twice.
- *Buttons* (two, as many as Discord takes) and what stands in the list of
  members are the same in every scope. Addresses have to begin with `https://`.
- *Texts* also know `{party}`, `{profile}` and `{this|that}`: one of several,
  chosen by the time the present part of the game began, so it stays for a match.
- *The party* is read from the log: `CMsgGCToClientPartyEvent` names who came and
  went, and in the hideout the game counts who is there. `OnGameStateChanged` tells
  that a match is over, which is a part of the game of its own now.
- *Presets* are setups under a name. A code (`DCMMD1.`, packed like that of a
  profile, `codes.rs`) gives one away. What is in a code is checked like
  anything typed, and seen before it is added: friends see its pictures and can
  press its buttons under the player's name, so every address is listed, and no
  picture is loaded until then.
- *Refused.* Discord answers what it does not take with a reason. That used to
  count as a lost connection; now it stays connected and Settings says why.

The look in Settings is made by the code that makes the real status.

**0.119.0: messages in the window.** DMM's next version has a place for its
messages to choose, and one for each operation instead of two. In DCMM:
- *The place* is one of six, in a small picture of the window under Settings >
  Application; choosing one shows a message there. It is kept like the choice of
  movement, beside the settings, and applied before the first page is drawn.
- *A download* had a message when it began and another when it was done. Now the
  first stays with the progress of its files (those of "Download all" together)
  until the last of them arrived, and then makes room for what is said about
  that. Pausing takes it away, and so does its X; the Downloads page shows the
  progress itself, so it is not shown there.
- The same message is not in the window twice.

**0.118.0: notifications of the system.** DMM has them in the version it works
on now: optional, and waiting while the game runs. In DCMM the switch is in
Settings > Application, off at first, and shows a notification right when it is
switched on, so that nobody finds out later that Windows keeps them back.

*What is told.* Every message that the window shows while another one is in
front (`toast`), and the question after a crash. There is no list of events that
are worth it: what comes up while nobody looks is by its nature something that
ended by itself. Such a message now also stays in the window until somebody comes
back to it; before, it was gone after a few seconds, seen or not.

*During a game* nothing pops up over it. The messages are kept and told in one
eight seconds after Deadlock was closed, when what waited for that is done too:
how many, and the first three, problems before the rest (`src/lib/telling.ts`).
Who looks at DCMM by then gets none. That the game closed is now an event of the
program (`game://running`), because a minimized window does not ask.

*Windows* knows a program by an id and shows notifications only with one.
`services/system_notice.rs` writes DCMM's name and picture under
`HKCU\Software\Classes\AppUserModelId`, which also works for a copy without a
setup; switching notifications off and the uninstaller take it away. When Windows
has them switched off, the page says so and where. On Linux they go to the desktop
over D-Bus.

**0.117.0: tried with the real thing; the clean-up for 1.0, part 2.** Things that
only checks had seen until now were tried on a Windows PC with Deadlock: the
search for a broken mod, the skin shuffle, "Stop game", keyboard shortcuts, one
VPK of a mod, a background picture from a link, a damaged list of mods, the live
view with its chart, a movement with its effects in the 3D preview, and the video
settings of a performance config. All but the last did what they should.

*Video settings.* A config set the render quality to 0.6. After one run of the
game it was 0.5 again, and DCMM said the player had changed it. The game had:
while "Advanced settings" is off in its menu (`setting.useadvanced`), it puts the
values of the chosen quality preset back at every start. With the switch on, 0.6
stayed. So a config's video settings now switch it on, and off again when they go
out. When the player goes back to a preset in the game, DCMM names that instead
of a list of values. Configs that were put in before 0.117.0 are put right at the
next start, unless the switch is on in the file, in which case a changed value
really is the player's.

*The command library.* The crosshair commands were still named in the game's
files, though the game hides them from players (`cvarlist` does not list them,
and typing one gets no answer). So all 80 commands of the library were written
into `autoexec.cfg`, each with another value than the game had, and after one run
the values were read from the files the game saves and from `cvarlist`. 73
counted. `r_low_latency`, `r_fullscreen_gamma` and `r_light_sensitivity_mode` are
overruled by `video.txt`, where a performance config can set them, and four are
hidden: `citadel_damage_text_show_effectiveness`, `..._show_unit_health`,
`citadel_hud_objective_health_enabled` and `citadel_new_ping_minimap_left_click`.
These seven are gone from the library.

*Real downloads.* Files that authors have on GameBanana (a skin in RAR archives,
nine sound files, a HUD mod with an older version, a config in a 7z archive) went
through the test copy, with a pause, a restart in between and an update. What was
wrong:
- *Sounds never got updates.* DCMM asked for the version of a submission, which
  only mods have; for a sound GameBanana refuses the whole question. The same
  question is behind Reinstall.
- *Every mod with a `gameinfo.gi` seemed to bring a performance config.* Many
  authors put their own one beside the VPK for its search paths, and an update of
  the game changes the file, so an older one always differs. `perf/former.rs`
  knows what the game's file has said since August 2024 (`data/former-settings.txt`,
  made from the public history of the game's files). The version that a shared
  file differs least from is the one it was made from, and what is as in that one
  is the game's, not the author's. Such settings are not ticked when a config is
  looked at, and a file with nothing else is no config.
- *Files of that time could not be read at all:* the game wrote conditions with
  spaces (`[ $LINUX || $OSX ]`) until March 2026.
- *A copy that an author kept* (`yamato_backup.vmdl_c`) made the skin "outdated".
  A model or material that neither the game has nor any file in use names is never
  loaded, so it is left alone (`needs::Names::is_left_over`). That is only said of
  copies beside a model in use; else DCMM may just not know the place.
- The button "Look at the config" opened the window behind the mod's page, and an
  older file was called by the version of the present one.

Fonts of a mod were seen in the game, and gone again without a trace. A search for
blocks that touch, after every click of the interface checks, found eleven places.

**0.116.0: crosshairs in the game's own settings, and its codes.** DCMM wrote a
crosshair as `citadel_crosshair_*` commands into `autoexec.cfg`. Tried in the
game (build 6961) these do nothing any more, neither at the start nor typed into
the console: the reticle is part of the settings the game keeps for all heroes
and for single ones, in `citadel_hero_settings.lst`. There are two copies, one
that Steam Cloud carries (`userdata/<account>/1422450/remote/cfg`) and one in the
game's `cfg` folder. With a red crosshair in the first and a green one in the
second the game showed the red one, and then wrote it over the other. It writes
both when a setting is changed in its menu and when it ends.

*Writing* (`hero_settings.rs`, `reticle.rs`). Both copies are changed, only while
the game does not run, and only the values of the crosshair; everything else
stays letter for letter, and nothing is written that does not read back as meant.
What a value was before is remembered for each copy, so taking the crosshair out
gives the former one back. A value the player changed in the game since is
theirs: it stays when DCMM looks again, and goes only when the crosshair is put
in once more. A change made while the game runs waits, like that of a
performance config, and is written when it closes, when DCMM starts or before
the next launch. A block of an older DCMM leaves `autoexec.cfg`.

*Whose crosshair.* `crosshair_themed` reads as if it switched the reticles on
that some heroes have in a shape of their own. It is the other way round: the
menu's switch "Themed hero reticles" is on while the value is `false`. Victor
showed DCMM's crosshair only with `true`, which is what DCMM writes unless the
new switch "Heroes keep their own reticle" is on. Values under `heroes` in the
file go before those for all; DCMM names the heroes that have some.

*Codes* (`gamecode.rs`). The menu passes a reticle on as `DL.` and base64 with
`.` and `_` as the last two letters: two bytes for the kind, the CRC-32 of the
content, and the content packed with zstd. Unpacked it is a row of records with
a number, a length and bytes: the game's version, the settings for all heroes,
and those of single ones; a setting is a 32-bit number for its name and its
value as text. The numbers were matched to the names by a code with 21 different
values, made here and pasted into the game, which showed each in its place. DCMM
reads and writes these codes; the ones it writes are packed without being made
shorter, which every zstd reader takes. Codes of console commands are still read.

*Preview.* Measured in the preview of the game's menu at 2560x1440 with single
values changed: a line is as long as its height and its *middle* is 4 + gap
pixels from the center, so a longer line also grows inwards; a hero's weapon adds
to that (10.5 with Haze, 22 with Abrams) unless the lines stand still and
"Collapse static reticle" is on; a border's gap is that of both sides together;
the dot lies below the lines, and each line is drawn with its border, clockwise
from the top. DCMM draws the same, at the game's size for 1080p and up to four
times as large. The limits of the sliders are those of the game's menu.

Checked: the values in the file, back and forth with both line ends; plans for
values that are new, the same, changed by the player or gone; the whole way with
a game and an account in a temporary folder; codes from the game and broken ones;
presets saved by older versions. In the game: a crosshair written while Steam
runs shows after the next start.

**0.115.0: your files when something goes wrong; the clean-up for 1.0, part 1.**
Before 1.0 the code that touches files was read once more with one question:
what if DCMM is ended here, or the PC goes off, or another program has the file?

*The addons folder* (`deploy.rs`). A copy that was cut off left half a VPK under
the name the game loads. Copies now have another name until they are whole. The
list of what DCMM placed was written at the end, so files from a run that did not
get there belonged to nobody afterwards and stayed. Now the names and sizes of
what is about to be placed are written down first (`coming`); the next run takes
those files away and places them anew. And a file of DCMM's whose size had
changed was taken for damaged and deleted. Next to another mod manager, which
uses the same names in the same folder and may keep its only copy there, that
could cost a mod. Now a readable VPK of another size belongs to somebody else:
it stays, counts as unrecognized, and DCMM's mod gets another number.

*Updating a mod* (`manager/replacing.rs`). The old files were deleted (or moved
to the backups) and then the new ones moved in; when that second step failed, as
it does while a virus scanner looks at the new files, the mod had none. Now the
old ones step aside, come back on a failure, and go only when the library knows
the new ones. What a crash leaves between these steps is told apart at the next
start by which files the library speaks of. A kept version on its way back
into the library stays marked as one until it has arrived.

*Lists* (`keeping.rs`). `library.json`, `profiles.json` and `settings.json` were
already written to the side first. If one could not be read all the same, DCMM
started with an empty list. Now each start keeps a copy of what it could read
(`library.last.json`), and that takes the place of a file that cannot be read. A
single entry that cannot is left out, the others stay. The damaged file is kept,
and a window says what happened.

*Held files* (`util::patiently`). Windows does not rename or delete a file while
another program has it open, and virus scanners do that with every new one. All
renames and deletions that matter try again for a quarter of a second.

Also found: an update for a mod that was removed while it was on the way came
back as a new mod; it is cancelled now. A write-protected `autoexec.cfg` is named
as such. Pictures could be dragged out of the window, and right-click, Ctrl+P and
Ctrl+S brought up what a web page has for them.

*The clean-up.* `gamebanana.rs`, `health.rs`, `perf.rs`, `interchange.rs`, the
shell's `transfer.rs` and `downloads.rs`, `types.ts`, the steps of effects, the 3D
viewer's shaders and the library page were each one long file; now each is a
folder of parts with one subject. The made-up backend for the browser is no longer
in the desktop app. One command that nothing called is gone.

Tested: six new unit tests (somebody else's file; a deployment, an update and a
restore that were cut off; damaged lists; a held file) and two interface checks.

**0.114.0: effects of abilities in the 3D preview.** A hero that dashed in the
preview left no fire behind it, and a mod with nothing but effects could not be
looked at. Now a movement brings its effects along, and any effect of the hero
can be chosen by itself.

*Which effects go with a movement* (`heroplay.rs`). Some an animation starts
itself, and says when: an event in the clip, at a share of its length. The
others the game's code starts, so no file says "this clip, that effect". What
the files do say: an ability (`scripts/abilities.vdata_c`) names what the hero
does while it is used (`flame_dash_casting`), after how many seconds it acts,
and its effects under settings that tell what they are for
(`m_CastDelayParticle`). Effects that are seen somewhere else than on the hero,
where a shot hits, on an enemy, or that only show the player something, are told
by words in those names and left out here; they are in the list.

*Which movement belongs to an ability* (`acts.rs`). The hero's animation graphs
(`.vnmgraph_c`) say what is played while a hero does something. A graph is a tree;
where one of several parts is played, a condition stands at each: "the hero's
action is `flame_dash_casting`". All ways through the tree to a clip are gone,
with what must be going on along each, and a clip belongs to an ability only when
every way to it does: `idle` can be reached during an ability, too. An answer
that is not known counts as "something else is going on". Conditions that say
what is *not* going on are passed over. For clips that no graph asks for, the
words in their names decide, but not for those that every hero has (idle, run,
jump) and not for the weapon. The list of movements uses the same: those of an
ability stand under its name.

*When* an effect starts follows from that: what belongs to the time before an
ability acts plays from the beginning of the clip, what it does then after that
time, what goes on meanwhile until the clip is over. When an ability has clips of
its own for these parts, each gets its part. With a clip that ends, the effects
start again with it; those of the last time are left to finish (`player.ts`).

*The list to choose from* is the one behind "Hero effects", without effects that
others start. A mod seldom changes the effect itself, more often a texture or a
smaller effect in it, so what each is made of is followed through the files and
compared with the mod's: these stand first and say so. A mod that has effects and
no model shows the heroes whose abilities use them, with the first of them.
A chosen effect that would go on forever begins again every eight seconds.

*On the body* (`particles.rs`). Effects that cover a hero need to know its
shape. The game takes the boxes that shots are counted with; the window gets them
as bars, each with its bone and thickness, when an effect asks for them.
`links.ts` and `world.ts` have the steps that those effects use beside the ones
from 0.113.0: places on the body and along bones, particles that follow others,
points that a step puts somewhere.

*Left out*: as in 0.113.0. Effects that play between two places (a beam to an
enemy, the two ends of a door) have both ends at the hero here.

Tested: five unit tests (a made-up hero with two abilities and graphs that lead
to its clips, a mod that changes a texture deep in an effect, a graph that is
lost, the body's bars) and three interface checks; the assignment looked through
for forty of the game's heroes; and all 730 effects that the abilities of the
game's heroes start, played for five seconds each with clips that begin again:
no crash, no number that is none, 415 with something to see here (most of the
others lacked files on the machine they were tried on).

**0.113.0: effects that move in the 3D preview.** DMM's preview plays effects.
DCMM's said that they are not shown. Now those play that a model always has;
the ones that come with an ability are the next step.

*Which ones* (`particles.rs`). A model's own settings list them
(`particle_cfg_list`), and the game's list of heroes names one more for some
(`m_hAmbientParticle`, Infernus' burning hand). Where an effect hangs is in the
hero list, or in the effect's own file, in the setup that the game's editor
uses to look at it ("preview"): numbered points, each on an attachment point or
a bone of the model. The attachment points come from the model's meshes. Those
of the game's heroes that were looked at: Abrams (his book), Wraith, McGinnis,
Dynamo, Doorman, Frank, Priest, Unicorn and Infernus.

An effect (`.vpcf_c`) is a list of steps with settings: what makes particles,
how they start, what moves and changes them, what pushes and holds them, and
how they are drawn; and other effects that play with it. The window gets all of
that as it is, the settings written short (the file takes some fifty lines for a
number that could depend on something; a plain one arrives as a number), with
the textures, the frames in them, and particles saved in files (`.vsnap_c`: the
35 places around the cover of Abrams' book, each with the bones it goes along
with). The mod's files come first, as for models, so a mod that changes such an
effect shows its own. The textures may come from the game's `core` folder.

*How they play* (`src/lib/effects/`). `steps.ts` has what a step does, one
small function for each name, about a hundred of them; `run.ts` lets an effect
and those in it go on, step by step; `flock.ts` keeps the particles, a list for
each of their numbers; `values.ts` has the numbers that depend on something: by
chance, on age, on a curve, on a point. `player.ts` puts the points where the
bones are with every frame, lets three seconds pass before an effect is first
seen, so that it looks as it does later on, and starts an effect that has ended
over after a second. A step whose name is not known is left out and logged, the
rest plays without it.

Two things were checked against the files, because they cannot be seen in them:
the number of a particle runs from 0 to 1 over the particles there are (the thin
places in the glow's outline then lie on the corners of the book and where the
outline jumps), and a size on the screen is a radius for each unit of distance
(Infernus' embers would be the size of his hand otherwise).

*How they are drawn* (`cards.ts`, `paint.ts`). Cards that face the viewer or
lie as the effect says, trails behind what moves, and ribbons from one particle
to the next. Up to five layers of textures are mixed for each, as the settings
say: which channels count, multiplied or added, one bending the other, a color
looked up by brightness, a zoom that never ends. Light adds up, so all of it is
drawn into a picture of its own that counts light, and that is put over the
model: the model's pixels are taken back to light, the effect is added, and both
go through the same curve to the screen. The page behind the model takes part
too; its colors are known (`LIGHTS`). What is behind the model is found from its
depth, which is drawn a second time into a texture, because the one of the
canvas cannot be read; the same depth gives smoke soft edges where it touches.
A saved picture has no page behind it: there, how bright an effect is says how
much of it covers.

*Glass.* Dynamo's effect is inside his glass head, which the viewer showed as a
white dome. Materials with `F_GLASS` now let through what is behind them, colored
by their own color and more so where one looks along them, with a highlight.
Viscous stays solid: his body is glass as well, with a picture of where, but its
colors have to be seen to be changed.

A file can ask for anything: there are at most 1500 particles in an effect, 200
effects at once, 64 different ones, and 48 MB of textures; an effect that is part
of itself is cut there. When a step fails while it plays, the model goes on
without its effects, and the log says why.

*Left out.* Lights, models and marks on the ground that an effect makes, blurred
glass (refraction), and what needs the game's world: walls, wind, other players.

Tested: six unit tests (names, settings, frames, packed and saved particles, and
a made-up model with an effect in an effect), one for glass, two interface
checks with a made-up effect; 439 of the game's 7,020 effect files played for
six seconds each without a crash or a number that is none; and pictures of seven
of the game's heroes with their real effects in the real viewer (Abrams, Wraith,
Dynamo, Doorman, Frank, Priest, Infernus).

**0.112.0: cloth that swings.** DMM's 3D preview lets cloth swing. DCMM's
showed a hero in the game's animations since 0.91.0, but what hangs on the
hero (a coat, hair, a strap, a chain) did not go along: the bones of a piece of
cloth hang on no other bone and no animation moves them, so a coat stayed where
the model was made while the body ran off inside it.

*What the model says* (`cloth.rs`). The model's `PHYS` block has the game's
setup for it (`m_pFeModel`): points ("nodes"), most of them bones of the model,
some only places between bones. The first ones go where the animation has
them; the others are thrown about. For a node that no animation moves, the
setup names the bones it goes with while nothing swings: one, and others by
parts, each of which takes its part of the way from where the ones before left
the node (the parts rise from one entry to the next in all 304 cases looked
at, as they do when the heaviest bone comes first). Rods say how near and how
far two nodes may be; shapes on bones (bars with round ends, balls, boxes) are
what the cloth stays out of; some nodes stay near where the animation has them,
some above the ground. Four node positions give a cloth bone its turn; a bone
of a chain points at the next one; a bone can lie as a handful of nodes lie
together. All of it was held against the skeletons of 21 hero models: where
the setup starts a bone and where the skeleton has it differ by less than
0.005 units, and each bone's offset from the bones it goes with leads to the
same place.

*How it swings* (`cloth.ts`). The preview does not do what the game does to
the number: the game's solver is not known. It does what such setups are made
for. With every frame each thrown node keeps its speed, falls, and is drawn to
where the animation would have it as hard as the setup says, with its speed
towards that place calmed so that it does not bob. Then, six times over: nodes
stay near where they have to, out of the shapes and above the ground, and the
rods are put right, those nearest to what holds the cloth first; then the rods
four times more by themselves, because cloth that dips into the body a little
looks better than cloth pulled long. Speed is what is left of a node's way
after all that; into a shape it is taken away, and what the rods add to it is
held back (a stiff braid in the body's way would whip otherwise). Three things
came from looking at real models:
- A rod that only keeps two others in a line (a chain's or a braid's
  stiffness) holds softly. Abrams' chain hangs slack between his wrist and his
  book; taken as hard as the rest, its rods cannot all hold, and it never
  comes to rest.
- Where the animation itself has a node inside a shape, the node may be in it
  that far. Vindicta's braid lies across her back as the animation has it, 7
  units inside the shape of her body.
- When an animation starts over, what the body does from its last frame to its
  first is no movement: the cloth is carried along as it hangs. Before it is
  first shown it gets time to fall into place.
A step is as long as the frame, so the cloth is in time with the body at any
frame rate; a long frame is taken in several steps, the body moved bit by bit.
When the animation is held, the cloth goes on falling until it hangs still,
then nothing is drawn any more. The switch in the preview holds it still: it
then goes with its bones only (which is how it looks without any of this:
like a sock on the leg).

*Left out.* Wind, which the setups name, and the air a running hero would
feel (the animations run on the spot); what twists a chain; friction.

Tested: three unit tests for reading the setup, one for the scene; the cloth
of seven of the game's heroes (Abrams, Lady Geist, Wraith, McGinnis, Infernus,
Vindicta, Dynamo) through their own animations, by numbers (no number is ever
lost; with the body still each comes to rest within 3.5 seconds; a step takes
0.5 ms for Abrams' 252 nodes and 1.6 ms for Lady Geist's 615) and by looking
at pictures of the real models in the real viewer; two interface checks with a
piece of cloth on the stand-in model. First on the bench only, with part of the
game's files. Then in DCMM on the test PC, before it was published: Abrams',
Wraith's and Lady Geist's coats and dress hang, trail and open while they run,
nothing tears, and the switch makes them go along stiffly.

**0.111.0: what the tests in the running game showed.** 0.109.0's exe was run against the real game before
it was published: DCMM made its VPK of the game's top bar, the game ran the
script, and the page showed both teams, the clock, the note about the
scoreboard, and after Tab the kills, deaths and assists; back in the hideout and
with the game closed the match stayed as it ended. One thing showed: the two
teams write their lines one after the other, and a point of the chart was taken
after the first, so the lead jumped for a moment when both changed at once. A
point is now taken once the clock has gone on (`LiveMatch::moment`), and how a
match ended is its last point.

0.110.0's exe was run there as well, with a mod made for the test: Abrams'
skeleton without two of its 305 bones, and three idle clips written for that
copy which hold the pose of a knockdown. After "Fix", Abrams lies in that pose,
in one piece, whenever he stands still, and runs with the game's own
animations; the game's log names no clip it could not load. Steam had an update
for the game at that launch: the launch window waited the 18 seconds Steam
took, the game opened with the mods, and DCMM made its VPK again from the
game's new files when the game closed.

**0.110.0: a mod's own animations go along.** 0.94.0 puts the game's own
skeleton in the place of a mod's old copy, and stopped where the mod has
animations of its own: a clip goes by the numbers of the bones, so on the
game's skeleton it would move the wrong ones. DMM carries such clips over; so
does DCMM now (`anim::carry`).

*How.* The old copy says which bone each track of the clip is for. Every track
moves to the place of the bone of the same name in the game's skeleton. A bone
that hangs on the same one as before keeps its numbers bit for bit. One that
hangs on another now (a bone was put in between, or one is gone) is worked out
for every frame from where it stood, and stored the way the game stores it: a
turn in three numbers of 15 bits, a place in 16 bits between the least and the
most of the clip. A bone the clip knows nothing of gets a track that says how
it stands when nothing moves; in a clip that is only added to another one, a
track that adds nothing. The clip keeps its path, and goes into DCMM's VPK
ahead of every mod, next to the game's skeleton.

*Where it stops.* Without the old copy in the mod nothing says which bones a
clip is for: such a mod still needs an update. A clip that is added to another
cannot follow a bone to another place, and clips that sample bones in model
space or have secondary animations are refused (none of the game's own at hand
has either). The health check tries every clip once and keeps the result, so
"fixable" is only said when all of a skeleton's clips can go along.

*The KV3 writer* (`kv3doc`) learned to put other binary data into a block
(`replace_blob`): packed in pieces of 16 KB, each on its own, with the table
of their sizes and its length in the header, as in the game's files.

*The clean-up for 1.0, first part.* No behaviour changes. The manager (3,800
lines) is ten files by topic under `manager/`, the interface's store (2,400
lines) eight under `store/`, and the page styles (6,200 lines) one file per
page under `styles/pages/`; the built style sheet is the same byte for byte.
About 50 exports that no other file used are private, and five functions and
nine style rules that nothing used are gone.

Tested: 521 of the game's own clips (Haze, Abrams, Mo & Krill) carried to a
changed skeleton and back. With the same bones in another order all come back
the same bit for bit. With a bone taken out of the middle, the bones are at
most 0.009 units from where they were after both ways, and the 70 clips that
are added to others are refused, as said above. Unit tests for the three kinds
of change, the turn in three numbers, the binary data, and a mod with a clip of
its own from the check to the VPK; one interface check.

**0.109.0: the live match.** What a match is like right now, only the game
knows, and the bar at its top shows it. DMM reads it there with a script in a
HUD mod; so does DCMM, with a script of its own (`live.js`, 80 lines). It runs
once for each team's part of the bar, looks every two seconds at what the
labels say (hero, name, level, souls, kills, deaths, assists, damage to
objectives, dead, disconnected), and prints one line of JSON when something
changed. In the hideout, where the bar is hidden and lists those who stand
around, it says nothing. With `-condebug` the game keeps that in `console.log`, where
`live::Follower` reads on from where it was. The script changes nothing, sends
nothing, and has nothing that the player does not see.

*What the bar does not know.* Two things only showed in the running game. It
counts kills, deaths and assists only while the scoreboard (Tab) is open, so
the script says whether it is, and the page from when the counts are; before
the first look there are none. Deaths DCMM counts on by itself, as it sees who
lies dead. And souls are written short: a player's 18,846 is "19k", the same
for the team "18k", cut off. A team's souls are its players' together, held
within the thousand that the bar names.

*No mod of the library.* The bar's layout belongs to the game and changes with
its updates, and HUD mods bring their own. So the VPK is made while mods are
applied, of the layout that is in use: the first switched-on mod's that has
one, or the game's. A `SCRIPTS` entry behind the styles is all that is added.
Its name in DCMM's folder holds the checksums of the layout and of the script,
so another layout or a new script makes a new one, and it goes in front of
every mod. It shows in no list and clashes with nothing. The switch is a
setting, off by default.

*The page* (Stats > Live match) asks every two seconds while it is open. The
log holds the whole match, so the chart of the lead is there from the start
even when the page is opened late. After the match its last state stays, also
once the game is closed; one who comes back into the same match goes on with
it (same players, and the clock not further back). Each
thing that can stand in the way has its own words: the game was started without
mods, without its log, or before the switch was turned on.

Tested: in the running game on a map of its own with a practice bot (levels,
souls, a death on each side, the scoreboard, the hideout). Making the VPK of a
layout (also one that has a script already), which layout is used while mods
are switched and the game is updated, numbers as the bar writes them, deaths
between two looks at the scoreboard, a match from its start over a break and
its end to the next one; eight interface checks.

**0.108.0: "Did you know".** DMM points at features with hints. DCMM has twelve
(`lib/hints.ts`), each about one control, with a rule for when it is worth
telling: the load order once two mods clash, several profiles from six mods on.
`components/Hints.tsx` shows one beside its control while nothing else goes on:
no window is open, and nobody has clicked, scrolled or typed for five seconds.
None comes in the first three hours with DCMM, and then at most one in twelve.
"Show me" does what it is about. A click on a control anywhere counts as having
used it, so its hint never comes. One that goes without an answer comes once
more. What was shown is a preference of the window (its local storage).
Tested: two interface checks (place, order, used, ignored, off, started over).

**0.107.0: the Server Picker.** Matches of Valve's games run through relays in
many cities. A game measures the way to each and is put where it is short, so a
city whose relays do not answer drops out. That is how the user's own Deadlock
Server Blocker works, and DMM's picker; DCMM brings both together.

*The list* is Valve's (`ISteamApps/GetSDRConfig`, Deadlock's own first, then
CS2's, which names the same relays), kept for six hours and for when Valve
cannot be reached. Regions come from the names in it, then from the codes; its
positions count only for a place nothing else is known of, and only while they
are right for most of the others, because some of them are known to be wrong.

*A block* is one rule of Windows' firewall per place: outgoing, the place's
relays, and `deadlock.exe` alone. The game brings its own network library, so
what measures the relays is its own process; other games, Steam and DCMM's
pings are not touched. (The Server Blocker's rules are for every program. They
count as blocks, and DCMM offers to write its own in their place.) A rule that
lacks relays Valve has added since, or that names another folder, is marked as
outdated.

*Changing rules needs an administrator, and DCMM has no such rights.* It writes
down what is to be done, starts itself once more with `runas`, which makes
Windows ask the player, and waits. The second copy has no window and opens no
connection. It is given the plan's file and its SHA-256, reads the file once,
refuses a plan that was changed on its way, and looks at everything in it again:
codes of places, public addresses, and a program that is
`<drive>:\…\game\bin\win64\deadlock.exe`. Then it calls Windows' own `netsh`,
found through the registry and not through a variable of the user's. No other
rule than DCMM's and the Server Blocker's can be named in a plan. Whether it
worked is read from the rules themselves, which everyone may read. A rule is
switched off before it is deleted, because Windows sometimes cannot delete one
until the PC restarts, and one that is off blocks nothing.

*The page* changes nothing before "Apply". It says what stands in the way: a
firewall that is off, a game that was not found or is running (a block can drop
a match), a list that could not be renewed. All places closed is refused. Blocks
stay while DCMM is closed; the uninstaller takes them away. Pings are Windows'
own (`IcmpSendEcho`), which need no rights either; those two calls are the only
`unsafe` code in DCMM, in one file. How many matches were where comes from the
Deadlock API, for a connected player.

Tested: the list, its regions, odd entries and wrong positions, reading rules
with ranges and masks, plans for every way a place can stand, and plans that
were changed; five interface checks; and online, on a real Windows, the program
writes rules, writes one anew, refuses a changed plan and takes all away again
(`scripts/firewall-check.ps1`).

**0.106.0: Discord.** DMM shows the game in Discord. DCMM does it with the
player's own entry at Discord (Application ID 1585684090903072890, which is
public). The Discord app opens a pipe for programs on the same PC
(`\\.\pipe\discord-ipc-0` to `-9`; a socket elsewhere): each message is its
kind, its length and JSON. `services/discord.rs` says who it is, then sends
`SET_ACTIVITY` when something changed, at most every 5 seconds, and the same
again every 45 to notice that Discord was closed. No account is signed in to,
no key is needed, and nothing goes over the network from DCMM. Discord itself
loads the two pictures from their addresses: DCMM's logo and the hero.

*Where the player is* (`presence/seen.rs`) comes from the game's
`console.log`, which `-condebug` makes it write: the map it opens, the start and
the end of the queue, the address it connects to (a map of one's own has the
server on this PC), a replay, and the hero whose camera the game sets up, which
is the player's own. The game empties the file at its start; one that is older
than the running game belongs to an earlier session and is left alone. Without
the log only "Playing Deadlock" is known, and Settings offers to switch it on.

*The two lines* are made of texts with `{hero}`, `{map}` and `{mods}`, a usual
pair for each part of the game or the player's own. What is not known goes with
the word before it: "In a match as {hero}" becomes "In a match". Settings shows
the result while typing; the program itself makes it, so both are the same.

Off by default: other people see it.

**0.105.0: layouts of HUD mods.** A mod for the HUD replaces whole layouts of the
game's interface (`panorama/layout/*.vxml_c`). The game's program asks a layout
for its panels by name. One from before an update lacks those that came since,
and what they show is missing, or the game stumbles over it.

*What is compared* (`layouts::parts`). A compiled layout has its tree in the
`LaCo` block. The names of its panels are taken, those of its templates
("snippets"), and those of the panels in a template. DMM compares the names of
the panels and tells all that are not in the mod's, with the remark that some
may be left out on purpose.

*Old, or on purpose* (`layouts::compare`). `data/old-layouts.bin` says on which
day each part came to each layout. It has fingerprints of 6,859 parts in 546
layouts, from 179 versions since August 2024, and no names. The newest part that
a mod's layout has tells how new it is at least: what the game's has of a later
day is news to the mod, what is as old or older was left out by its author. A
layout with less than half of what it could have was cleared out on purpose, and
nothing is said of it. What is not on the list came after it was made.

The list is made by `examples/old_layouts.rs` from the public record of the
game's files that SteamDatabase keeps, where the layouts are text. Of the game's
compiled layouts, 353 were at hand: each had the very parts of its text.

DCMM does not put the new parts into a mod's layout, so such a mod "needs an
update". The results are kept with the others (0.95.0).
**0.104.0: what the test in the game found.** DCMM 0.95.0 and 0.96.0 were tried
in the running game on 24 December 2026 (table at 0.99.0). Put right since:

*The launch window gave up.* Every launch took two minutes on the test PC, and
DCMM stopped waiting just before the game came. Steam's own log (`logs/console_log.txt`)
showed why: `LaunchApp changed task to RunningInstallScript`, a question of
Windows about Steam's service that nobody saw, given up by Steam after two
minutes. `steamlog::LaunchLog` remembers the length of that log at the launch
and reads what Steam wrote since: checking, updating, shaders, installing,
synchronizing, waiting for an answer, starting, failed. The window shows it.
After 5 seconds of installing it says that Windows may be asking for a
permission. After 2 minutes it says that this takes long and goes on waiting,
up to 20 minutes; when the game opens late, it closes by itself. A step that
failed ends the launch. With the window hidden, both messages come as toasts.

*An update of the game during a launch* can put `gameinfo.gi` back, and what
DCMM made out of the game's files is out of date then. So once Steam is done
updating, the mods are switched on and applied again before the game opens.
After any other update they are applied by themselves as well
(`apply_after_update`): before, a repaired mod waited for "Apply".

*Settings without effect.* The game prints flags for each of its settings. Those
with `gameinfo_cannot_override` are not taken from `gameinfo.gi` (127 of them,
`r_shadows` for one), and those with `archive` are saved with the player's own
settings, which count (436, `fps_max`). The names are in
`data/setting-rules.txt`, from the public record of the game's settings. A
performance config marks them "not taken" and "your own counts", and "Without
effect" lists them with those the game does not know at all.

*Files of one's own.* A hero's model makes a mod a skin, however many pictures
for the interface come along; the folders of newer and former models name
their hero (`heroes_wip/abrams`, `engineer`); a VPK gives its name without
`_dir`. Entries from before are looked at again once.

**0.103.0: one list for NSFW.** The store had a button that switched NSFW mods
between shown (or blurred) and hidden, and "NSFW only" stood in the Filters
panel. Now the button opens a list with one choice of three, as asked for:
NSFW Shown, NSFW Hidden, NSFW Only (`NsfwList.tsx`). What is kept stayed as it
was: `filters.nsfw` for "other than the settings say", `narrow.nsfwOnly` for
the third; asking for them only also shows them where the settings hide them.
"Only" is no longer counted on the Filters button, and with "NSFW by their
name" (0.61.0) on it includes those as well.

**0.102.0: the library by hero.** Asked for on 24 December 2026, with the rule:
by the hero category, and by the name ("if there is Silver in the name, then
it's a Silver mod"), because effects and sounds for one hero lie in categories
of GameBanana that name none. `src/lib/heroOf.ts` gives every hero of a mod:
the one it is filed under (category, its files, or the player's choice), and
each whose name stands in the mod's name as whole words, in any case, with
underscores and joined words taken apart (`PurpleGeist_v2`). A part of a longer
name ("Harrow", "Geist", "Krill") counts only where nothing else names a hero,
and ordinary words (lady, grey, king) never do. So a mod can be listed under
two heroes. The list names only heroes with a mod, with their number, and has
"No hero" at the end.

**0.101.0: two skins, with a warning.** Asked for on 24 December 2026: "a button
that enables 2 mods, but warns that they might be conflicted", and then to have
several skins per hero (0.65.0) on by default. Older copies have that setting
saved as off, because every save writes all settings; that was the default and
no choice. So the setting has another name in the file now (`skinsTogether`),
and starts as on everywhere.

*The question* (`SkinsTogether.tsx`) comes wherever a skin is switched on while
its hero has another one on: the hero's window and the library, where until now
a plain "Swap or keep both" was asked. `Manager::skin_overlaps` compares the
file lists of the VPKs in use: files both change with different bytes, the 3D
models among them, and how many files only one of them has. With no such file
it says that nothing should get lost. Otherwise it asks which of the two counts
there, the new one unless told otherwise: on top it moves right above the
hero's other skins in the load order, else right below them (`add_skin`). Where
the one that counts changes everything the other one does, it says that nothing
of the other would be left to see. "Only the new one" is the old swap.

In the hero's window two skins that are on and clash are named below the list,
with what the game shows, and a button turns that round.

**0.100.0: download all.** Asked for on 24 December 2026 with a picture of a
mod with 13 files, each with its own button. In the list of a mod's other files
the button takes the current files whose row says "Download": not archived
ones, not the newer upload of a file the mod holds (that is an update), not
what another entry has or what is on its way, and no `.rar` in a build that
cannot open it. It appears from two files on and says how much it is. They join
the mod like single ones: what clashes with a VPK in use arrives switched off.

On a mod's page in the store the button beside the tick boxes was dead until
something was ticked; now it reads "Download all" there.

**0.99.0: update channels.** Asked for on 24 December 2026, after a day with
seventeen versions: every copy got each of them. A copy now follows Stable
(finished versions that were tried in the running game) or Experimental (every
version). Nothing goes to Stable before everything on the list is done; that
version will be 1.0.0. Until then 0.99.0 is followed by 0.100.0 and so on.

- A channel is a version file of its own beside the other: `latest.json` for
  Experimental, as before, `stable.json` for Stable. Both have the same form, and
  Stable announces an installer that is on the branch already. The signature
  covers version, checksum and size, not the channel: whoever could write to
  the branch without the key could at most announce a signed newer version as
  Stable.
- `Settings.update_channel`. A settings file from before 0.99.0 has no such
  line and means Experimental: those copies got every version, and nothing
  changes for them. New copies start there, too, also after 1.0.0: Stable is
  for those who choose it.
- Older copies cannot be sent to Stable from outside: they know `latest.json`
  only. So the first Stable version has to be one that knows channels.
- Another choice is looked at right away. When it is made during a check, the
  check goes round once more. A download remembers its channel
  (`Pending.channel`); an Experimental one is dropped when Stable is chosen,
  before a check and at the start, where it would be installed. The other way
  round it stays: what is Stable went through Experimental.
- There is no way back to an older version: a newer copy may have written its
  files in a way the older one does not read. Settings says that the copy is
  newer than Stable and stays.
- `make-update.sh … stable` writes the second file, `downloads.sh` the
  branch's README with a link to both.

*A copy that seemed stuck.* The same day somebody's DCMM was still 0.60.0 when
0.97.0 was out. Its own updater works (its live test, run again from that
version's source, fetched and verified 0.98.0): a copy looked for a new version
20 seconds after it was opened, installed it at the next start, and said so
only in small print at the bottom. Opened for a moment once a day, it was
always a day behind, or never got that far.

*When it looks now*, as its player wants it: when DCMM is opened (after 2
seconds), when Deadlock is opened, when Deadlock is closed and when DCMM is
closed. There is no timer, and a check that failed is not repeated before the
next of these. `services/game_watch.rs` sees the game come and go, looking
every 10 seconds in the backend: the interface asks only while its window can
be seen. It tells the crash check as well.

*Closing.* `updater::before_closing` holds the closing back in a copy that
installs its updates. The window is hidden at once, a check that is running is
waited for or one is made, and then DCMM ends, after 2 minutes at the latest.
So whatever is out when DCMM is closed is there at the next start, also after
a visit of three seconds. Started again in that moment, DCMM shows its window
and stays (`opened_again`). The installer itself still runs at the start and
not while closing: a PC that is switched off right after would interrupt it.

A bar under the title bar says which version is ready, with "Restart now" and
"Later". A version that is downloaded goes on being offered while DCMM looks
for a newer one, and when that fails.

Tried in the running game on 24 December 2026 (Windows 11, Deadlock 6956 and
6957, DCMM 0.95.0 and 0.96.0), in the hideout, the sandbox and a map started
locally, without a match:

| What | Seen |
|---|---|
| Launch options and the console log (0.52.0) | the game starts with them, 3 seconds after the button; `console.log` is written |
| The bar while Steam updates the game (0.54.0) | two real updates |
| Crash check (0.55.0) | a real crash without mods, named as such; one with mods |
| `+map` (0.75.0) | the game's own map opens; `hero_testing` crashes the game this way, also without mods |
| A pattern and a hidden part (0.82.0, 0.85.0, 0.90.0) | Haze with a striped shirt and no backpack |
| Pictures of one's own (0.83.0) | hero selection and top bar |
| Ability effects in blue (0.86.0) | dash, ultimate, gun and flames; the glow of the body stays |
| An old list and two lists together (0.88.0, 0.89.0) | two heroes' health from two mods, one made for a list of September |
| A skin of 2024 (0.92.0) | runs, shoots, camera right |
| Skins for former models (0.93.0) | Abrams, Dynamo, Infernus, McGinnis, Sinclair |
| An old copy of a skeleton (0.94.0) | Abrams stands, walks and holds his gun |
| A followed mod and "Restart Deadlock with it" (0.96.0) | the new build is in the game |
| The live match (0.109.0), on 25 December | both teams, the clock, kills and deaths after a look at the scoreboard, the hideout, the game closed |
| A mod's own animations for an old skeleton (0.110.0), on 25 December | Abrams in the pose of the mod's idle clips, in one piece; he runs with the game's own |
| An update of the game in the middle of a launch, on 25 December | the launch waits, the game opens with the mods, the fixes are made again afterwards |

Found there and put right in 0.104.0: the launch window gave up while Steam
still installed something; three skins without a hero; a painted skin with
pictures filed under HUD; repaired mods that waited for "Apply" after a game
update; and settings of a performance config that the game does not take from
`gameinfo.gi`. Sounds were not heard by anybody yet.

**0.98.0: fonts of mods.** The game's interface takes its fonts from loose
files in `citadel/panorama/fonts`, and of those only the ones that the list
`fonts.conf` there lets in. A font in a VPK does nothing by itself, and one that
lay beside the VPK in the download was left out by DCMM so far. DMM copies
`.ttf` files into that folder after a question.

*Which fonts.* `.ttf` and `.otf` files under `panorama/fonts` in the VPKs of a
mod that are in use, and all that lie beside the VPKs in an archive or a chosen
folder. The latter are kept in the mod's folder (`fonts/`) and listed in the
library. Each must start like a font and have a plain file name. The names a
font gives itself are read from its `name` table.

*In the game* (`fonts::Folder`). After the mods were placed, the fonts of those
that are on are put into the folder, the upper mod's first where two have one of
the same name. A font of the game with that name is kept in
`panorama/.dcmm-fonts/originals` and comes back with the mod being off, or when
the game is started without mods. What was placed is in `placed.json` there,
with sums of the bytes: a file that an update of the game changed in between is
the game's, and is never taken for a mod's. Everything is saved after each file,
so nothing of the game is lost when something stops halfway.

*The list.* A pattern in it is the name of a file, as the game's own comment
says; DCMM adds that and the name of the family, in a section of its own that is
taken out as a whole. The rest stays byte for byte. An update of the game brings
its own list again: that counts as a change that is not in the game yet, like a
mod that is missing there.

When fonts cannot be put in, the mods go into the game all the same, and the
mod's page says why.

**0.97.0: pictures of skins that have none.** A mod that was added from a file
has no picture unless one was chosen. As in DMM, one is made of its 3D model.
The window does it with the 3D preview (`src/lib/covers.ts`): the mod's hero, of
the files that are in use, in the first of the poses that the preview starts
with, on a canvas out of sight. The animations of a hero are several hundred,
so only these poses are looked for (`preview_moves` with `only`).

*When.* A few seconds after the start, one mod after another, while Deadlock is
closed, the window is seen and no 3D view is open. Each drawing takes a
graphics context and gives it back at once, as a window may only have a few. A
mod nothing can be drawn of is remembered with its state, so it is not tried at
every start; without WebGL no more are tried. "Make pictures of skins that have
none" in the settings switches it off.

*Where.* The pictures are a cache (`cache/covers/<mod>@<state>.jpg`, about 20 KB
each) and not part of the library, because every change of the library is saved
and sent as a whole. The state is a mark of the time of the last update and the
files in use: another variant gets a picture of its own. Of a mod the last six
stay; those of mods that are gone are deleted at the start.

**0.96.0: making mods.** DMM has a page that watches the VPK an editor
exports. Here it is one for everything that is being made: the page "Making
Mods" follows a VPK, or a folder with compiled files as the game's tools fill
one (`citadel_addons/<name>`), for a new mod or one that was added from a file.

*What goes into the mod* (`follow::look`): of a folder what the game reads,
which are compiled files (`*_c`), texts in `resource`, `scripts` and `cfg`,
fonts, and maps. Sources, the tools' own files and hidden ones are left out and
counted. The files are packed into a VPK in the temporary folder; a VPK that is
followed is taken as it is, with its numbered parts.

*When.* Every two seconds the names, sizes and times of the files are looked at
(`follow::mark`), or less often when that takes long: at most a tenth of the
time is spent on it. A state counts once two looks in a row have seen the same,
because until then something may be writing. It is compared once more after
packing. What cannot be read is told with its reason, and is tried again when
it changes; the last good build stays in use. While Deadlock runs a new state
waits, because the game has the files open that would change; "Restart Deadlock
with it" closes the game, after a question, and starts it with the new build.

*In the library* a build takes the place of the last one (`take_build`). The
mod keeps its name, hero, notes, place and being on or off. Builds are not kept
as versions to go back to, or a day of work would fill the disk. What is
followed is in `store/follows.json`, with the last 20 builds.

DMM can also swap a skin in the running game ("next-match skins"), and its live
test builds on that. DCMM does not touch the running game.

**0.95.0: files a mod needs.** A compiled model lists the materials it names, a
material its textures, an effect its parts (`RERL` blocks). The game looks for
each in the mods that are on, then in its own archive, then in the engine's
(`game/core`). `needs::of` lists what the files of a VPK name that is not in
the VPK; what the game does not have either is lost.

*What is not said.* The game's own files name some that do not exist: of those
that could be read here, 9 of the models, 5 of the materials and 2 of the
effects lead nowhere, with the engine's archive counted in. So a file that the
game's own copy names as well is left out. The animations of a model are looked at
together with the model (0.92.0). Without the engine's archive nothing is
said, because then it cannot be told of many. Of the two real skins at hand,
one of 2024 and one of August 2026, no file is lost but the old animations.

*Who has it.* A file in another mod that is on is there. When a mod that is off
has it, the page of the mod in need names that one and switches it on with a
click; the badge is "Needs another mod" when this is all there is. Else the mod
"needs an update". DMM warns about lost files, too, but does not look into the
mods that are off.

*Kept between starts.* To check a library, DCMM reads each hero model whole,
several MB each, and that at every start. What was found out about each VPK is
now kept in `cache/health.json`, with the size and time of the VPK and of the
game's archive, and is only found out again when one of those is another one.
The rules have a number (`RULES_VERSION`); with other rules everything is
looked at again. With 30 skins the library took 3 seconds at the start without
it, and under one with it (on two cores).

**0.94.0: old copies of skeletons.** The third of DMM's repairs for old models.
A skeleton file (`.vnmskel_c`) lists a hero's bones, and a clip
(`.vnmclip_c`) says for each bone in this order how it stands. The two go by
numbers, not by names. Skins that were compiled from a decompiled model often
bring the skeleton along. When Valve adds a bone in an update, all clips of the
game are for the new list, and with the mod's old copy they move the wrong
bones.

*Found* by reading both files: other names, another order, or bones that hang
on others (`Skeleton::takes_clips_of`). What else is in the file does not
count; the masks, for example, are by name.

*The fix* puts the game's own file into DCMM's VPK, as it is. A model in the
mod that names this skeleton was made for the old one, so its bones are hung
where those of the game's model hang now, as for old skins (0.92.0). For a skin
without a skeleton of its own that is not done: when its bones hang elsewhere,
its author may have wanted that.

*Animations of the mod's own* are for a number of bones as well
(`anim::made_for`). When that is not the number of the game's, or they were
made for the mod's copy, the mod "needs an update": giving it the game's
skeleton would only move the fault to them. DMM can carry some clips over by
finding out the order of the old bones; DCMM cannot yet.

The 3D preview takes the skeleton with as many bones as the clip has, so such a
skin is shown as it looks with the fix. Tried with copies of the game's own
skeletons with bones left out; no real mod of this kind was at hand.

**0.93.0: skins for a hero's former model.** What was left of DMM's repairs for
old models, second part. The game's list of heroes names the model of each
(`m_strModelName`). When Valve makes a hero anew, the new model gets a place of
its own: Abrams was `heroes_staging/atlas_detective_v2` until February 2025 and
is `heroes_wip/abrams` since. A skin for the former model changes a file that
nobody reads any more, and does not show at all.

*Which models are former ones.* `heromodels.rs` has every place a hero's model
was at in the 137 versions of the list since August 2024 (SteamDB publishes
them): twelve heroes had 13 former ones. The present places are in there as
well, so a skin for one of those is recognized when that hero gets another
model, too. Heroes that were not finished had the model of another one; that is
left out. Where the model is *now* comes from the installed game's own list, so
nothing has to be updated for that. A mod that has the present model as well
needs nothing.

*The fix* is that of 0.92.0, against the present model instead of one at the
same place, and the result goes to the present one's path in DCMM's own VPK. An
animation file the former model names may still be in the game, but it is for
that model, so only the files the present one names count (or the mod's own).
Materials keep the paths the skin names; the mod's own files answer for those,
or the game's old ones, which are still there for nine of the twelve heroes. If
the body does not fit (`rig::stretched`), the mod's page says why.

*Who wins.* The fixes VPK lies ahead of every mod, so a skin put there would
win over a skin for the present model that is higher in the load order.
`Checker::plan` therefore goes by the place a model ends up at: the first mod
in the order that has or gets the hero's model there keeps it. The list of
conflicts counts that place, too, and so does the search for the mod a crash
report speaks of.

DMM has this repair as well, and a player confirmed there that a gold Pocket
made for the former model shows and moves in the game. The rest was tried with
the game's own former models of nine heroes, put into a mod: all nine are
recognized, made and drawn in the present animations. Not seen in the running
game with DCMM's files yet. Mods that only have textures or materials for a
former model still do nothing.

**0.92.0: old skins get the game's animations.** What was left of DMM's
repairs for old models, first part. With the update of 22 January 2026 Valve
took the heroes' old animation files (`.vanmgrph`) out of the game; the game's
file lists of each version, which SteamDB publishes, show when which file came
and went. Since then a model names animation graphs and a skeleton in its
`DATA` block (`m_animGraph2Refs`, `m_vecNmSkeletonRefs`). A skin from before
names neither. DMM's documentation reports what that looks like in the game:
no animations, the hero slides over the ground, and the camera is stuck.

*What is missing* is found by putting the skin beside the game's own model at
the same path (`revive::compare`): the names of the animations (or names of
files that neither the game nor the mod has), blocks of the settings text (the
camera, the muzzles, footsteps, the health bar, how a hero turns), and points
in the meshes, such as the two the camera turns around. The game's model is
only read when the skin's own file leaves something open (`is_whole`).

*Whether the animations fit.* They are for bones by their names, and set how a
bone stands on the one it hangs on. So the skin's bones that the animations
move have to hang on the same ones as in the game's model, and Valve changed
that for many heroes: Abrams' hips hang on the first bone now, his gun on two
new ones. `rig::build` puts the bones of the skin together anew: each hangs on
what it hangs on in the game, bones that are missing for that are added, and
where a bone is stays the same. A hero's body may have been made anew, too.
What counts then is not the pose it was built in (Dynamo's old model holds his
arms out, the new one lets them hang), but whether the joints are where the
animations expect them. `rig::stretched` puts the skin's bones where the
game's are and measures how much longer the edges of its surface get. The
heroes Valve remade give 0.1% to 0.6% of their height for 99 of 100 edges and
look right; above 1.2% the mod "needs an update", and its page says so.

*What is changed* (`revive::revive`), in the copy in DCMM's own VPK only:

- the two lists of names are taken from the game's model, and the graph files
  that are gone go from the settings text and the list of files;
- settings blocks the text lacks are added at its end, and single settings in
  the block about the hero; what the mod has set itself stays;
- the bones, when some hang elsewhere or are missing: the seven lists of the
  skeleton, and the table that says which bone of the model a mesh means;
- points that are missing are added to every mesh. In all files of the game a
  mesh lists the bones its points hang on, behind those its shape hangs on, so
  they are added to its list and to the table, where the bones of the
  hitboxes follow. The points on the first bone (camera, aim, zipline) become
  the game's own, because their turn changed twice since 2024; those only the
  mod has are turned along;
- blocks in KV3 version 4 are written as version 5, the one the game's files
  are in, because values taken over can be of a kind version 4 does not know.

Shape, looks and materials stay: the finished file is read again, and it is
only used when nothing is missing any more, every corner hangs on bones of the
same names, and those are where they were. Skins that have animations but lack
the camera's settings, its points or any footsteps get those as well.

*In the 3D preview* such a skin is shown in the animations of the game's own
model when they fit, and a line says that it has them only with the fix.

Tried with two real skins of Haze. That of December 2024 lacked all of it (6
blocks, 21 points, one bone) and was compared and made in 60 ms; in the real
program it stands in the pose of the hero selection and hangs on the zipline.
That of August 2026 lacks nothing of this and is treated as before. The game
still has the former models of nine heroes (Infernus, Lady Geist, Abrams,
Wraith, McGinnis, Dynamo, Ivy, Pocket, Sinclair). All nine could be given what
the present ones have; up to 14 bones hang elsewhere then and 18 are new, the
tables agree with the meshes and hitboxes, and drawn in the present animations
they look right. The headers and buffers of the new blocks have the same form
as the game's. Not seen in the running game yet.

The preview matches bones without regard to capital letters now: 63 of the 167
bones of Mo & Krill are written differently in his model and his skeleton.

**0.91.0: the 3D preview moves.** DMM's skin workshop shows a model in some of
the game's animations. DCMM shows all of them that belong to the hero, in the
normal 3D preview, too.

*The files.* Deadlock keeps an animation in a clip (`.vnmclip_c`; 13,019 of
them) for a skeleton (`.vnmskel_c`; 107). A model names its skeleton
(`m_vecNmSkeletonRefs`). A clip has a track for each bone of the skeleton:
what does not change is said once, the rest stands in every frame, a turn in
three numbers of 15 bits (the largest of the four is left out and follows from
the others), a place in three of 16 bits within a range, a scale in one. The
frames are a binary part of the KV3 block, which `kv3::read_whole` reads now,
packed with LZ4 in pieces that refer to each other, with Zstandard, or not at
all.

*From a clip to the screen.* `anim::poses` puts the bones of a frame together,
gives the model's bones of the same name their place, and lets the others (120
bones in Haze's model, 98 in her skeleton) keep theirs on the bone above them.
For each frame and bone the window gets one matrix that takes a vertex from
where it was made to where it is then, and the graphics card does the rest: up
to four bones move a vertex (`mesh::hang`; with eight the four heaviest
count). Between two frames the matrices are mixed.

*What is offered.* `moves::list` looks through the hero's folder for clips
that are for the model's skeleton, leaves out those that are only added to
others (aiming up and down), and takes a mod's own version first. The names
are the same for nearly every hero, so `src/lib/moves.ts` has labels for the
common ones and sorts what only this hero can do under "Abilities". The first
one is the hero selection's pose. The last choice holds for the next model.
With "Reduced" movement nothing moves by itself, and while colors are picked
or parts chosen the model stands still.

Cloth and hair that the game lets swing hang as they were made, and there are
no effects.

Tested: every clip at hand (1,872 of them, 537 with their skeleton) can be
read in all of its frames; the pose a mesh was made in, as the skeleton gives
it, is the one the game's file has (661 bones, at most 0.0004 units off); Haze
in the real program in several animations. Unit tests for turns, bones that
hang on each other, packed binary parts and the list; interface checks with a
made-up model that runs, holds still and remembers its pose.

**0.90.0: patterns on skins.** DMM has "patterns" for its recolored skins (a
list of effects that are painted onto the texture as a flat picture, without
showing them first). In DCMM a pattern takes the place of the new color of a
change: `Change::pattern` with its kind, one to three more colors and a size.
The shadows and folds of the old color stay, as with a single color.

*Where a pattern lies.* It belongs to the model and not to the texture:
`pattern::at` says for a place in the model's space which two of the colors are
there and how far it is from one to the other. So stripes go on from the coat
to the trousers, and the pieces are as large on the arm as on the back. When a
texture is saved, each of its pixels needs the place it is on:
`ground.rs` draws the model's triangles flat onto the texture, with a rim of
eight pixels around each piece, because the game mixes neighboring pixels.

*Pieces that share a spot.* On real models that is the rule. Measured on the
heroes at hand: 85% of the body texture of Haze lies on two places, 100% of
the head of Vindicta, 17% of the body of Dynamo. One pixel can only have one color, so
one piece has the spot (the one furthest in a fixed direction, mostly the
left side) and lends its place to the others. The preview gets these lent
places for each vertex (`groundsAt`) and shows the pattern as it will be
saved. If more than a fifth of a model is there twice as in a mirror,
everything is mirrored, or the pattern would break off where a sleeve that is
there twice meets a coat that is not. If more than a fifth of a texture still
shows another piece's place, or there are more than three layers of pieces on
it, the texture counts as a sheet by itself and the pattern lies flat on it
(strands of hair, the strips of metal on guns). A piece of cloth that is
repeated every few units has no room for a pattern and gets its first color.

*Tiny textures.* The color of most guns and of much else is one plain color in
4 x 4 pixels. For a pattern such a texture is made larger: 16 pixels for each
unit of the model, at most 2048 on a side. The smaller sizes of a texture are
the larger one seen from further away wherever a pattern is.

*Two programs.* The preview works the pattern out for each pixel on the
screen (`src/lib/patterns.ts`), the saving side for each pixel of the texture
(`pattern.rs`). Both use the same whole-number arithmetic for what looks
random. The examples in `tests/fixtures/recolor.json` (160 places for each of
the twelve patterns) are written by the Rust side and compared by an interface
check. The small pictures of the patterns in the panel come from the same
drawing program.

Effects of abilities have no place on a model; there a color stays a color.
A pattern on a hero's pictures lies flat on them, as on a model as tall as the
picture.

Tested: every pattern uses all its colors; what a pixel gets, in every size of
a texture; lent, mirrored, repeated and shared pieces; a scene with two
sleeves; an interface check that chooses a pattern, its colors and its size,
saves the skin and opens it again. On the real Haze the picture before saving
and the one of the saved skin were compared, with two patterns on three
colors: 93 of 100 pixels of the model are the same, and the others lie where
one color of the texture goes over into another. Not tested: a skin with a
pattern in the running game.

**0.89.0: several mods that change the same table.** The game reads the first
copy of a table it finds, so of two mods that each give a hero another model
only one works. Since DCMM knows what each mod changed itself (0.88.0), it can
put these changes onto the game's table one after the other
(`tables::merge` takes several mods; where two are about the same value, or
one is inside what the other replaces, the one earlier in the load order
counts). The result goes into the fixes VPK, also when no copy is outdated.

DMM does this for every mod without asking. In DCMM it is a setting
(`combine_tables`, off for now, because no list DCMM wrote was tried in the
running game yet), offered where it matters: a conflict now says which of the
game's tables both mods have and whether the losing mod changes something the
other does not (`Conflict::tables`), and the mod's page has a button for it.
A conflict that is only about such tables counts no more once they are put
together. A mod set to its original files takes no part; if it is the first
one, its copy stays the one the game reads. An outdated copy takes part once
the mod is to be fixed.

**0.88.0: old copies of the game's tables.** The next part of the fix for mods
made before a game update (0.25.0). A mod that gives a hero another model or
an ability another effect ships a whole table, `scripts/heroes.vdata_c` or
`scripts/abilities.vdata_c`; in the game it replaces the current one, with all
its new heroes, items and values. Unlike with text, old values matter here: a
model path or an ability's name from last year points to nothing. So DCMM has
to tell what the mod changed from what is only old in its copy.

For that it knows what the tables held in earlier versions (`oldtables`):
`data/old-tables.bin` has the fingerprints of every change in 84 tables
through 946 versions of the game since August 2024: this value stood in this
place until that version, this came, that went. It is made by
`examples/old_tables.rs` from the public record of the game's files that
SteamDatabase keeps (GameTracking-Deadlock), and holds numbers only: 40 bits
for a place (the names that lead to it), 20 for a value. The changes are
sorted by place and written bit by bit, 455 KB in all. Parts that the game's
makers generate anew for every version (item popularity, item draft) are left
out; they always come from the game. The record's text form has six digits
after the point, so numbers are compared with as many.

A copy is from the version most of these changes agree with; of an untouched
copy, all do. Then every difference has a reason (`tables::compare`): the
value is that version's (old), it came or went since (old), or it is the
mod's own. `tables::merge` takes the mod's own changes over into the game's
current table (`kv3doc::Doc::take`), adds the pictures they need to the list
of other files (`RERL`), and leaves out the block that says where in Valve's
source each value stood (`FLCI`), which has one entry per value. What comes
out is read again, and nothing but these changes may differ from the game's
table. A change that points to a model, effect or material that is neither in
the game nor in a switched-on mod is left out: such a file went with an
update. A copy that lacks more than a tenth of the rows is taken for a part of
the table, so that nothing is removed by mistake.

Versions that come out after a release of DCMM are noted on the user's
computer: at each new `ClientVersion` in `steam.inf` the game's tables are
read (0.7 s) and compared with those seen last, which are kept in `tables/` in
the data folder. If versions were missed in between, DCMM does not take
missing values for removed by the mod.

Checked with 476 old versions of the six large tables taken as a mod's copy
(all of five tables, every fifth of the abilities): the right version was
found each time (or one with the same content), and no value was wrongly held
for the mod's. With made-up changes on top of random old versions, 9,640 of
9,644 changes were found again and one too many; the four missed ones are
values that had been taken out of the game and put back in between. The lists DCMM writes were read back by the real program with
two such mods, and differ from the game's in exactly the mods' changes. In the
running game this was not tried yet.

**0.87.0: a mod as one VPK.** DMM's Mod Foundry saves what it made as a file.
In DCMM every mod can be saved so (`vpk::join`): the VPKs that are switched on
become one, and where two have the same file the first one's is taken, as the
game does. The bytes are copied piece by piece with their checksums, so the
size of a mod does not matter; more than 4 GB do not fit into one VPK and are
refused. The file is written beside its name first, so nothing half-done is
left. Tested: three VPKs, one with its files in a part beside it, and what is
missing; one interface check; a mod with colored effects saved by the real
program and read back.

**0.86.0: colors of ability effects.** DMM's Mod Foundry paints all effects of
a hero as one part. DCMM has a window for them, with the abilities apart.
- **Which effects** (`core::herofx`): as with the sounds, the game says so. An
  ability names its effects (`scripts/abilities.vdata_c`), an effect lists the
  ones it starts. The folders `particles/abilities/x` and
  `particles/weapon_fx/x` belong to the hero that can be played whose
  abilities name most in them; only effects in the hero's own folders are
  changed. What lies there and is named by nobody is started by the game's
  code: it goes to the ability whose effects begin with the same words, else
  to "Other". Folders of items and those every hero uses belong to nobody.
- **Which colors**: an effect's file gives them as whole numbers in a few
  fields: at the start, between two by chance, along its life, at its end, for
  the drawing, and as a table that colors a gray picture. A color that is
  given but not used is left out of the list. Two things are never painted: the
  black of an effect that only adds light, because that means "nothing here",
  and the grays of a color table. An effect that draws something without
  naming a color is white; when white is changed, it gets a color.
- **What they show**: materials and pictures that carry the hero's name are
  painted along (tints of a material, and pictures that have a color at all).
  Most pictures of effects are gray and shared by many, so they stay.
- **One hue for everything** (`Shift.one`) is new in all three copies of the
  color change, and there for skins, too. "Everything in one color" works out
  hue, strength and brightness so that the main color becomes the chosen one.
- **The window** (`HeroEffects.tsx`) shows each effect's colors before and
  after, and an impression of all of them as lights in the dark. That is no
  picture of the effect: how it moves is only seen in the game.
- **Files as the compiler lays them out**: a file written by DCMM now starts
  its list of other files where the game's own do. Over 6,000 files of 23
  kinds are the same byte for byte when written again without a change.
Tested: all 6,181 effects at hand painted and read again (only colors differ);
the lists of 44 heroes; making, changing and refusing in the library; four
interface checks; and the whole program on Linux with Haze's effects. **Not
tested: such effects in the game.**

**0.85.0: hiding parts of a model.** DMM's Mod Foundry has eyes beside a
skin's materials; DCMM adds a third tab to the 3D preview.
- **What a part is** (`core::hide`): a model is drawn in pieces, each with a
  material and a number of corners. All pieces with one material are a part.
  Setting the number of corners to 0 takes a piece out of sight, in every
  level of detail; its shape stays in the file. In Haze's model four numbers
  change and nothing else. In the 27 hero models at hand no material is used
  from afar only, so nothing hidden comes back at a distance.
- **Older models** keep their description in KV3 version 4, which `kv3doc`
  can change now, too.
- **By the model's own names**: a look can dress a part in another material,
  so the scene also carries the one the model names (`wears`), and the part is
  hidden by that in every look.
- **In the window** a part is found the way a color is: a few pixels around
  the pointer are drawn with the number of the part, once a frame while the
  pointer moves. The part pointed at is lit up, and drawn a second time where
  something is in front of it, so that a backpack can be found from the front.
  A hidden one is shown as a shade while its row is pointed at.
- **The skin** is made as one with other colors is, and can have both. The
  changed model lies in the same VPK as the painted textures, and is always
  made again from the model underneath. The whole model cannot be hidden.
- See-through parts (hair, glass) had a dark rim in the preview where nothing
  was behind them: the picture is now made with its colors times the opacity.
Tested: every part of some 190 models of the game hidden on its own and the result
read again (598 parts; the others keep all their triangles); version 4 of KV3
against 899 blocks of the game; making, changing and refusing in the library;
three interface checks; and the whole program on Linux with Haze. **Not
tested: such a skin in the game.** A skin with hidden parts holds a copy of
the model, so after a game update that changes the hero it needs the same care
as any other skin with a model (see 0.25.0).

**0.84.0: sounds of your own for a hero.** DMM's Mod Foundry replaces, mutes
and turns up the sounds in a skin, one clip at a time. DCMM starts from the
hero.
- **Which sounds** (`core::herosounds`): the game says so itself. An ability
  names the sound events it is heard with (`scripts/abilities.vdata_c`), an
  event names the files of which it plays one, and the events of a hero stand
  in one script. The list of heroes also names a script for each hero, but
  often that of the hero it was copied from, so the script is found by what
  the abilities use. An event goes to the ability that names it, or to the one
  that names others with the same beginning (`Haze.SleepDagger...`); the rest
  is weapon, melee, steps, voices, or "Other". Sounds that are heard at the
  same time (`track_2`, the echo after a shot) are entries of their own.
  Names of abilities and the text of voice lines come from the game's English
  text files. Where else a file is heard (other heroes, items) is shown.
- **The files** (`core::sounds`, `core::mp3`): the game's are all MP3 at
  44100 Hz with one or two channels. The new sound goes into the game's own
  file, which keeps its number of channels and whether it repeats. An MP3 that
  nothing was changed in and that fits is stored as it is, without its tags;
  anything else as plain 16-bit samples, which the engine also takes. Silence
  is an MP3 with empty frames, as long as the sound was. The curve of how loud
  it is over time, by which the game moves other things, is worked out again
  the way the game's compiler does it.
- **KV3 that can grow** (`core::kv3doc`): until now DCMM changed values only
  where they lay. This keeps how each value was stored, and writes a block
  nothing was changed in with exactly the same buffers and counts.
- **Loudness** (`heroSounds.ts`) is measured as in ITU-R BS.1770, over the
  loudest fifth of a second. Where a sound would get louder than it can be, it
  is turned down for that moment instead of being cut off.
- **To the backend** the sounds go as one block of bytes, not as text.
Tested: the MP3 reader against all 10,914 sounds in the parts of the game's
archives that were at hand (each has as many samples as its file says), 272 of
them put together again (every value the same, the loudness curve within
0.02), the KV3 writer against 27,000 blocks of the game; the list for the 42
heroes of the game; making, changing and refusing in the library; six interface checks;
and the whole program on Linux with those archives: a mod with 303 sounds of
Haze, measured with ffmpeg. **Not tested: such a sound in the game.**

**0.83.0: pictures of your own for a hero.** DMM's Mod Foundry has a tab for
hero cards; DCMM has a window for all pictures of a hero.
- **Which files** (`core::heropics`): the game's list of heroes names each
  hero's pictures (`m_strIconHeroCard` and six more), so new heroes and odd
  file names (Lady Geist's are called `spectre`) need no table here. The
  4K backgrounds (37 MB each) and the names (drawings, another kind of file)
  are left out.
- **The files** are plain pixels (blue first, straight opacity), 280 x 380 in
  nine sizes for a card down to 50 x 50 for the map. The new one is written
  into the game's own file: every size, the 32 x 32 stand-in and the average
  color, which these files keep of the plain numbers and not of light.
  Writing the game's own pictures again gives the same pixels and header.
- **In the window** (`HeroPictures.tsx`) a picture fills the frame at first, a
  tall one with its upper end, and see-through edges are cut off. What is on
  the stage is what is sent, pixel by pixel.
- **The mod** holds one VPK and remembers which pictures it has
  (`InstalledMod.pictures`). Changing it keeps those that are not touched, and
  any can go back to the game's.
- **With changed colors**: "the same colors for the pictures" paints them with
  the same changes (not with those meant for one part of the model) into the
  skin's own VPK.
Tested: the writer against seven pictures of the game; making, changing and
refusing in the library; four interface checks that look at the pixels in the
frame and in the request. **Not tested: such a picture in the game.**

**0.82.0: other colors for a skin.** DMM's Mod Foundry paints a skin's body
and weapon. DCMM changes colors: "this one becomes that one", up to twelve of
them, and hue, strength and brightness of all.
- **The change itself** (`core::recolor`) works in OKLab, with a color's hue
  and strength taken in relation to its lightness. That way a cloth in shadow
  is the same color as in the light and changes with it, while leather or
  skin of a similar brown stays. Grays, which have no hue, are told apart by
  their lightness. How far around a color others change with it is a slider.
- **Three copies, one result.** The window draws the change with its own
  shader (`lib/recolor.ts`, `PAINTER`), so that every move of a slider shows
  at once, and works out swatches in TypeScript. Examples written by the Rust
  tests (`tests/fixtures/recolor.json`) are compared with both in an interface
  check. On the real model of Haze the window and the painted textures differ
  by 0.03 of 255 on average.
- **Picking**: a click that did not turn the model draws a few pixels around
  it once with the plain colors of the textures and once with the numbers of
  the materials. The model's main colors are counted on its triangles, by the
  area they cover.
- **Painting a texture** (`core::repaint`): every stored size is unpacked,
  painted and packed as BC7 again (`core::bc7`, written from the published
  description, modes 6 and 5). Blocks nothing changed in are copied byte for
  byte. The tiny stand-in picture and the average color in the header follow.
  A 4096 pixel texture takes three seconds on two slow cores; measured on the
  game's own textures the packed picture is 52 to 54 dB from the wanted one.
- **What is painted**: the color textures the model wears in any of its
  looks, if they come from the mod or belong to a model. Textures the game
  keeps for everybody (`materials/`) stay, and a click on such a part says so.
- **The new skin** (`core::recolored`) is a local mod: a VPK with the painted
  textures on top, and below it the VPKs of the skin it was made from, linked
  so that they take no space again. It is put next to that skin in the load
  order and takes its place if wanted. What was changed is kept with it
  (`InstalledMod.recolored`), so its colors can be changed again, always from
  the first ones underneath.
- **A hero's own look** is found through the game's list of heroes
  (`scripts/heroes.vdata_c`), which names every hero's model.
- With several VPKs of one mod on, the preview now shows them together, the
  one looked at first. Before, a VPK with only textures was shown on the
  game's model when the mod's own model lay in another VPK with those files.
Tested: the packer on made-up blocks and three of the game's textures; one
model painted with real files here and looked at; making, changing again,
replacing and refusing in the library; five interface checks. **Not tested: a
painted skin in the game.**

**0.81.0: configs as they are shared.** On GameBanana performance configs are
"mods" in the category Quality of Life/Fixes: archives with a `gameinfo.gi`,
often one folder for each of several configs, a `video.txt` next to it or in
`cfg`, sometimes an `autoexec.cfg`, a translated copy, or VPKs as well.
- **Reading an archive** (`archive::read_small`): files with a fitting name of
  at most 4 MB are read into memory from zip, 7z or rar. As before, nothing
  but `.vpk` files is ever written to disk out of an archive.
- **Choices** (`core::perf_files`): every `gameinfo.gi` or `.cfg` that changes
  something is one, with the nearest `video.txt`. "Recommended" stands first,
  backups last; one with the same settings as another is not offered.
- **A page's address**: its files are listed when there are several; the chosen
  one is downloaded into DCMM's temporary folder, read and deleted. Name,
  author and link go into the config.
- **In the Mods Store**: a download without any VPK used to fail. With a config
  in it it is now finished with a note and "Look at the config", and nothing
  is added to the library. A mod that brings a `gameinfo.gi` with other
  settings along gets the same button; one that only names folders for mods,
  or a lone `video.txt`, is not mentioned. The last six such downloads are
  kept in memory, so looking does not download again.
- A `gameinfo.gi` from before a game update differs from today's file in what
  Valve changed since, so a mod can be said to bring settings it does not
  care about. That is why it is only a notice, and why every setting is
  shown before one is kept.
Tested: archives of all three kinds, the order and the pairs of files, copies
and backups, archives without a config, three more interface checks; the
layouts were read from the file lists of nine pages on GameBanana. **Not
tested: a real download of one.**

Two things beside it:
- **One window at a time** (`lib/topWindow.ts`). Everything under the window on
  top is `inert`: the page and the windows it was opened over. Before, Tab
  could walk into what lay hidden, and two windows both claimed to be the only
  one. That was found on the test PC, where Windows' accessibility interface
  could not press a button in the 3D preview while the mod's window was open
  under it. The title bar and the messages stay in reach.
- **Each finished build is started once in CI** (`scripts/start-check.mjs`), as
  a portable copy in an empty folder, on Windows and Ubuntu. It has to report
  that the program and its interface are up and stay up. Updates install
  themselves, so a build that cannot start must not get that far.

**0.80.0: video settings in a config.** Authors of performance configs often
share a `video.txt` as well, because their `gameinfo.gi` counts on its
settings.
- **Which file** (`core::video::locate`): since the update of 29 September
  2026 the game reads `userdata/<account>/1422450/local/cfg/video.txt` in
  Steam's folder and falls back to `game/citadel/cfg/video.txt` until the
  game has written the first. The account is the one Steam used last
  (`loginusers.vdf`). Without either file the settings wait.
- **Reading a shared one** (`take`): a whole file, a part without its first
  lines, or one that stands below a `ConVars` block, which is also how a
  config is copied as text. The header (graphics card) and 18 settings about
  the screen, the window and the PC's speed are left out and listed as such.
- **Writing**: values are changed in place and the rest stays byte for byte.
  The game writes the file anew without comments, so `store/video.json`
  remembers what DCMM wrote and what each setting was before. Turning the
  config off gives those back, but not where the value is no longer DCMM's:
  that was the player's choice in the game.
- **Changed in the game**: such a setting is left alone and named on the page,
  with "Keep mine" and "Use the config's". Values that mean the same (`0.6`
  and `0.600000`, `1` and `true`) are no change.
- **The own file**: before the first setting goes in, the file is copied to
  `backups/video` (five are kept). "Put them back" restores the copy and
  switches the config's video settings off.
- A write-protected file (some guides recommend it) is not forced; the page
  says why nothing was written. The two files are independent: when one
  cannot be written, the other still is.
- The names and choices shown are those of the game's own Settings screen
  (`src/lib/videoSettings.ts`, build 6942).
Tested: shared files in every form, a chain of configs in and out with the
file compared byte for byte, changes in the game kept or taken back, the move
to another file, a damaged and a protected file; four more interface checks.
**Not tested: with the game**, whether it takes every value as written.

**0.79.0: a config of your own.** The second part of the performance configs
(0.77.0): DMM has an editor for the config in use and a history.
- **Values** are changed where they are shown, when a config is brought in or
  opened later. A setting gets a switch when its value is `true` or `false`
  or the command library (0.69.0) knows it as on or off, the game's own
  choices when the library has them, and a field otherwise. Quotes,
  backslashes and line breaks cannot stand in the file and are refused.
- **What a setting came with** is kept (`Config::came`) when its value is
  changed, so it can be put back after any number of changes. The list can
  be narrowed to what differs from the game, what was changed, and what the
  game does not know.
- **Own settings** can be added (`fps_max 240` typed as in a `.cfg` works),
  taken out, and a config can start empty or as a copy of another.
- **History** (`store/performance-history.json`, 40 steps): bringing in,
  using, turning off, changing and deleting a config are steps, each kept
  with the config and the one in use as they were before. "Undo the last
  step" takes the newest off the list and puts both back. "As before this"
  and "Bring it back" give one config back as it was at any step; that is a
  step of its own. Choosing the same config again or saving without a change
  is none.
- Every change goes into the game's file through the same path as before, or
  waits while Deadlock runs.
Tested: values, what they came with and refused ones, and a chain of steps
undone and brought back one by one; two more interface checks.

**0.78.0: 3D preview.** DMM shows skins in 3D with animations, cloth and
effects, by converting the model to glTF for three.js. DCMM reads the game's
files itself and draws them with a small WebGL 2 program of its own; the
model stands still, in the pose it was made in.
- **Reading a model** (`core::mesh`): the vertex and index buffers of a
  `vmdl_c`, in both layouts found in mods (`MVTX`/`MIDX` blocks described by
  `CTRL`, and the older `MBUF`/`VBIB`, also in a `vmesh_c` of its own). They
  are packed with meshoptimizer's codec (`core::meshopt`, versions 0 and 1)
  and sometimes Zstandard. Of several levels of detail the finest is taken.
  Mesh groups ("gun: in the hand, on the hip") and material groups become
  choices in the window.
- **Materials** (`core::material`): color texture with its tint, mask,
  contrast, saturation and brightness; normal map, occlusion, glow, cut-out,
  see-through and additive surfaces, painted colors. Values that a formula
  changes while the game runs stay at their written value.
- **Textures** (`core::texture`): BC1 to BC7 and plain formats, unpacked with
  the `bcdec_rs` crate from the stored size that fits (2048 pixels for color,
  1024 for the rest, less when a model has many).
- **Where files come from** (`core::preview`): for "This mod", the VPK asked
  for, then the mod's other VPKs that are on and do not replace the same
  files, then the game's `pak01`. For "All mods that are on", every VPK in
  load order: the first that has a file wins, as in the game. A mod without a
  model is shown on the game's models that wear its textures; they are found
  through the lists of references in models and materials.
- **To the window** the scene goes as one block of bytes (`DCM3`, a JSON
  description, then the data), some 30 MB for a hero. The last three stay in
  memory for switching back and forth, and nothing is drawn while nothing
  changes.
- `kv3::read` accepts blocks with binary data (materials with formulas have
  them); writing still refuses them. A damaged count in a KV3 block could ask
  for any amount of memory and close DCMM; sizes are checked first now. The
  health check reads the same blocks, so it is safer for that too.
- Left out: animation and an idle pose (a gun that the game attaches to the
  hand can lie at the model's feet), cloth, effects, outlines, and the
  game's own light.
Tested: eleven models of the game in both layouts and all 2,321 materials of
seven of its archives read here, two heroes drawn and looked at; the codecs
with meshoptimizer's own samples; every reader with each byte of a file
changed in turn; six interface checks that look at the colors drawn.

**0.77.0: performance configs.** DMM (as an experimental feature) keeps
community `gameinfo.gi` tunings, with curated presets, an editor, `video.txt`
handling and a history. This version has the core of it: read, review, keep,
use, keep in place, take out.
- **Reading** (`core::perf::read`): a whole `gameinfo.gi`, a `ConVars` block
  with or without its name, or `name value` lines. Of a whole file only the
  values that differ from the game's own file are taken, because the rest is
  Valve's of the day it was shared. Key binds and other commands are listed as
  left out. Values of seven engine sections (the ones Valve's matchmaking
  error names) are read as well; search paths and everything else are not.
- **Writing** (`apply`): the game's file is edited in place. A line whose value
  changes becomes a comment (`// DCMM-PERF-OFF `), and the new values stand
  between two markers at the end of their block; a variable with limits keeps
  them. `remove` gives the file back byte for byte, whatever happened to the
  search paths in between. After an edit the text is read back, and nothing
  is written that a check of the file finds more wrong with than before.
  A copy of the file before is kept, as for every other edit.
- **Keeping it there**: a game update or Steam's file check replaces the file.
  `perf_sync` compares and writes at DCMM's start, before every launch (with
  and without mods) and when Deadlock closes. While the game runs nothing is
  written; a change made then waits.
- **What starts unticked**: settings about the camera, outlines, fog and
  visibility (others can take them for cheating) and the engine sections
  (matchmaking can refuse them). A setting whose name the game's program files
  do not contain is marked, as in the command library (0.69.0).
- **No presets of DCMM's own**: DMM's are made by named authors for DMM, and
  one written here could not be measured. GameBanana has many.
- The crash check (0.55.0) lists a new or changed config with a button that
  turns it off.
Tested: reading every form and refusing what is none, writing and taking out
with comments, Windows line ends, limits, variables that are there twice or
share a line, damaged markers, together with the mod switch in either order,
a game update, and (by hand) every one of the 83 variables and 79 engine
values of the real file of build 6942 changed and restored; four interface
checks. **Not tested: in the game**, whether a config makes it faster, and
what matchmaking says.

**0.76.0: servers and their maps.** DMM's server browser has a public
directory on its own server, with the maps and addons each server needs, and
checks them when joining. DCMM's list is kept by the user, so it can only know
what the server itself says: its map.
- **The map**: a server's map is compared with the files in the game's `maps`
  folder and with the maps of the map mods in the library (0.75.0). A row says
  "You do not have this map", or which mod it comes from and whether that is
  off. Join then asks: enable the mod and join, look for the map in the store,
  or join anyway. Nothing is said while the game's folder is not known.
- **Joining with mods**: when the map comes from a mod, gameinfo.gi is patched
  and the mods are applied before Steam gets the address, because Steam starts
  the game itself when it is closed. Not while Deadlock runs.
- **Who is playing**: the count in a row opens the list of players (A2S_PLAYER,
  the same challenge round trip as A2S_INFO; a list cut off by the packet's
  size keeps the players it has).
- `connect <address>` can be copied for friends.
Tested: the players' packet (cut off, empty, odd numbers), the game's own maps
and the mods' maps from files; three interface checks. Not tested: against a
real server (none is known that would not mind).

**0.75.0: playing a custom map.** DMM's page of an installed map has steps for
playing it, "Launch Map" when the map's name is known, and an invitation once
the map's server is up.
- **Names**: a map is `maps/<name>.vpk` inside a mod's VPK, so the names come
  from the file lists DCMM keeps anyway; only VPKs that are switched on count.
  Where none is found the name can be typed. Letters, digits, `-` and `_` are
  all a name may hold, checked again in the shell, because it becomes part of
  a console command.
- **Opening it**: the launch is the usual one with mods, plus `+map <name>` as
  the last argument and `-condebug` if it is not on already. DMM writes a `map`
  line into autoexec.cfg instead, which stays there and opens the map at every
  later start until it is removed (DCMM's own question before a launch,
  0.53.0, is about such lines). The question about map mods is skipped.
- **The address**: with `-condebug` the game writes `console.log`, and a line
  with `ServerSteamID=[A:…]` when its server for the map is up. DCMM reads
  the log from where it ended before the launch, or from the start when the
  game began a new one (it is shorter, or begins differently), and takes the
  newest address. The launch window's new last step waits up to five minutes
  for it, and then has `connect [A:…]` and an invitation with the map's
  GameBanana page to copy. It says what to type by hand when the menu opens
  instead of the map.
Tested: names, arguments and the log (another session's address, a line that
is only half written, a second map, a log that starts anew) with files; three
interface checks (one map to the invitation; two maps, a mod that is off, no
address; a typed name, Cancel). **Not tested: with the game.** Whether Deadlock
takes `+map` from its command line has to be seen; the command to type is
shown either way.

**0.74.0: the tabs of the player page.** DMM's Stats has a form chart and
pages for heroes, items and a squad. DCMM's player page gets the same as tabs;
the kind of match picked above them applies to all of them.
- **Form**: wins minus losses over the newest 50 matches as a line above or
  below zero (the chart of the match window, now a component of its own that
  draws at the width it has on screen).
- **Heroes**: matches, wins, KDA, souls and time are added up from the match
  history, so they are there for every match; damage, accuracy, headshots and
  MVPs come from `/v1/players/hero-stats`, which counts the matches with a
  record. If that request fails, the rest of the table stays.
- **Items**: `/v1/analytics/item-stats` for this account, from the first match
  on (the API's default is 30 days) and with the shop's names and prices
  from 0.73.0. "vs. usual" is the share of wins with an item minus the share
  of all the matches picked, or of that hero's. The page says that the side
  that is ahead buys more, because expensive items look too good otherwise.
  The API's count of sold items is not shown: it is not clear whether items
  used up as components are in it.
- **People**: `/v1/players/{id}/mate-stats` and `enemy-stats`, met at least
  twice, 20 a side; "Steam friends only" is the API's `same_party`. A name
  Steam does not show is said to be unknown rather than left out.
- The API leaves Street Brawl out unless `game_mode` names it. The four
  filters were compared with the match history of a real account on 24
  December 2026: 13 matches in all, 11 standard, none ranked, 2 Street Brawl
  in both.
Tested: addresses, parsers and sorting with made-up answers, five interface
checks (the form agrees with the list; sums and sorting of the heroes; items
by kind, hero and number of matches; people on both sides; failed requests).

**Also in 0.74.0: the settings search.** Seen on the PC while trying 0.65.0:
"several skins" found nothing, because the search only knew a few words for
each part of Settings; of 50 settings it missed 40 by name. Now it knows every
setting's name, lists the ones that match under their part, takes any order of
words, and a click opens the part and brings the setting into view. An
interface check goes through all parts and searches for every name it finds, so
a new setting that is left out fails the check.

**0.73.0: match details.** DMM's Stats page opens a match with a scoreboard
and the build of each player over time. DCMM's profile listed matches only.
- **Data**: `GET /v1/matches/{id}/metadata` of the Deadlock API, asked with
  `disable_steam=true`: a match the API does not hold is then answered with
  404 instead of using the few requests it may send to Steam (two an hour
  per address). The record is 600 KB and more of JSON; `core::matches` boils
  it down to a scoreboard, the souls over time and the purchases, and the
  record itself is dropped. The last 40 matches stay in memory, because a
  finished match does not change.
- **The shop**: names, prices, kinds and pictures of the items come from
  `/v1/assets/items/by-type/upgrade` (2.5 MB, 319 entries). Its short form is
  kept for a day in `cache/shop-items.json`, and used beyond that when the
  API does not answer. Without it a match is shown without purchases.
- **What became of a purchase**: `flags` 1 marks an item that was used up as
  a component (checked on a real match: all 43 of them were components of
  something bought in the same second); an item with a sold time and no flag
  was sold.
- **Reading it**: the winner, both average ranks and names come only where
  the record or Steam has them; a player who hides their profile is shown as
  their hero. A match without a winner (an error or a draw) says neither.
- **The window**: the soul lead is one line above or below zero, with both
  sides labelled (the page's colors for won and lost only repeat that), and
  the numbers as a table on request. The build has a slider for the time and plays the whole
  match in twelve seconds. Only purchases of the shop are shown, not the
  abilities.
Tested: the parser with made-up records (kills, souls per side, sold and
used-up items, buildings and the Rejuvenator, ranks, abandoned matches), three
interface checks (scoreboard, header and chart agree on the souls; slider,
Play and Pause; another player; a match without a record; a failed request).

**0.72.0: preview volume and movement.** DMM has a volume for audio previews
and switches for reduced motion and decorations.
- **Volume**: a sound mod's page plays its preview with the web view's own
  player, which starts every sound at full volume. The preview now starts at
  the volume from Settings > Mods Store (70 % until changed), and a change
  on the player itself is the new setting. It is an interface preference.
- **Movement** (Settings > Application): "As in Windows" (the default),
  "Reduced" or "Full". DCMM already cut animations and transitions short
  when Windows asks for fewer animation effects; now it can be asked
  directly, and "Full" keeps them even then. With less movement nothing
  advances by itself either: the dashboard's banner waits for its arrows
  (before, it kept changing every nine seconds), and Deadlock Wrapped does
  not play by itself, as before.
- **Decorations**: DCMM's one decoration, the drawn pattern behind the
  pages, has had its switch since 0.4.0.
Tested: two interface checks (the volume a preview starts at, the player
changing the setting; the three choices with and without Windows asking,
the banner's timer). Not tested: with a real sound from GameBanana.

**0.71.0: keyboard shortcuts and zoom.** DMM 2.4 has shortcuts that can be
changed, in groups for navigation, the game, folders and the window, with
zoom among them.
- **19 actions** in four groups (`src/lib/shortcuts.ts`): the nine pages and
  the shortcuts page itself, launching with and without mods, three folders,
  zoom in, out and back, and maximizing. Sixteen start with keys (Ctrl+1 to
  Ctrl+8 for the pages in the sidebar's order, Ctrl+, for Settings,
  Ctrl+Shift+L to launch modded, Ctrl+=, Ctrl+- and Ctrl+0 for the zoom, F11
  to maximize); three start without.
- **Keys are physical keys.** A combination is the modifiers plus
  `KeyboardEvent.code`, named as on a US keyboard. With an Arabic, Russian
  or French layout the letter a key types changes, but Ctrl+L stays the same
  key, so shortcuts do not depend on the keyboard language.
- **What can be a shortcut**: Ctrl, Alt or the Windows key with a key, or a
  function key (with or without modifiers). A key alone or with Shift only is
  refused, because it would fire while typing; so are the combinations the
  web view, the window or text fields use (copy, paste, undo, Ctrl+S, Ctrl+F,
  F5, Ctrl+P, Alt+F4 and the like), each with its reason. AltGr, which many
  keyboards report as Ctrl+Alt while it types a character, never triggers a
  shortcut.
- **Changing them** (Settings > Shortcuts): click an action's keys and press
  the new ones; Esc leaves them. Keys another action has are taken from it,
  and that is said. An action can have no keys, be given its own keys again
  (whoever holds them gives them up) and all can be reset. Only what differs
  from the defaults is stored (`store/shortcuts.json`), so later defaults
  still arrive; a stored choice wins over a new default with the same keys.
- **When they run**: everywhere in the app, also from a text field. While a
  dialog is open only the window's own (zoom, maximize) run. Launching obeys
  the same rules as the title bar's buttons and says why when it does not
  start.
- **Zoom** is the web view's own zoom (`WebviewWindow::set_zoom`), 70 to
  160 % in steps of 10, kept in the settings and set before the window draws
  anything, so there is no jump at the start. The preview zooms the page
  with CSS instead.
Tested: both interface checks (the keys for pages, zoom and launch, dialogs;
changing, refusing, taking over, removing and resetting keys, what is
stored). Not tested: the real zoom and the keys in the Windows build
(planned for the PC run; keys cannot be pressed there in the background).

**0.70.0: a background picture.** DMM shows an image of the player's own
behind the app, from a URL or a file, with opacity, blur and "include
sidebar".
- **One kept copy.** Whatever is picked is drawn by the interface on a
  canvas, at most 2560 pixels on its longer side, and handed to the shell as
  a JPEG; the shell checks that it is one and writes `background.jpg` into
  DCMM's data folder (`commands/appearance.rs`). At the start the picture
  comes back as a data URL, after everything else. An animation becomes its
  first frame; see-through parts get a dark ground.
- **A link is fetched once**, by the shell and not by the web view: https
  only, no login in the link, at most 25 MB, through the proxy of Settings >
  Network, and only if the bytes begin like a JPEG, PNG, WebP, GIF, AVIF or
  BMP (a page that shows a picture is refused with that explanation; SVG is
  not taken). The picture then goes the same way as a file, so the other
  site is never asked again and the app works offline. The log names the
  host, not the link.
- **How it is shown**: a layer below everything else in the window
  (`.app-backdrop`, in a stacking context of its own). Bars and sidebar are
  opaque, so it shows behind the pages; "Also behind the sidebar and the
  bars" makes those let 32 % through. Strength is the layer's opacity over
  the theme's background (5 to 100 %, 35 % to start), blur 0 to 30 pixels
  (4 to start), drawn beyond the window's edge so the edges do not fade.
  Text that stands on the picture gets a halo in the theme's background
  color. The drawn night-sky pattern is hidden while a picture is shown.
  The options are interface preferences, applied without a restart.
- DMM stops switching seasonal themes while an image is set; DCMM has no
  seasonal themes, so there is nothing to stop.
Tested: which bytes count as a picture, what the shell keeps, which links are
taken (shell); picking a file, the size it is kept at, the options, links
that are refused and one that works, removing, a picture saved earlier (two
interface checks). Not tested: a real download from a link, and the picture
in the Windows build (planned for the PC run).

**0.69.0: the command library.** DMM's autoexec page has a library of
commands to pick from; its documentation warns that they come from the
community and can stop working after game updates. DCMM's list is made from
the game instead:
- **Where the list comes from.** Deadlock build 6942 (22 December 2026), read
  from the test PC's own installation. The game's Settings screen is a
  compiled layout (`panorama/layout/popups/popup_settings.vxml_c` in
  `pak01`), which DCMM's own KV3 reader decodes: every row names the console
  variable it sets, with the slider's range and step or the list of choices.
  The other entries were chosen from the help texts the game's program
  files hold next to each name, and `rate` from the limits in `gameinfo.gi`.
  Four of the 67 names in DMM's list were not found in that build's program
  files and are not in DCMM's. The descriptions are DCMM's own wording;
  nothing is copied from DMM or from the game's texts.
- **80 entries** in ten groups (`src/lib/commandLibrary.ts`): a number with
  range, step and unit, a switch (written as 1 or 0, which every kind of
  variable accepts), or a choice with what each value means. 66 are also in
  the game's Settings screen and say so: a line in autoexec.cfg sets such a
  value again at every start, so a change made in the game lasts only until
  the next start. The other 14 are marked "console only" and have a filter
  of their own: for them the console and this file are the only way.
- **The installed game is asked** (`console.rs`, command `console_known`):
  a console name is stored in a program file as text between two zero bytes,
  so one pass over `client.dll`, `engine2.dll` and 18 smaller modules finds
  which of the library's names this version has. The answer is kept with the
  files' sizes and dates (`store/console-names.json`) and looked up again
  only after a game update. A missing name is marked "not in your game"; if
  the files cannot be read, nothing is claimed. Being named in the files
  does not mean the game accepts the command in a match: that cannot be
  known without running it, and the library does not say so.
- **Editing the text** (`src/lib/autoexecText.ts`): the game runs the file
  from top to bottom, so the last statement that sets a variable decides.
  The library reads that one (names in any case, values in quotes, several
  statements on a line, comments). Changing a value rewrites its line in
  place, keeping indentation and comment, when the line holds nothing else;
  otherwise a new line goes to the end, where it wins. Remove takes every
  statement of that name out and keeps the rest of a shared line. A value
  that is none of the known choices is named, not overwritten silently; a
  half-typed number changes nothing; a number outside the game's range is
  written and said. Nothing is saved until Save, as with typed text.
Tested: finding names only as whole texts, the cache, a changed game, a
missing program file (core); adding, changing and removing lines, shared
lines, comments, spellings, the marks for a game that lacks commands and
for files that cannot be read (three interface checks). Checked against the
real game: every name of the library is in build 6942's files, and the
ranges match its Settings screen. Not tested: `console_known` in the
Windows build against the installed game (planned for the PC run), and
whether the game accepts each command in a match.

**0.68.0: sharing a profile.** DMM stores a shared profile on its server
and hands out a Profile ID. DCMM has no server, so the profile itself
travels (`share.rs`):
- A shared profile is the list of the mods that are on, in load order: each
  with its GameBanana section, page and the files in use, plus the profile's
  name and description. The **code** is `DCMM1.` followed by that document,
  deflated and written in base64 for URLs; the **file** is the document as
  JSON. Mods added from the player's own files have no page and are left
  out, with their number said.
- **Reading** a code tolerates line breaks and a code block around it, and
  checks everything: version, 1 to 400 mods, known sections, sizes; names
  lose control characters; a page listed twice counts once.
- **Importing** makes a new profile (never changes an existing one),
  switches to it, and keeps the shared order as a plan. Mods the library has
  are on and in place at once. The interface looks up each missing mod and
  queues the files the profile names; if a page no longer has them it takes
  the page's only file, and otherwise lists the mod to be looked at. After
  every install the plan puts the mods that have arrived first, in the
  shared order, and ends when all are there, its profile is deleted, or two
  weeks have passed.
- **Switches.** A mod the plan waits for is switched on when it arrives
  even with "Switch new mods on" off: the profile was asked for with it on.
  The plan switches a mod on once only, so one the player switched off in
  the meantime stays off. While Deadlock runs an arriving mod is held back
  as always: it takes its place switched off and is switched on, in the
  profile that is active then, when the game closes.
Tested: the trip through a code, damaged and foreign texts, what is shared
from a profile, an import with mods arriving out of order, a mod switched
off in between, a mod held back, a second import of the same name, a plan
whose profile is gone; the two windows in the preview. Not tested: an import
with real downloads.

**0.67.0: profile descriptions.** DMM's profiles have a description. A
`Profile` has one line of up to 200 characters (`clean_description`), set
with the name in "Edit profile" (the former Rename) or when a profile is
created. The menu shows it under the name and the title bar button in its
tooltip. The Mod Interchange export fills the format's `description` field,
and a profile created by an import takes it over; one of the player's own
keeps its words. Tested: cleaning the text, an old `profiles.json`, and the
dialog and the menu in the preview.

**0.66.0: skin shuffle.** DMM's skin randomizer shuffles chosen skins at
every launch.
- `shuffle.rs` keeps, by hero, the skins that take part (`store/
  shuffle.json`); a shuffle needs two skins of that hero that are still
  installed with their files.
- "Launch modded" calls `shuffle_now` before the mods are placed: each such
  hero gets another skin than the one that is on, and the hero's other skins
  go off (with several skins per hero allowed, only the others of the
  shuffle). The launch window names what was put on in its "apply" step.
- Nothing is shuffled by "Launch without mods", nor while a search for a
  broken mod is going on, whose rounds decide what is on.
- The random number comes from the standard library's randomly seeded
  hasher, so no dependency was added.
Tested: what can be in a shuffle, that every launch brings another skin, the
other heroes and mods staying as they are, several skins per hero, a search
going on; the switch, the ticks and a launch in the preview. Not tested: with
the real game.

**0.65.0: several skins per hero.** DMM has a setting for it. With
`several_skins` on, a skin in the hero's window is a switch of its own
(`toggleMod`) instead of a choice that turns the others off, the card names
the first skin "+ N more" without a warning, and the question about a second
skin is not asked anywhere (its switch in Settings is shown off and
disabled). The default look still switches every skin of the hero off. Which
skin wins where two change the same files is the load order, as always.
Tested in the preview.

**0.64.0: a hero's other mods.** DMM lists sounds and other hero mods apart
from skins. On the Hero Skins page a hero's group now also holds the mods
with that hero that are no skins: a count on the card, and in the hero's
window a list below the skins with a switch per mod. Choosing a skin (or the
default look) does not touch them. A hero with only such mods gets a card,
without a list of skins. Tested in the preview.

**0.63.0: About and third-party notices.** DMM has an About page with its
credits and the license texts of code it carries.
- `scripts/third-party.py` (`npm run notices`) walks the crates that end up
  in the Windows and Linux builds (`cargo metadata`, normal dependencies
  only) and the JavaScript packages in the bundle, and writes
  `src/assets/third-party.json`: each package with its version, license and
  page, and the license texts it ships, each text stored once. Code a crate
  carries in a vendor folder is looked at, too: UnRAR has terms of its own.
- The app loads that file only when the notices are opened. A test compares
  it with `Cargo.lock`, so a dependency change without new notices fails.
- The page credits GameBanana, the Deadlock API, Tauri, React and Deadlock
  Mod Manager, whose features DCMM follows without sharing code, name or
  artwork.
Tested: the notices against the lock file, and the page, the license and the
list with its search in the preview.

**0.62.0: troubleshooting bundle.** DMM's Logging page prepares information
for troubleshooting and lists the game's crash dumps.
- `support.rs` writes one zip: a summary (version, game, state of the game
  folder, settings), the library without pictures, descriptions and notes,
  the profiles, a listing of `addons` with DCMM's record of it, the game's
  `gameinfo.gi`, the end of each log file, and DCMM's notes on sessions, a
  search and the game's version.
- **Left out**: everything else of the store folder (it holds the connected
  Steam account), the proxy's host, user and password, favorites and themes.
  The home folder is replaced by `~` in every text, in each way it is
  written (as it is, with forward slashes, escaped as in JSON, in any case).
- The game's newest crash report (`game/bin/win64/*.mdmp`) goes in only when
  ticked, with a sentence about what such a file can hold, and up to 400 MB.
- The interface lists what the bundle holds and can show it in its folder;
  only a path that names a bundle DCMM wrote is shown.
Tested: a bundle from a library with a proxy, a password, a note, a cover and
an account on file holds none of them nor the home folder's name, and does
hold the state and the logs; with and without a crash report; the page in the
preview.

**0.61.0: more NSFW options.** DMM has a likely-NSFW rule, a blur strength
and saved per-item choices.
- **Likely NSFW** (`gamebanana::looks_mature`): a mod GameBanana has not
  marked whose name carries one of a few words authors use for mature content,
  as a whole word and not negated ("non-NSFW"). It is treated as the setting
  treats marked mods and labelled "NSFW?" with the reason; one switch turns
  the rule off. The list is short on purpose: a wrong guess only blurs a
  picture, which "Show" undoes.
- **Choices for single mods** (`lib/mature.ts`): "Show" on a veiled picture
  and "Hide" on a shown one are stored by `model:id`, but only where they
  differ from what the setting does, so changing the setting later still
  means something. They apply to the mod's card, its page, the dashboard and
  its picture in the library, and a mod with "show" stays listed when NSFW is
  hidden. Saved in `store/nsfw-choices.json` unless remembering is off; then
  they last until DCMM closes.
- **Blur strength**: a CSS variable (4 to 32 pixels) that every veiled picture
  uses, with a sample next to the slider.
Tested: the word rule with names that must and must not match, and the card,
the page, the saved choices, clearing them and the settings in the preview.
The first Windows build logged "unknown store: nsfw-choices": the shell keeps
a list of the small stores the interface may use, and the new one was not on
it, so choices were not kept over a restart. The preview backend takes any
name, which is why no check failed. Fixed before 0.61.0 was published; a
shell test now reads the interface's sources and fails when a store it uses
is missing from the list.

**0.60.0: network.** DMM has a proxy form, a choice of file servers with a
latency test, and a diagnosis of every service it uses.
- **Proxy** (`proxy.rs`): as set in Windows (the default, as before), none, or
  one of the player's own, with a list of hosts that skip it. What is typed is
  tidied (a pasted `http://`, a port behind the host) and checked. A SOCKS
  proxy also looks up the names. "Test" reaches GameBanana with what is in the
  form, before anything is saved. Saving replaces the clients of the API, the
  downloads and DCMM's own updates at once; the web view, which loads the
  pictures, gets the proxy when its window is made (HTTP and SOCKS only).
- The password is not part of `settings.json`: it is in `secrets.json` in the
  data folder, not encrypted, and is never sent to the interface, logged or
  exported.
- **Connection check** (`net.rs`): name lookup, GameBanana's API, its
  pictures, its files, the Deadlock API and DCMM's updates, one after another,
  each reported as soon as it is known. An address of files or pictures only
  has to answer, whatever it says. The interface turns each result into what
  it means and what to do. On Windows `netsh` is asked for the receive window
  auto-tuning level: switched off, it caps downloads from distant servers.
- **Download server**: a chosen server is tried first, under the address every
  file server keeps the file at (see 0.28.0); if it fails, GameBanana's own
  link follows, then the others. The comparison times a second request on an
  open connection.
Tested: tidying and refusing proxies, requests through a pretend proxy with
name and password, a proxy that is not there, how answers are judged, `netsh`
output in two languages, and the page in the preview. Not tested: a real proxy
on Windows.

**0.59.0: reinstalling every mod.** DMM's "Nuke & Reinstall" backs up the
addons folder, deletes mod files, cache and state, and then downloads and
installs everything in the old order. DCMM gets to the same result without a
time in which the mods are gone.
- `reinstall_plan` asks GameBanana for the files of each mod's page (four at a
  time) and says what it can fetch: the same files, some of them, the newest
  one when the only file is gone, or nothing. `reinstall_mods` queues the
  downloads of the ticked mods as replacements of their own files.
- A replacement is what an update is: downloaded, compared with GameBanana's
  checksum, and only then put in place of the old files, with the mod's order,
  on/off state, names and variants kept. A failed or cancelled download leaves
  the mod as it was, so there is no list of mods to restore afterwards.
- A snapshot of the addons folder is taken first, whatever the setting for
  updates says.
- The Downloads page can cancel all waiting downloads (DMM's "Stop after
  current mod") and retry all failed ones at once.
Tested: which downloads a mod gets, the dialog and the buttons in the preview.
Not tested: a reinstall of a real library.

**0.58.0: storage.** DMM moves and clears its download cache and has tools for
a game folder that no longer matches. In DCMM the big files are the library's
own copies of the mods, their previous versions, snapshots and unfinished
downloads; settings, lists and caches are small and stay in the data folder.
- `AppPaths` has two roots: the data folder, and the folder for the big files
  (`Settings.files_folder`, changed only together with the files). DCMM makes
  a folder "DCMM files" inside the one the player picks and marks it with
  `dcmm-files.json`.
- **Moving** (`storage.rs`): on one drive the folders are renamed, all or
  none. To another drive every file is copied in pieces with its time (the
  deploy manifest recognizes a version by size and time) and compared by
  size; then the setting is saved; only then the old files go. Cancel, a full
  drive or a crash before that leaves everything in its old place, and what an
  interrupted copy left is recognized by its own marker. Old files that are
  still in use are deleted at the next start (`store/moved-files.json`).
  Files that are hard links to each other are copied once and linked again.
- Refused: a folder in Deadlock's own (Steam can clean it up), one with other
  files in it, a move while the game runs or a download goes on.
- After a move to Deadlock's drive the mods are placed again, so the game
  folder has links instead of copies.
- **A drive that is not connected**: without the marker file the folder is not
  used (another drive can have got the letter). Nothing is created in its
  place, the mods are not called missing, and every change that would touch
  the files or the game folder is refused with the reason. The player can try
  again, point at the folder under its new letter, or give it up.
- **Space** is counted once per file on the disk, so a snapshot that shares
  its files with the mods counts only what is its own.
- The web view's pictures are cleared at the next start, before a window
  exists; DCMM's settings in the web view's storage stay.
- "Place again" takes DCMM's file sets out of `addons` and deploys from
  scratch.
Tested: moving there and back, copying with links, sizes and times, stopping,
an interrupted move, folders that are refused, a missing drive in each of its
ways out, old files that go at the next start, and the page, the move window
and the notices in the preview. Not tested: a real move between two drives on
Windows.

**0.57.0: snapshots before updates.** DMM backs up before a batch update and
lets the player choose how many backups stay. DCMM had snapshots by hand and
the previous versions of each mod; both now have a number to keep, and a
snapshot can be taken before updates (`AutoSnapshot`: never, several mods at
once, every update).
- `update_mods` takes it before anything is downloaded. When it fails,
  nothing is updated.
- The player's own snapshots and the automatic ones are counted apart, so a
  busy month of updates never pushes out "before tournament".
- A file in a snapshot is a hard link to DCMM's stored copy of the mod when
  the mod still has the deployed version (size and time as in the deploy
  manifest), else to the file in the addons folder, and only then a copy. It
  takes up no space until the mod changes, also when the game is on another
  drive than DCMM's data. DCMM never edits a stored VPK in place, so a link
  keeps the old content.
Tested: when one is taken, pruning, restoring after the mod is gone, and the
settings and the update window in the preview.

**0.56.0: finding a broken mod.** DMM's search turns mods off in rounds and
narrows the cause down by the player's answers.
- **The method** (`search.rs`) is binary search over the mods in load order,
  on the assumption that switching more mods on never makes a problem go
  away. The first round is without all of them: a problem that stays is not
  theirs. Then the shortest beginning of the list that shows the problem ends
  with a mod that is needed for it. If that mod alone is not enough, it stays
  on and its partner is looked for among the mods before it. One culprit
  takes `log2` of the number plus two launches at most.
- What to do next is worked out from the list of answers every time, so
  taking an answer back only forgets it, and a restart changes nothing. The
  search is kept in `store/search.json`.
- A round switches the mods in the active profile and puts them into the game
  folder at once, whatever "Apply changes automatically" says: an answer
  about a round that is not in the game would be wrong. While Deadlock runs a
  step is refused.
- Meanwhile a mod of the search cannot be removed and the profile cannot be
  changed. Mods that were switched by hand are noticed at the next answer,
  which then does not count.
- "Not sure" counts as working. A crash noticed by the crash check answers
  "still broken" and opens no window of its own.
- Order and variants are never touched, so putting the mods back is switching
  them on again.
Tested: every single culprit among up to 130 mods, every pair and every
three among up to 9, a whole search in a library with restarts, answers
taken back and mods switched by hand, and the windows in the preview.

**0.55.0: the crash check.** DMM notices when Deadlock closes abnormally soon
after a launch and lists what changed since the last normal session.
- **Signs of a crash** (`sessions.rs`): a crash report the game wrote since
  its start (`game/bin/win64/deadlock_*.mdmp`), or the exit code in Steam's
  own log (`logs/gameprocess_log.txt`, "no longer tracking PID ..., exit code
  ..."): from 0xC0000000 on, or 3 (`abort`). Without a sign nothing is
  claimed. "Stop game" and the Task Manager (exit code 1) are no crash. Only
  the first ten minutes are told about.
- **What is compared:** while the game runs DCMM keeps a note of the setup in
  `store/sessions.json`: the installed build, whether mods load, the mods
  that are on with a fingerprint of their files and their order, a
  fingerprint of `autoexec.cfg`, the launch options when DCMM started the
  game, and VPKs in the addons folder that are not its own. A session of a
  minute or more that ends normally becomes the setup to compare with, kept
  apart for sessions with and without mods. "I closed it myself" makes the
  crashed setup a good one.
- **Naming a mod:** the crash report is searched for paths of models,
  textures, sounds and so on, in plain and in Windows' wide text; a mod that
  is on and holds such a file is named, three at most, the one with the most
  hits first. It says "may be the cause": a file that was being loaded is not
  proof.
- **The watch** starts wherever DCMM sees the game running (its launch
  window, and every four seconds while DCMM's window is visible) and only
  looks whether that one process is still there. A session that ends while
  DCMM is closed is looked at on the next start. A game started and ended
  while DCMM was closed is not noticed.
Tested: every rule above on made-up logs, reports and libraries, and the
window in the preview. Not tested: a real crash of the game.

**0.54.0: game updates.** DMM warns while Steam updates Deadlock, says when
an update switched the mods off, and opens the patch notes from there.
- Steam's own record of the game (`appmanifest_1422450.acf`, next to the
  library's `common` folder) says what it is doing: bits of `StateFlags` for
  "update required", "started", "paused" and the kinds of work, the bytes of
  the download, and the installed build. DCMM reads that file every four
  seconds while its window is visible. "Started" with Steam closed counts as
  waiting; the process list is read only for that.
- The build is remembered in `store/game-build.json`. A different one means
  the game was updated, also while DCMM was closed; the bar stays until it is
  dismissed or the mods are switched on from it. The first run remembers the
  build without saying anything.
- When Steam is done, the state of `gameinfo.gi` and the check for outdated
  mods are read again.
- "Launch modded" asks while an update is waiting, running or paused: Steam
  installs it between DCMM's preparations and the start of the game, and a
  new `gameinfo.gi` then loads no mods. "Launch without mods" does not ask.
Tested: reading the manifest (made-up ones, with the layout of a real one),
and the bar, the question and the patch notes in the preview. Not tested: a
real update of the game while DCMM watches.

**0.53.0: maps in the way of a launch.** DMM warns before a launch about a
map command in `autoexec.cfg` and about map mods that are on.
- `autoexec::maps` reads the user's part of the file command by command:
  `;` separates commands and `//` starts a comment except inside quotes, and
  a key bound to a map command does not count, because it does nothing by
  itself. `map` and `changelevel` are looked for.
- "Switch off" turns the command into a comment with a note, instead of
  deleting it as DMM does; other commands on the same line stay, and the
  file is backed up like after every change.
- The file is asked about for both launch buttons (it runs either way), map
  mods only for "Launch modded". If the file cannot be read the launch goes
  on: a question must not become an obstacle.
- "Don't ask again" is a tick box in the question and the same switch as
  Settings > Mods > Ask before launching with map mods on. DMM offers no way
  to turn the question about the file off, and neither does DCMM: once
  switched off, it does not come back.
Tested: reading and commenting out (quotes, comments, several commands on a
line, Windows line ends), and both questions in the preview.

**0.52.0: launch options as switches.** DMM has a list of launch options with
switches, own entries, and a "vanilla" switch that leaves them out; DCMM had
one text field.
- **Which options are offered** was checked against the game's own files
  (build 6916, 20 December 2026), not taken from guides. Source 2 looks its
  command line up by hashed names (MurmurHash2 of the lower-case name, seed
  `0x31415926`); searching `engine2.dll`, `client.dll`, `inputsystem.dll` and
  the render systems for these hashes finds `-novid`, `-console`,
  `-condebug`, `-high`, `-nojoy`, `-novsync`, `-dx11`, `-vulkan`,
  `-fullscreen`, `-sw` and `-noborder`. It does not find `-windowed`,
  `-window`, `-preload`, `-exec`, `-refresh` or `-dx12`: those are kept when
  somebody types them, and not offered. What each one does is described after
  Valve's developer wiki; `-dx11` and `-novsync` are not on its Source 2
  page, there players' guides and the name itself are the source.
- The engine carries the command `exec autoexec.cfg` itself, next to the list
  of config files whose absence it does not report. So the file runs without
  an option; `+exec autoexec` is offered as "once more".
- `launch.rs` keeps the options as switches and composes the arguments. Typed
  options that have a switch become that switch, also when the old text field
  is taken over; of `-dx11` and `-vulkan` the last one wins. Commands the
  user typed come after `autoexec.cfg`, so they have the last word.
- **Starting:** Steam asks "allow game launch?" for a `steam://run` link with
  options. With options DCMM therefore calls Steam's own program
  (`-applaunch`, documented by Valve), without a shell and from Steam's own
  folder; the link is used without options and as the fallback.
- Settings saves can now be given a function of the current settings: two
  quick changes in the list of own options overwrote each other otherwise.
Tested: reading, quoting, exclusive choices, the order, entries that are
switched off, taking over the old field, and the page in the preview. Not
tested: a real start of the game with options through `-applaunch`.

**0.51.0: Deadlock Wrapped.** Asked for by the user ("similar to steam year
review or spotify wrapped"), who pointed at DeadChaps' Wrapped 2026. That one
was watched signed in to learn what such a story tells; its art, texts, card
frames and player types are its own and nothing of them is used. DCMM's has
its own chapters, words, names and look: a night with moons, stars, cards and
a playbill, drawn in SVG and CSS with the fonts DCMM ships.
- **Numbers** (`wrapped.rs`, pure, tested): Standard and Ranked matches of a
  calendar year on the PC's clock; Street Brawl is counted apart. The match
  of the year weighs kills and assists against deaths at 35 minutes' length,
  souls a minute and the win. A year with several equal runs names the later.
- **How you play:** the API gives, per measure, the distribution over single
  matches, for the player and for everyone (last 30 days). The player's
  *median match* is placed in everyone's distribution, so the text says "your
  typical match beats 91% of all matches", which is what the numbers mean;
  a player's average against single matches would claim something else. The
  best measure names the type; below 65 it is an all-rounder; fewer than five
  matches give none. Measures nobody is good at by doing nothing (healing
  others) count only above zero. Few deaths count as good.
- **Medals** are the game's own (`mvp_rank_counts`), reported since January
  2026. Teammates are accounts seen on the same team at least twice.
- Only the match history is required. Medals, type, teammates and rank names
  that cannot be loaded leave their chapter out, with a line in the log.
- **The picture** is drawn on a canvas (1200 by 630, 1080 by 1920); hero art
  comes from the API's pictures at the moment it is shown and is not shipped.
  `save_picture` writes only PNG data, to the path chosen in the dialog.
- With "reduce motion" set in the system nothing advances by itself.
Tested: years across time zones, months, hours, runs, best match, rank peak,
placing in a distribution, medals and teammates; interface checks that the
story plays, pauses and is steered, that no chapter is cut off at two window
sizes, that chapters without content are left out, and the saved picture.

**0.50.0: the player profile.** Asked for by the user, modelled on how
DeadChaps does it (an avatar at the top right with a small menu, a profile
page behind it); not a DMM feature. The matches of 0.51.0's year review come
from the account connected here.
- **Signing in.** Steam's OpenID 2.0 page is the only sign-in Steam offers to
  other programs without a registered key. `services/steam_login.rs` listens
  on 127.0.0.1 on a free port, opens Steam's page with that address to come
  back to, and answers until Steam's answer arrives, the user cancels or five
  minutes pass. `player::openid` (pure, tested) accepts an answer only if it
  carries this sign-in's random value, names Steam's endpoint and the exact
  return address, is signed over the account and names one 17-digit id twice;
  Steam then confirms the signature (`check_authentication`) before the
  account is believed. Requests that name another host are refused, so a page
  elsewhere cannot use the port. DCMM never sees a password or a session, and
  the answer lets it do nothing on Steam.
- **Without signing in:** the accounts in Steam's `config/loginusers.vdf`
  (profile names only, not login names), or a search by name, id or link.
- **The page** reads the Deadlock API: profile, rank, match history (bots,
  private lobbies and matches that were not scored are left out; a win is
  `match_result == player_team`). `player::record` adds matches up for all of
  them and per kind. Only the account's id, name and picture are stored
  (`store/player.json`); the log shows the last three digits of the id.
Tested: every refusal of a sign-in answer, the local listener with real
connections (a stranger's request, a wrong value, a refused confirmation,
cancelling, time running out), reading the PC's accounts, ids in every
spelling, records and streaks; interface checks for the page and the menu.
Not tested from here: Steam's real page.
Also: the Stats page called ranks 6 and 7 by their old names; they are
Ritualist and Emissary now.

**0.49.0: a GameBanana page is one library entry.** Until 0.48.0 every
GameBanana file was an entry of its own, so a mod with four color schemes
filled four rows. Now, as in DMM, a page has one entry and its files are the
entry's variants. `InstalledMod::files` lists them (`ModFile`: key,
GameBanana file, the author's name for it, its own pending and skipped
update) and every `VpkUnit` names its file (`part`). `sync_files` keeps
`source.file_*` and `update` as mirrors of the first file and the first
pending update for code that looks at the mod as a whole.
- `install_plan` says what a download does: a new entry, a whole
  replacement (files from disk), the replacement of one file (an update,
  the same file again) or another file for the page's entry. The VPKs that
  stay are hard-linked into the staging folder, so a failed install leaves
  the entry as it was. An added file that changes what a VPK in use already
  changes arrives switched off; one that changes other things (voice lines)
  arrives on. An update keeps whether its file was in use.
- `use_file` switches a file on and the files overlapping it off;
  `rest_file`, `remove_file`; updates are picked per file (`pick_updates`: a
  file the mod holds is never offered as another's update).
- Libraries from before are merged when opened (`merge_pages`): the entry
  highest in the active profile stays, the others' VPKs are linked into its
  folder, and their folders are deleted only after the library was saved. A
  VPK stays in use if it was, its entry was on, and it was not wholly
  overridden by another of these entries, so the game shows what it showed.
  A copy of both files stays as `*.before-merge.json`. The app then applies
  the result like any other change.
- Linking a file from disk to a page that has an entry merges the two; the
  interchange bundle carries the files in DCMM's extension, and a bundle
  that lists a page's files as separate mods imports them as one entry.
Tested: joining, replacing, updating, using, resting and removing files; a
failed download; merging four entries (one off, one overridden, an update
and a skip carried over, two profiles); export and import; interface checks
for switching, updating one file, the store's marks and the file picker.

**0.48.0: a Steam folder chosen by hand.** DMM has a "Use custom Steam
path" switch for finding Steam. DCMM's detection walked the registry's
Steam folder, the usual install folders and (as a last resort) the usual
library folders on every drive; a copied or unusual install could only be
reached by choosing the game folder itself. The new setting `steam_path`
is looked at first by `steam::detect_deadlock_with` (its libraries from
`libraryfolders.vdf`, then the usual places); `update_settings` refuses a
folder without `steamapps`, stores its real spelling, and makes the next
`game()` detect again when the folder changes. `GameStatus` now carries
the Steam folder in use (chosen, else the one the game was found through,
else the first found) and whether it was chosen, for Settings > Game,
which shows it with Choose Steam folder and Find it automatically. The
game is still started through `steam://` links, which Steam registers for
itself, so launching does not depend on the folder. Tested: detection
through a chosen folder that is not among the usual places (and a missing
one skipped), a refused folder that saves nothing, the status shown, and
going back to automatic; an interface check covers the field.

**0.47.0: the gameinfo.gi tools.** DMM's game settings can validate
gameinfo.gi, create and restore a backup, reset it to vanilla and open it
in an editor. DCMM kept backups (`backups/gameinfo/`, the last 10, one per
change, none identical to the newest) without showing them. `gameinfo::validate`
reads a document as the game and DCMM need it and returns findings at four
levels: braces counted outside comments and strings, the `SearchPaths`
block (with the existing locator, whose error text is reused), DCMM's
marker comments in pairs, `Game citadel` and `Game core`, the addons folder
listed once, a first `Game` path that is the addons folder without `Mod`
and `Write` lines (the engine would take it as its own folder), lines from
other tools and lines DCMM commented out; with no warning or problem the
first finding says it looks right. `backups` lists the kept copies newest
first with whether each loads the addons folder; `back_up_now` keeps one
(or names the newest, when that is the same file); `restore` takes a copy
only by its file name in the backup folder, refuses one whose
`SearchPaths` block or braces are broken, keeps the current file first and
writes with the read-only handling the patcher uses. "Reset to vanilla"
is Steam's "Verify integrity of game files" (`steam://validate/1422450`):
DMM downloads a stock copy from its server, and Steam's own check puts back
the real file (and any other changed game file) with no server of DCMM's.
"Open in editor" opens the file with Notepad on Windows (the `.gi` type
has no program there; elsewhere the system decides). The Settings page
checks the file when it opens and whenever the search paths change.
Tested: findings for a stock, a patched and a modern file, and for a lost
marker, a missing block, unbalanced braces, a missing stock path, two
addons lines from another tool without Mod and Write, and commented-out
lines; back up now (twice), restore (the current file kept first, a second
restore changing nothing), refused names and an unreadable copy; an
interface check covers the panel.

**0.46.0: Stop game, and changes that wait for the game to close.** DMM
shows Stop Game in place of its launch button while Deadlock runs and,
with its game file guard on, refuses changes to the game folder unless the
user confirms "Change anyway". DCMM had the pieces since 0.5.0 (the
`stop_game` command ends the game's processes through `sysinfo` and checks
that they are gone; the store's `stopGame` asks first) but no button, and
the interface did not watch the game (`gameWatch.everyMs` was 0). Now it
asks every 4 seconds while the window is visible, and the title bar shows
**Stop game** instead of the two launch buttons while the game runs.
For changes DCMM keeps rather than refuses: with the new setting
`wait_while_game_runs` (on by default) `apply_if_auto` reads the process
list before deploying; while the game runs it leaves the game folder alone,
and if the folder no longer matches the library it sets the `WAITING` flag
and starts the watch in `hold.rs`, which now also waits for that flag (it
is started on a blocking task, because the caller holds the manager's
lock, which the watch takes). When the game closes the watch switches held
mods on as before and applies; the message says what happened.
`LibraryState.waiting_for_game` tells the interface (it is cleared as soon
as the folder matches the library again, applied or undone), which says
so once and shows **Apply N changes** with an hourglass. `apply_mods` takes
`force`: without it, it refuses with the code `game_running` while the game
runs, and the store asks first (**Apply anyway** or Cancel) and sends
`force` only after that. Taking unrecognized files from `addons` into the
library and deleting them are refused while the game runs (they move files
the game has open). The launch never deploys under a running game (it
stops at its first step). Tested: interface checks for Stop game (asks, Esc
keeps the game, the launch buttons come back) and for waiting (saved,
Apply asks, closing the game applies, Apply anyway, setting off), and the
launch checks now open the game's state as the interface sees it
(`?nowatch` for a game started outside DCMM that the interface has not
seen yet).

**0.45.0: import from other mod managers.** `interchange::read_bundle`
takes a bundle's folder or its `mod-interchange.json` (the two forms the
format allows) and treats everything in it as outside input: another
`format`, or a major version other than 1, is refused; otherwise an entry
that cannot be read costs only itself, with a note. File paths must stay
inside the bundle (`safe_path`: no absolute paths, drive letters,
backslashes, `.` or `..`). Profile entries that name no mod are dropped, a
key used twice keeps its first entry, and reading is lenient where the
format's own import rules ask for it: a missing name falls back to the
source file's name, a missing `enabled` means on, an id written as a number
is taken, an unknown `provider` is imported like a local mod (its files are
there all the same), and crosshair values that are numbers become strings.
`preview_import` marks each mod new, in the library or with files missing.
"In the library" means, in order: the ledger says this key became that
entry; the bundle is DCMM's own export of this library (its mod id in
DCMM's extension); a library entry has the same GameBanana file (a file
belongs to one submission, and installing it would replace that entry);
or one from before the import has the same submission (so two files of
one submission in a bundle, which DCMM keeps as two entries, both come
in). `import` installs each chosen new mod from the bundle's files with
`install_parts` (chunk files go with their directory file; a part keeps its
name from DCMM's own export, now written in its extension, else its file
name, with the folder in front when two share a name), switches off the
VPKs marked `selected: false`, sets the on/off state, and puts the new mods
after the active profile's own, in the bundle's order. Profiles go into
the one they went into last time, else one of the same name, else a new
one; in a profile that exists only the new mods move. Crosshairs are added
to the saved presets (the shell does that, skipping ones already there),
and `interchange-ledger.json` in DCMM's data folder keeps what became what,
so importing again adds nothing. The bundle is never changed. Both managers
use `citadel/addons`, so the other manager's copies of the same mods may
still be there and would load besides DCMM's: `unmanaged_copies` compares
the unmanaged VPKs with the imported files (sizes first, then SHA-256) and
the dialog offers to delete the matches, asking first. The command is
refused while Deadlock runs. Not taken over: reading another manager's
files directly instead of a bundle, and DMM's hash lookup for local mods
(it needs DMM's servers); local mods can be linked to GameBanana by hand,
which the result points to. Found on the way: installing a GameBanana mod
whose file id is 0 (unknown, as after linking by hand) matched any other
entry with file id 0 and would have replaced it; no install did that before
import, and file id 0 now matches nothing. Tested: a manager test exports a
library (variants, a mod switched off, two files of one submission, two
profiles) and imports it into another library that has a mod of its own
and a leftover copy in `addons`, checking statuses, order, states, origins,
part names, profiles, the leftover found and a second import that adds
nothing; another reads a hand-written document with paths that leave the
bundle, a duplicate key, an unknown provider, a nameless entry, a profile
entry with no mod, and refuses another format and version; an interface
check covers the dialog.

**Interface checks that read the store's list too early (found by CI on
the 0.15.0 commit).** After a click the store asks for its list a moment
later, so a check that looked at once and tested only "24 cards" passed on
the old list. `storeShows` now lets that moment pass (600 ms, more than the
search's 350 ms wait) and then waits until no list request is on its way.

**A flash of the previous mod's page (found by CI on the 0.14.0 commit).**
`GbModModal` kept the details it loaded last and cleared them in an effect,
so the first frame after opening another mod still showed the previous
mod's page. Nobody saw it on a fast machine; the CI runner did, and the
checks that read a mod's page straight after opening it read the wrong mod.
The details are now shown only while their id is the one asked for, the
tabs below are remounted per mod, and a check watches every DOM change
while a second mod opens. `DCMM_UI_CPU=4 node tests/ui/checks.mjs` runs
the checks as on a machine four times slower.

**A flaky interface check (found by CI on the 0.8.0 commit).** After a drop,
the drag library gives the keyboard focus back to the drag handle a moment
later. The check that follows cleared the search field in exactly that
moment on a slow CI machine; the clear went nowhere, the list stayed
filtered, and three later checks failed. The drag check now waits for the
focus hand-back, the search check asserts that every row is back, and a
failed check's screenshot is kept as a CI artifact (`ui-failures`). No
application code was involved.

## Store filters, launch dialog, NSFW default (0.4.0)

Reported: the store forgets its filters when you leave it; the filters do not
work, "Most liked" in particular; "Launch modded" shows no popup as DMM does;
Settings has no choice for NSFW by default.

**Filters that work.** Checked against the live GameBanana API (16 Dec 2026):
`Mod/Index` and `Sound/Index` honour `_sSort` (`Generic_MostLiked`,
`Generic_MostViewed`, `Generic_MostDownloaded`, `Generic_Newest`,
`Generic_LatestModified`), the category filter, and a name filter
`_aFilters[Generic_Name]=contains,<text>` (one piece of text anywhere in the
name, case-insensitive; a comma ends the value). `Util/Search/Results`, which
DCMM used for every search, ignores `_sSort` and the category and only knows
`_sOrder` = `best_match`, `popularity`, `date`, `udate`. So a search text, also
the one "Browse by Hero" sets, switched sorting and categories off.

- `gamebanana::list_url` now builds the list request with the name filter, so
  search, category and order combine. `Sort::Downloads` is new.
- When that finds nothing, the text is not empty and no category is set,
  `commands/gamebanana.rs::gb_list` asks the full-text search once and marks
  the page `full_text`; the UI says so and explains that categories do not
  apply and that liked/viewed/downloaded become "popularity"
  (`Sort::search_order`). Inside a category there is no fallback, the UI
  offers "Search all categories".
- The finder for local mods asks for the full-text search directly
  (`ListQuery.full_text`): loose words from a file name rarely are one piece
  of a mod's name.

**Filters that stay.** They lived in the page component and were lost with
it. They are now `storeFilters` in the app store (section, search, category,
sub-category, order, page, and the store's own NSFW switch). Section, order
and category are also written to `localStorage` (`dcmm.store-filters`); the
search text and page are kept for the session only. A remembered category
that GameBanana no longer has is dropped when the categories load. "Browse by
Hero" used to put the hero's name into the search; it now selects the hero's
own category through the same state (`browseHero`: GameBanana's "Skins" has
one sub-category per hero, 212 mods for Haze against 206 whose name contains
"haze"), and falls back to a name search for a hero without one.

**Launch dialog.** `commands/game.rs::launch_game` reports each step as a
`launch://progress` event (`check`, `gameinfo`, `apply` for a modded launch,
`steam`; `active`, `done` or `failed` with a few words of detail) and refuses
with the code `already_running`, before changing anything, when the process
scan finds the game. The store (`launch`, `Launching`) shows the steps in
`LaunchModal`, then polls the new `game_running` command every 1.5 s for up to
two minutes (20 since 0.104.0, `lib/launchTiming.ts`) until the process appears. Events and the
command's answer travel separately, so a step never moves backwards, and a
successful answer marks every step before the wait as done. Hiding the dialog
does not stop anything; the launch button shows a spinner and reopens it, and
a hidden launch ends with a message. DMM's overlay also offers "Cancel"; DCMM
does not, because nothing of its own steps would be left to cancel once the
request is with Steam.

**NSFW default.** The choice existed as "Mature content (18+)" at the end of
Settings > Mods. It is now "NSFW mods: Hidden / Blurred / Shown" in a part of
its own, **Privacy & Content**, which also states what DCMM contacts. The
settings search matches keywords of each part, so "nsfw" finds it. The store
has a button that leaves NSFW mods out or lists them for the session, and
shown NSFW mods carry a label.

Small fix on the way: a mod version that already starts with "v" is no longer
shown as "vv1.2".

Checked for these three: 11 new UI checks (44 before, 55 now: five for the
store, one for NSFW, five for the launch dialog); and on Windows with live
data, as a portable test copy: "Most liked"
alone in a category, in a hero's category and with a search inside it
(ordered by likes each time; the logged requests carry name filter, category
and order together), the full-text fallback with its notice, leaving the
store and coming back, a restart (category and order kept), "Browse by Hero",
the settings search for "nsfw", Hidden / Blurred and the store's button. No
warning or error in that log. Known gap: with "Most downloaded" the cards
still showed likes and views, not the download count the list is ordered by
(closed in 0.16.0, when cards got download counts).

Release: CI passed on the 0.4.0 commit (tests, clippy, UI checks, both
`tauri build` jobs) before the signed release went to the `updates` branch;
the live test (`cargo test -p dcmm live_update -- --ignored`) accepted it.
The installed 0.3.0 on the test PC found 0.4.0 by itself, downloaded it and,
after "Restart and install now", was 0.4.0 and reported itself as the newest
version. `gameinfo.gi` kept its size and modification time through all of
the 0.4.0 testing.

## Linking a local mod to GameBanana (0.4.0)

Requested: for `.vpk` files downloaded before using the manager, find the
GameBanana page they belong to. GameBanana has no lookup by file. DMM solves
this with a database of file fingerprints on its own server ("Analyze Local
Addons"); DCMM has no server, and using DMM's would need its team's
permission. The choice made: link by hand, with DCMM suggesting candidates and
confirming them.

- **Suggest**: `linking::search_terms` turns the mod's name, the name of the
  file it was added from and its VPK names into search words (noise such as
  `pak01`, `dir`, version numbers removed), with the detected hero last. The
  UI searches GameBanana with them, or resolves a pasted address
  (`gamebanana::parse_item_url`).
- **Confirm**: `commands/linking.rs::link_compare` fetches the page's file
  list, orders it with `linking::plan_compare` (names that resemble the local
  file first; limits: 6 files, 768 MB each, 1.5 GB together), downloads each
  through `Http::download_to` (known hosts only, also after redirects; size
  limit enforced on the stream; cancellable), reads the packed files with
  `linking::read_units` and compares with `linking::compare`. The comparison
  uses the path, CRC32 and size of every packed file from the VPK directory,
  the same index DCMM keeps for conflict detection, so file names do not
  matter. Verdicts: `Identical` (every local VPK equals one VPK of the
  download, nothing extra), `MostlySame` (at least half of the local files
  identical), `SamePaths` (at least half share a path, contents differ),
  `Different`. It stops at the first identical file.
- **Link**: `link_mod` takes the verdict from the result the shell remembered
  for exactly that mod and page, never from the UI. `Identical` records the
  real file id and upload date; `MostlySame` records file id 0 with the
  matched download's name, so `updates::pick_update` offers the newest upload
  of that download; anything else is `Unverified`, file id 0, and the newest
  file is offered. `Manager::link_mod` sets the page's metadata and keeps the
  original path (`local_origin`) so `unlink_mod` can restore the mod exactly
  (covered by a test that compares the whole record).
- A fresh download that replaces a linked mod makes it a regular GameBanana
  mod (`link_kind` and `local_origin` cleared).

Related small changes: a "Local" filter in the library; Escape now closes only
the top dialog when a confirmation is shown above another dialog.

## Mods that arrive while Deadlock runs (0.4.0)

Requested: a mod downloaded while Deadlock is open should be switched off
automatically, in place of a warning that the change may break the game.

What was built (setting `holdWhileGameRuns`, on by default):

- A **new** mod (download, `dcmm:` link, local file) is installed with
  `Manager::install_as(.., enable_new = false)`: in the library, top of the
  load order, switched off. Auto-apply is skipped for that install, so the
  game folder is not touched at all. The download carries a note, the UI shows
  the note as an "info" message where it would have said "Installed".
- An **update** of an installed mod waits. Its files in DCMM's storage may be
  hard-linked into `addons` and open in the game, so replacing them could fail
  halfway; DMM's own text for its guard says the same ("Deadlock keeps those
  files open while it runs"). The download gets the status `waiting`, frees
  its download slot, and a loop looks at the process list every four seconds
  (cancel is checked every 400 ms). When the game is gone the normal install
  runs. What an install does to the library is asked from the core
  (`Manager::install_plan`), so a re-download of an installed file counts
  as an update too.
- Detection: `dcmm_core::game::is_game_process` decides from a process's name,
  executable path and arguments (pure, unit-tested); the shell's
  `services/game_process.rs` reads the process list with `sysinfo` and
  `services/hold.rs` combines it with the setting. A scan that fails counts as
  "not running".

Not part of the request and not built: switching the held mods on by itself
when the game closes, and holding back toggles, reordering and "Apply" while
the game runs (DMM asks before those).

Also changed: removing the last deployed mod now removes the then empty
`addons` folder as well (it was only removed when mods were switched off).

## Layout after Deadlock Mod Manager 2.3.0

The first version had its own layout and did not look like DMM. DMM 2.3.0
(portable build from the project's GitHub release) was then run on the test PC
next to DCMM and its screens were gone through one by one. What DCMM took
over, and how:

| DMM 2.3.0 | DCMM |
|---|---|
| Frameless window; title bar with profile chip, "Launch without mods", "Launch modded", sign-in, window buttons | Same, without sign-in; an "Apply" button appears there while changes wait. `decorations: false`, dragging through `data-tauri-drag-region`, window buttons through the window API (four permissions in `capabilities/default.json`). |
| Sidebar groups General / Mods / Servers (DMM: Custom Servers) / Customization, count badge on Mods Library, pale-blue selected entry, "Collapse menu" | Same groups and order. Mod Foundry and Performance do not exist in DCMM, so Customization is Crosshairs, Hero Skins, Stats. |
| Settings with a searchable list of parts; autoexec editor and themes inside Settings | `SettingsShell` draws the list (Game, Autoexec.cfg, Mods, Application, Privacy & Content since 0.4.0, Themes, Backups, Logging, Information). Autoexec and Themes stay pages of their own (`autoexec`, `themes`) that are shown inside that frame; the sidebar keeps "Settings" selected for them. |
| Dashboard: featured banner with category tabs, counters, "Browse by Hero", "Trending in ..." rows | Banner = the most liked mod of each of the six largest GameBanana categories (one request per category, failures of single categories are logged and skipped); counters; hero row from the Deadlock API (a click opens the hero's category in the store; until 0.4.0 it searched for the hero's name); "Popular in ..." rows for the three largest categories. It says "most liked"/"popular", because GameBanana's list API offers likes, not DMM's curated "featured" or "trending". Game folder state, updates and patch notes moved below. |
| Store: tabs, search, filters, sort, refresh; cards with picture, "By author", counts, date, install button, NSFW veil | Same arrangement; six cards per row at the same window size. Likes and views; download counts since 0.16.0. |
| Library empty state, Downloads with All / Active / Completed / Failed | Same. |
| Status bar: "Status:", indicator icons, "Check for Updates" | Same idea: an icon alone while a state is fine (words in the tooltip and for screen readers), written out when it needs attention. |
| Night-blue surfaces, periwinkle buttons, pale-blue selection, pattern behind the pages, sans text with a serif display face | Theme "Nocturne" (default) with the colors measured from DMM's screen; themes gained an optional `highlight` color for the selected sidebar entry. The pattern is DCMM's own drawing (an SVG mask filled with the theme's text color, so it follows every theme; it can be switched off). Fonts: Geist and Fraunces from npm (both OFL) instead of DMM's display font. |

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

## Not verified

- **The uninstaller**, and the setup's update mode after a failed installation
  or with the desktop shortcut deleted.
- **The MSVC-built application.** `npm run tauri build` passes on Windows and
  Ubuntu in CI (as do tests, clippy and the UI checks), and since 0.81.0 what
  it makes is started there once. Only the GNU cross-builds were used by hand.
- **The hold while the game runs, on Windows.** Mods were downloaded from
  GameBanana through the app on the PC (0.25.0 to 0.27.0, with permission),
  and Deadlock was started with mods in place through the launch dialog
  (19 December 2026). A mod arriving while the game runs was not tried, so
  the hold was never seen with the real game running (the detection was
  tested with pretend processes on Linux). No real comparison download was
  made for linking (its parts are tested separately). The launch dialog's
  wait gave up after two minutes there, before Steam had started the game.
- **Faster downloads and the move to another server against GameBanana.**
  Tested against local servers only; on the PC no download has used them yet.
- **The What's new window opening by itself on Windows.** It needs a start
  that finished an update, which the portable test copy cannot do; on the PC
  it was opened from Settings (0.21.0). The opening after an update is
  covered by the interface checks, and the installed copy shows it when it
  updates to 0.21.0.
- **Footstep sounds and the in-match camera of a fixed skin.** In the game
  (main menu, 19 December 2026) the fixed text was read and the fixed Tec-9
  skin loaded with a normal menu camera, but sounds cannot be heard from here
  and no match was played.
- **Checked on Linux only, not on Windows:** `dcmm:` links and dropping files
  on the window. (A second launch reaching the running window was seen on
  Windows, without files.)

## How the first versions were checked

| Check | Result |
|---|---|
| `cargo test -p dcmm-core` | 293 tests pass (292 without RAR support) |
| `cargo test -p dcmm` | 56 tests pass, 1 live test on request |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `npm run build` (type check + bundle) | clean |
| `npm run test:ui` | 133 interface checks pass |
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
kept busy, to make sure they do not depend on timing. For 0.4.0 they were run
nine times: eight passes (one with both cores busy) and one run, right after
the build machine had restarted, in which an older library check (searching
after a drag) failed. It did not happen again; that check now waits for the
drag to be over and reports what the search field held.

### Windows test

The application was run on a Windows 11 PC (1920x1080 at 125 % scaling) with
Deadlock installed through Steam, in portable mode, and operated on screen.

How the test build was made: no build tools were installed on that PC.
`dcmm.exe` was cross-compiled on Linux for `x86_64-pc-windows-gnu` (MinGW-w64
compilers, Rust's standard library built from source with `-Zbuild-std`,
because the prebuilt Windows target could not be downloaded there). It needs
`WebView2Loader.dll` next to it and the WebView2 runtime that Windows 11
ships. The installers published so far (0.2.0 to 0.21.0) are these GNU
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

**1.2.0.1: how mods work for others.** DMM has reports of broken mods on its own server,
with an account. On 27 December the choice fell on a server without any: nobody signs in,
and nothing is stored that is about a person.

- `server/` is a Cloudflare Worker with a small database, on the free plan. For each file of
  a mod it counts who said what: it crashes the game, looks wrong, sounds wrong, does
  nothing, works. DCMM goes on without it when it does not answer.
- With an answer goes a mark, made of a secret on this PC and the number of the file. By it
  the server knows a second answer about the same file and replaces the first. The marks of
  two files cannot be connected, so nobody can see what else somebody said.
- The questions name files somebody has, so nothing is asked before a yes: in the setup for
  the first start, or once on the Dashboard.
- The numbers are what people pressed, and nobody checks them. So they are a hint: the mark
  "Reported" needs two people and more who say broken than works, and it never stops an
  installation. A newer file of a mod starts without answers, because that is how an author
  repairs one. "It works" counts for one version of the game only.
- DCMM learns the server's address from the version files it looks at for updates, signed
  with the key of the releases. So the server can move, or end, without a new version, and
  this version could be built and tried before there was an address.
- What the review of 28 December found in it: DCMM asked its server again at every change of the
  library while the server did not answer, and leaves it alone for five minutes now, unless
  somebody presses a button. "Take back everything" stopped after 20 answers, which is what the
  server takes in a minute; it waits and goes on. And the server took votes that a website had
  the browsers of its visitors send, counted each address of an IPv6 connection by itself, and
  read thousands of rows for a far page.

**1.2.0: the third version on the Stable channel.** Asked for on 30 December. It is 1.1.2.1 under
another number: nothing in the program differs but the number and its notes.

- It is announced in both channels, so nobody on Experimental stays behind a number that is
  higher than theirs. For them nothing changes.
- An older installer was called `DCMM-1.2.0-setup.exe`: that of 1.0.0.2, from the time when each
  version had a middle number of its own. No version file names it any more, and it made way.
- The page with the setup programs said of every Stable version that it was tried in the running
  game. 1.1.2 and 1.2.0 were tried on real Windows computers, but with a made-up game, so the page
  says "tested" now.
- The Experimental versions after it start again at 1: 1.2.0.1.

**1.1.2.1: nobody waits for the library.** The mistake behind 1.1.1.2 was in other places as well,
so each place that keeps the library for long was looked for and taken apart:

- **A download, and files dropped on the window**, are unpacked before the library is asked for
  (`archive::Unpacked`), into a folder of their own that is deleted at the end whatever happens. The
  library then only moves the VPKs into place. The first look at the new mod comes after that, and
  applying it to the game last. There is one way for all files now: the core has no other install of
  an archive any more.
- **Many mods from another mod manager** come in one after the other (`interchange::Import`), and
  whoever waits gets the library between two of them. The window shows the same progress as for mods
  of the game's folder.
- **After an update of the game** everything DCMM knows about the mods is out of date, so the first
  answer to the window took as long as a look at all of them. Now the mods that need one are only
  counted (`Checker::knows`), nothing is said about them yet, and the window asks for the look once it
  is there. What is in the game counts as right until then: a fixed mod does not look as if a change
  were waiting, and whoever applies something in between gets all fixes. The question about outdated
  mods before a launch waits for the look, for 45 seconds at most.
- **The folder of the mods stays where it is** while files are on their way into it beside the library
  (`FilesComing`). Moving it empties its folder for files on their way, and would have taken it from
  under them. Settings > Storage says so and asks to let that finish first.
- The test that ends DCMM's core at any moment also takes files of the game's folder over now, and
  finds each of them again, in that folder or as a mod.
- **The only copy of somebody's file went with age.** Since 1.1.1 files that somebody put into the
  game's folder by hand are kept in an automatic snapshot before another one is restored over them.
  Five automatic snapshots are kept, so five updates later the files were gone for good. That test
  found it, where the five follow each other within a second. Such a snapshot knows now what was taken
  out of the folder (`Snapshot::taken_out`; for older ones DCMM's list in it tells), and only goes with
  age when each of those files is somewhere else, byte for byte: in the game's folder again, as a mod
  in the library, or in another snapshot. Settings > Backups marks it, and asks before it is deleted.
- A move of the mods that was cut off at one certain moment left an empty file in the former folder,
  and so the folder. Such a file goes like other half things now.

**1.1.2: the same for Stable.** The repairs of 1.1.1.1 and 1.1.1.2 came to Stable at once, because the
page with the setup programs calls the Stable one the one to take: whoever is new meets its setup,
and the button that 1.1.1.2 is about, on the first start. The list for NSFW mods in the Mods Library
is not in it, because the third number is for bugs only. The two repairs at the end of 1.1.2.1 are in
it as well. Copies that follow Experimental have more than 1.1.2 and go on from 1.1.1.2 to 1.1.2.1.

**1.1.1.2: mods that are there already.** A friend of ZZ's started DCMM for the first time, with
eight mods in the game's folder, and "Add all to the library" in the setup did not come to an end.
His report was not there yet when this was made, so it is not known what took so long on his PC.
Tried on a Windows computer of GitHub's with eight files of 750 MB together, the button of 1.1.1
needed half a second; with an internet connection that swallows everything as well. What can take
long was measured with the real game and eight real mods, and all of it is changed:

- **Everything happened with the library held.** The files were copied into it, copied or linked back
  into the game's folder, and then each mod was held against the game's own files: its models, tables,
  layouts, and what its files name. On a slow drive that reads as much again as the mods are big.
  Whoever wanted something of the library waited: also the setup, which saves a setting when it is
  closed. Now the files are brought first (`Taking::bring`), which needs nothing of the library, and
  the first look at them has a checker of its own (`FirstLook`), whose findings the library takes over
  at the end. With those eight mods the library is held for two milliseconds at a time. Before, it
  was three and a half seconds in one piece, on a fast disk.
- **Nothing is copied that need not be.** On the same drive a file gets a second name. And the one in
  the game's folder stays there: it goes into the list of what DCMM placed (`deploy::adopt`), so the
  next "Apply" finds it in its place, or moves it up. Should DCMM be closed in the middle, the game
  has every file it had.
- **The order was the wrong way round.** Each mod went on top, so the last file of the folder came
  first in the library, while for the game the lowest number wins. Each gets its place by its number
  now, also between mods that are there already.
- **A file that is no VPK** ended the whole thing with an error, each time again. It is left out and
  named.
- The look at the game's tables after an update of Deadlock was meant to come eight seconds after the
  start, but the first list of the library already asked for it, so the window waited for it. Nothing
  is read now when nothing is asked, and the look runs beside the library as well.
- `state::lock` remembers who has the library (`file:line`). After five seconds that is in the log when
  it is given back, and the watch that looks after the window names it while it still goes on. A report
  written meanwhile has it, too.

**1.1.1.1: NSFW mods in the library.** Asked for on 29 December with a picture of the Mods
Library: which of the installed mods are NSFW?

- It is the store's list (`NsfwList.tsx`) with other words: shown, hidden, only. It says how many
  there are, and it is only there when there are some. Hidden means left out of the list; the mods
  stay installed and switched on, and the list says that.
- DCMM keeps GameBanana's mark with each mod since the first version. Tried with the real store,
  three of eight marked mods had none: a list says whether a mod has content ratings, but the mark of
  an installed mod comes from its page, which names the ratings instead and is veiled for some of
  them only. DCMM looked at the veil. The names count now (`is_rated`), and each search for updates
  asks for the marks of what is installed, one request for up to 50 mods. A mark never goes by itself.
- The store also counts mods whose name says it; the library did not. The core names those now with
  every look at the library (`Manager::nsfw_by_name`), by the same words.
- The first picture of it showed a mistake: a mod that is switched off is drawn grey, and that style
  took the place of the blur. With "Blurred" in the settings, which is where every copy starts, its
  picture was plain to see. So were the pictures on the Downloads page, and those of installed mods
  that are NSFW by their name. One rule decides for all of them now (`lib/useMature.ts`).
- A mod's window that was opened again before its notes were saved showed the ones from before. One
  check on GitHub's computers fell over that now and then. It shows what is on its way to the disk
  now, and in the check the disk is slow, so it is the same each time.

**1.1.1: the repairs of a review.** On 28 December the review of the versions that waited for
the server found two serious mistakes, which were in 1.1.0 as well: moving the mods to another
folder, and restoring a snapshot, could lose files. ZZ's answer: repair them and put them on the
Stable channel at once, as 1.1.1. It is 1.1.0.1 with every repair made since, and without the
new features, which go on from here as 1.1.1.1 and so on. Like 1.1.0 it is announced in both
channels.

What was found by the review, and by trying DCMM under conditions that nobody here has, on
GitHub's Windows computers with a real firewall, real drives and Windows' own protections:

- **The protection against ransomware** ("Controlled folder access") keeps a program out by
  saying "file not found" where it wants to make something, and "access denied" where it
  wants to write. DCMM passed the first on, which sent people looking for a file. Both are
  told as what they are now (`Error::Denied`), with the usual reasons beside them.
- **A copy on the desktop** lies in a folder which that protection guards. DCMM could not
  even make its log there and ended with "failed to initialize plugin". It looks at its own
  folder first now, and says how to let it in or that it can be moved. The first try at this
  made an empty file, which that protection lets through; it takes a folder with a file in it.
- **Empty files left in the game folder** are the other side of that: DCMM writes a new file
  beside the old one and swaps them, and could neither fill nor delete it. They go before the
  next change to the game.
- **Write protection**: a protected `gameinfo.gi` was no problem, and neither were protected
  mods. The list of what DCMM placed there was, because it is replaced as a whole. For files
  of its own DCMM takes the protection off.
- **A window that stands still.** In one of the runs with random clicks the window stayed as it
  was. On a computer without Steam, "Verify game files" hands Windows a link that only Steam
  takes. Windows asks which app should open it. That command ran on the thread that draws the
  window, and there it waited for an answer nobody gave. What DCMM opens is handed over beside
  that thread now (`services/opening.rs`), and nothing waits for it longer than five seconds.
  When no program takes links for Steam, DCMM says that itself and Windows is not asked.
- **A page that crashes.** That run looked like one at first, so there is help for that now,
  too. DCMM listens for it (`services/page.rs`), loads the page again, or starts itself again
  when the whole web view is gone, and offers a report. A page that crashes four times in a
  minute is left alone.
- **The same without a frozen window.** All tasks share one thread for each core. Tauri's file
  window keeps one of them until it is closed, a link that Windows asks about kept another. In
  the runs with random clicks nobody closes anything: three file windows and one link, and on
  a computer with four cores no command had an answer any more. There are six threads more.
- Nothing in the log had pointed to either. Now it names a command that held the window up,
  and says when the window has not answered for ten seconds (`services/window_thread.rs`).
  Looking for more of the kind, three commands were found with which the window waited for the
  library, which is busy for as long as a big mod is unpacked, and a dozen tasks that did. The
  buttons for downloads write their queue beside the mods, which can be on a drive that sleeps.
  A test keeps the list of the commands that may run on the window's thread.
- The queue was written by whoever changed it, without waiting for each other, so an older
  state could be written last. A test with eight threads found it at once; they take turns now.
- **Dates** followed the language of the PC, so that a Persian one showed the year 1405 in
  the middle of English words. They are English now; their order and the clock still follow
  the country.
- **A window that stays empty.** The first try at those dates asked for the country of the
  PC's language. A Linux without a language calls it "c", which is no language to the browser
  inside DCMM: it threw an error while the page was still loading, and the window stayed empty.
  Nobody got that version; the check that starts the program on GitHub's computers found it.
  An error of that kind had nobody to tell: what shows errors is part of the page. So the first
  thing the page loads now is a small net (`src/lib/early.ts`) that needs nothing else of it. It
  says what broke, writes it to the log, makes the usual report and can close the window.
- For the case that not even that runs, DCMM waits for the page's first question. If none has
  come after 90 seconds, a plain message of the system says so, offers the report, and names the
  web view if it is older than the ones the page is made for (105). To see how old it may be,
  the whole interface was opened in Chromium 103 and 106, both from 2022: every page works.
- **Contrast themes of Windows** give a page a handful of colors and take all others away.
  Every page could be read with one, but a switch looked the same on and off, and neither the
  page that was open nor the tab that was chosen was marked. `styles/contrast.css` gives those
  parts the theme's own color for what is chosen, and leaves swatches and theme previews alone.
- **A PC whose date is wrong** (an old one with an empty battery on its board) can load nothing:
  every certificate looks expired, or not valid yet. DCMM said "Check your internet connection"
  for that. Now it names the date it sees. Settings > Network knew the case, but looked for
  English words, and Windows gives its reasons in the language of the PC; both go by Windows'
  numbers now. (Tried with the year 2041: Windows Server 2022 refuses, the newest Windows copes
  by itself. In the same trial DCMM refused certificates that were not trusted, too old, or made
  out to somebody else, and took a right one.)
- **Started as administrator**, a program gets no files dropped on it from programs without
  those rights, such as the Explorer: Windows shows a sign that it is not allowed and gives no
  reason. Many players start everything that way. DCMM works without it (the Server Picker asks
  for itself), so it says so, once, and the log and a report say it too.
- **Two DCMMs on one library.** A second start hands over to the DCMM that is open. Windows
  does not let it reach one that runs as administrator, and it is not told that there is one:
  it opened as well. Both had the library in memory and wrote all of it at each change, and the
  second cleared away the first one's unfinished downloads. The data folder is locked now while
  DCMM is open (`services/alone.rs`). GitHub's computers have no question about an
  administrator's rights, so the trial there takes away the name by which the second one finds
  the first. Before the change two were open then, and the second said that DCMM had crashed.
- **The Server Picker with a real firewall.** On the test PC its question of Windows' could
  not be answered, so the rules had never been written for real. On GitHub's Windows they
  were: a copy of another program in Deadlock's place no longer reached the blocked
  address and still reached the others, all other programs reached both, rules of the
  Deadlock Server Blocker were taken over, and the uninstaller took DCMM's rules with it.
  One thing did not work: `netsh` refuses a rule for a folder with a percent sign.
- **A review** of everything since 1.1.0, asked for on 28 December, line by line:
  - Moving the mods to another folder on the same drive renames three folders. If the second
    could not be renamed (a program had a file in it open) and the first could not go back
    right away, DCMM went on by copying, and took the first for what an earlier move had left.
    All mods were deleted then, or stayed where DCMM does not look (seen on a real Windows with
    1.1.0.1). Now a move is written down before it begins, with what was renamed and is nowhere
    else, and that is never deleted. A move that was cut off by the PC going off is taken back
    at the next start.
  - Restoring a snapshot replaced everything in the addons folder, also files DCMM had not put
    there. They are kept in an automatic snapshot first, and that one does not push out the one
    that is being restored.
  - Notes on a mod are saved when the field is left. Escape and a click beside the window took
    the field away without that, so they were lost. Every dialog leaves its field first now.
  - A designed crosshair and typed commands were gone after a look at another page
    (`useDraft` with a name keeps them), and a preset replaced one's own without a way back.
  - Links that websites opened DCMM with were kept for a page that is not there yet, and never
    forgotten: a page that opened again after a crash would have shown the last one once more.
  - Two of the 544 Rust packages have a known problem. In `curve25519-dalek` it is in a part
    that is not built here. In `zbus` (Linux) another program on the same PC can cut DCMM off
    from the desktop's messages; Tauri's plugins use the same version, so it goes when they
    move to a repaired one. The JavaScript packages have none.
- What was tried and was fine: folders with long and unusual names, `gameinfo.gi` and mods
  that are write-protected, exFAT and FAT32 drives for the game and for the mods, a PC without
  WebView2, taking DCMM off and installing it again with and without its data, a shared
  profile between two PCs with real mods, and some 45,000 random clicks.

**Ended at any moment.** A move of the mods that was ended from outside, on GitHub's Windows
computers, led to a start that did nothing. So the whole core was put to that test: a program
beside it installs, updates, moves, restores and deletes mods at random, is ended after up to a
quarter of a second, and another one looks whether every mod has the files the library speaks
of, whether files put into the game by hand are still there, whether anything half done is left,
and whether applying the mods gives the game what it should have
(`crates/dcmm-core/tests/cut_off.rs`).

- **Applying had to be pressed twice** after a deployed file was gone, also without any crash: the
  result was the same list of files as before, so it was not written, and what was on its way
  stayed noted.
- An update that was cut off between its two last steps left the new files with the old entry
  when both versions had files of the same names. The old entry lies beside the old files now
  (`mod.json`, or `was.json` when they are not to be kept), and the next start goes by it.
- What is deleted loses its record first. Snapshots and kept versions that were half deleted had
  theirs, were listed, and could be put back; a snapshot emptied the game's folder first and
  then found its files missing. Both are looked through before anything changes now.
- A snapshot is put back like a deployment: under another name until a file is whole.
- Small things that stayed for ever: halves of snapshots, temporary files in `store/` and beside
  a mod, an empty folder of a move that had hardly begun. A damaged list of a mod's contents is
  made anew.
- A program that was ended while Windows still writes for it (a mod of 900 MB in the tests)
  stays for some seconds: its windows are gone, its names are taken. The single-instance plugin
  ends a second start then without a word, because there is somebody to hand over to and
  nobody who takes it. `services/alone.rs` looks before the plugin does and waits, up to half a
  minute; after that it says why DCMM does not open.
- A DCMM that is there and does not answer for 12 seconds got the second start's message, and
  that one ended as well. Now the second one asks whether it should end the first and open.
  Every file DCMM keeps is written beside the old one and then takes its place, so nothing is
  lost by it.

**1.1.0.1: a full disk, odd archives and SOCKS5 proxies.** While the next features waited for
a server, the things that nobody had ever tried for real were tried with the real program.

- **A full disk.** A small disk was filled to the last byte, once the one with DCMM's data
  and once the game's. A change that could not be saved gave a message and stayed in the
  memory all the same: the core had the mod switched off, the window and the file had it
  switched on, and the next change saved both. Now the core goes back to what is in the
  files (`Manager::take_back`). A test lets the disk run full at every write in turn, for
  19 kinds of changes, and compares what DCMM shows with what a new start finds.
- That test found more. A mod was removed, or a kept version put back, with its files gone
  and its entry still there. Both work like an update now: the old files go aside and
  come back when the library cannot be saved.
- On a full disk nothing could be removed either, because that has to be written down
  first. So DCMM keeps 4 MB in `reserve.bin` and gives them up when it needs them. In the
  game folder, what goes makes room before anything is written.
- **Archives.** Every way 7-Zip and others have to pack one, 40 files. All kinds of 7z but
  Deflate64 were read, and all of zip but PPMd and XZ, which were only switched off. A
  password ended in "UnsupportedCompressionMethod", half a download in "Could not find
  EOCD": both say now what to do. A zip that holds one zip per version said "no .vpk files
  were found"; the archives inside are opened now, one level deep, when there is no VPK
  beside them. Macs write names in UTF-8 without saying so.
- **Proxies.** A SOCKS5 proxy never worked: the HTTP library has a switch for them that was
  off, and without it speaks HTTP to every proxy, without a word.
- **Another drive** for the mods was fine.

**1.1.0: the second version on the Stable channel.** Asked for on 27 December, after reports
of problems (1.0.0.27) and the check of all logs that were to come first. It is 1.0.0.30
under another number: nothing in the program differs but the number and its notes.

- It is announced in both channels, so nobody on Experimental stays behind a number that is
  higher than theirs. For them nothing changes.
- Copies of 1.0.0 on Stable count in the old way. For them the same installer stands in
  `stable.json` as 1.1000.0.
- An older installer was called `DCMM-1.1.0-setup.exe`: that of 1.0.0.1, from the time when
  each version had a middle number of its own. No version file names it any more, and it
  made way.
- The Experimental versions after it start again at 1: 1.1.0.1.

**1.0.0.30: server cards, small mods in them, and new numbers for versions.** A server behind relays has another address after every start.
Pasting it anew each evening is what 1.0.0.29 still asked of friends. The host's side, written
by the chat that builds ZZ's mode, puts a small file on the web at every start; DCMM's side
is this version. The two chats agreed on the file in a document both can read, and hosts
find it in [SERVER-CARD.md](SERVER-CARD.md).

- "Your list" keeps the card's address and what it said last. The list shows the name, the
  map and when the server started. It never says "online": a server that stops, or whose PC
  is switched off, cannot take its card back.
- Join reads the card again and then does what it does for any server: it shows the files
  the card names, fetches them after a yes, and goes to the address. If the card cannot be
  read, it says why and offers the last address with its time.
- The card is somebody else's word. It is read over https only, also after a redirect, from
  no address in the home network, up to 7 MB, for up to ten seconds. The server's address
  in it has to pass the same check as a typed one. It starts nothing and fetches nothing.
- Most cards will be on GitHub, and people copy the address of the page they see: of the file,
  or of the repository, where the card is the `server.json`. DCMM turns
  it into the one of GitHub's API: there a change shows within a second, while the plain file
  can be five minutes old. The API answers 60 times an hour without a login, and for a
  minute it repeats its last answer to the same question: on the test PC the card was read two
  seconds after a change and came as it had been before. So DCMM makes each question a new one. So a card is
  read when the list is opened, at Refresh and at Join, never by itself; after the limit the
  plain file is read, and DCMM says that it can be old.
- That also showed what the game does with an old address: it tries for ten seconds and opens
  the hideout, and DCMM said nothing, because it waited for a line the game never writes then.
  Now it says that the server is off or has another address.
- The game looks for a server's files only when it starts. For a server that needs some,
  Join now offers to close an open game first, as it does since 1.0.0.29 for servers behind
  relays. Not when the game was started for such a server already: then it has them.
- While this was being tested, the host's side moved to a secret page: a gist, which only
  those find who have its address. GitHub's API answers with all files of a gist at once,
  and with a cut one above a megabyte; then the whole one is read at the address the answer
  names, which is the one of that very version. The address is a secret, so it is in no
  message and no log line: `for_log` makes `gist.github.com` of it, errors of the web client
  are written down without their address, and the list shows it nowhere. A gist has many
  addresses, and the one behind "Raw" stays at an old version for ever, so what somebody
  pastes becomes the address of the page. GitHub promises that whoever has the address of a
  secret gist sees it without a login, but it says so of the page. Should the API not know a
  gist, the plain file is read.
- A card can bring small mods with the file itself inside (`server_mods.rs`), because ZZ's
  mode hides a text of the game that makes no sense there. Deadworks has a way of its own
  for that, in which the game loads a file while it joins and drops it when it leaves; on
  the test PC Deadlock crashed in two of five such steps. As a mod that the game loads when
  it starts it did not. So DCMM lays it into Deadworks' folder before it starts the game for
  that server and takes it out at the end of the visit, together with the lines in
  `gameinfo.gi`. That also keeps one server's mod away from the next server.
- Asked for the same evening: 1.x.0 is a version for Stable, 1.x.1 the same with reported
  bugs fixed, and a fourth number counts the Experimental ones (`1.0.0.30`). The copies out
  there cannot read four numbers, so none would ever have updated again. The version files
  have a new place now, `channels/`, and the old `latest.json` offers this installer a last
  time under a number of the old kind, 1.30.0. DCMM reads the record such a copy leaves
  behind in the old way: otherwise it would take the update for one that did not work and
  start the installer again.

**1.0.0.29: servers behind Steam's relays.** ZZ runs a mode of his own on his PC and plays it
with friends. The server has no open port: players reach it through Valve's relays, by an
address such as `[A:1:3481551874:53236]` that they typed into the game's console. DCMM took
that for an IPv6 address, asked it in vain, called the server offline, and gave Steam a link
that leads nowhere.

- `place.rs` reads what somebody types: a name or an IP as before, or a Steam address. That
  one ends up on a command line, so it has to be exactly `[A:n:n:n]` or `[G:n:n]`; anything
  else is refused with the reason. The command people send each other (`connect ...`) is
  taken as well. IPv6 addresses are read by the standard library now; before, any letters
  from A to F in brackets passed for one.
- Such a server answers no question from outside the game. So none is sent, and the list says
  "Steam relay" where the ping would be, not "offline": nobody can know that.
- Tried in the real game before it was built, on the test server of ZZ's mode.
  With Deadlock closed, `steam.exe -applaunch 1422450 +connect [A:1:...]` brings the game
  onto the server. With Deadlock open, nothing did: `steam://run/1422450//+connect%20[A:1:...]/`
  makes Steam open a window with a question first, `-applaunch` waits five seconds for the
  earlier game to end and gives up, and `steam://rungame/...` left no trace in the game's log.
  (`steam://connect` wants an address with a port.) So for an open game DCMM offers to close it
  and start it again for the server, or copies the command for the game's console. Steam starts
  nothing until it knows that the game is gone, which took four seconds; DCMM waits for that
  line in Steam's log.
- A password goes in front of `+connect`. It stands on a command line then, so it cannot have
  spaces, quotes or semicolons in it, nor begin with + or -. DCMM's log, its notes about
  sessions, and with them a report about a problem, get three stars in its place.
- The address of such a server changes at every start, so a server of one's own list can be
  changed now, with a pencil. Before, it had to be forgotten and added again.

**1.0.0.28: why a community server turns the game away.** On 27 December the test PC joined a
real community server for the first time, with 1.0.0.26. DCMM did its part: the list of files,
the game started by Steam with `+connect`, the connection made. Then the server and the game
disagreed about their "class tables" and the game opened the hideout, without a word that a
player would understand. The server ran another version of Deadlock.

- Nothing in the public list tells the version: it says "48", the number of the network
  protocol, for every server. But a Deadworks server names its maps with checksums, the
  game's own among them. When Valve's `dl_midtown` there is not the one here, the versions
  differ. (The same map does not prove the same version: an update can leave it alone.)
  Both servers that answered that day had another one.
- The list asks each server for that after it answered, and marks it. Reading the own map
  (1.2 GB) for its checksum takes some seconds, once after each update; the result is kept
  with the file's size and date, as before.
- DCMM joins a server with the game closed the way it starts the game otherwise, so the
  launch options count, and `-condebug` makes the game write its console log. There the
  reason stands: `NETWORK_DISCONNECT_DIFFERENTCLASSTABLES`. DCMM looks for it for four
  minutes and says it in a sentence. A server with a password, and a game that is open, are
  still told by `steam://connect`; then it only works when the log is written anyway.
- The message at a failed start was tried in Wine that day: when DCMM fails so early that no
  folder is known, "Yes, report it" did nothing. It opens the filled-in page now.
- One of the two servers with files of their own had them on a "quick tunnel" address
  that anybody can open without an account. DCMM's warning says whose address it is; these
  files were not fetched.

**1.0.0.27: reports of a problem.** Asked for on 27 December, before anything newer than
1.0.0 goes to the Stable channel: how does somebody send a file that shows how an error
happened, and is there a line in the log for every error?

- The file existed since 0.62.0, as a troubleshooting bundle in the settings. Nobody was
  told about it when something went wrong. Now an error message has "Report" if it tells
  of a fault (a refusal with a reason, such as no connection, has none), and so has a page
  that broke; the status bar has it at any time and offers the last error.
- The file begins with `problem.txt`: what the person wrote, the error, the last steps in
  the window, and what the rest of DCMM wrote in that minute. The window keeps its last 120
  lines for that itself, so they are there when the log is set to errors only.
- DCMM has no server for reports and sends nothing. It opens the page for a new issue on
  GitHub, filled in; the person drags the file in. That page is public. So the names of the
  home folder, the PC, the Steam profile and account, and the numbers of Steam accounts are
  replaced in every text. The last of these were in the bundle until now, in the names of
  Steam's folders (`userdata\736...`).
- A crash of DCMM itself is noticed: a file is there while it runs. After Windows was shut
  down the file is there, too, so it names the Windows session, which is kept in a part of
  the registry that Windows forgets at sign-out. What Rust calls a panic is kept with its
  place in the program, and the window hears of it at once.
- When DCMM cannot open its window (no WebView2, no data folder) there was a message in one
  of these cases and silence in the others. Now all of them say why, and offer the file.
- The library can be busy with the very thing that hangs. A report waits four seconds for
  it, and is written without it then.
- The search for silent errors went through every place that reads or writes a file or a
  folder, throws a result away, or catches an error: 94 had neither a line nor a reason.
  Most were harmless and have the reason now. The rest have a line: a folder that could not
  be read looked empty, and a kept file that could not be read looked as if it were not
  there. One of them mattered: a mod that was downloaded but could not be installed said so
  on the screen and nowhere else. `scripts/quiet.mjs` looks for new ones at every build.
- Tried with the whole program: killed and started again, closed and started again, broken
  on purpose, and a report written each time.
