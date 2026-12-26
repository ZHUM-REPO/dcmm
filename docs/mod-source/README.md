# A mod source you can copy

DCMM can show mods from other sites next to GameBanana's. Such a site needs no
server of its own: a few JSON files, the mods and their pictures on any web
space with https are enough. This folder is one, and it works as it is. Add it
in DCMM under **Settings > Mod sources** with this address:

```
https://raw.githubusercontent.com/ZHUM-REPO/dcmm/main/docs/mod-source/source.json
```

Its two mods hold a few lines of text and change nothing in the game.

The format is called "dmm-source". Deadlock Mod Manager made it and
[documents it](https://docs.deadlockmods.app/developer-docs/build-a-mod-registry)
for everybody, so a source works in both programs. What you need of it for a
start:

## The files

- `source.json` describes the source. `sourceId` is its name for programs and
  never changes; `networkOrigins` names every host it uses, for its lists
  (`api`), the mods' files (`downloads`) and pictures (`media`), as `https://`
  and the host, without a path. People see these hosts before they add the
  source, and DCMM asks no others.
- `list.json` has the mods. Change `snapshotId` whenever you change the list.
  With many mods, split it: `nextUrl` names the next page, `null` ends the list.
- `files/` and `pictures/` hold what the list names. Addresses in a JSON file
  may be relative to that file.

## Your own mods

1. Copy this folder and give it a `sourceId` and a `name` of its own. Put the
   host of your web space into `networkOrigins`.
2. For each mod, add an entry to `items` with an `id` that stays the same. Say
   honestly whether it is NSFW (`isNsfw`): one that says nothing is left out for
   everybody who hides NSFW mods.
3. For each file, write down `size` and `sha256`. DCMM compares both with what
   it downloaded and throws away what does not fit. On Windows, PowerShell has
   the checksum: `(Get-FileHash my-mod.zip).Hash.ToLower()`.
4. When the files of a mod change, change its `contentRevision` and `updatedAt`.
   When only its texts change, leave `contentRevision` alone.

`contentType` is one of `skins`, `models`, `gameplay`, `hud`, `maps`, `music`,
`ability-sounds`, `weapon-sounds`, `voice-lines`, `kill-sounds`,
`killstreak-music` and `other`; `hero` is the hero's name in small letters with
dashes (`lady-geist`, `mo-and-krill`). Files are `.zip`, `.7z`, `.rar` or `.vpk`.

## What DCMM does with it

- It reads the description and the list when somebody opens the source in the
  Mods Store and the last time is more than half an hour ago, presses "Read
  again", or has mods from it and looks for updates.
- Another `contentRevision` is an update for everybody who has the mod. Keep the
  `id` of a file through all versions, so that DCMM knows which one it replaces.
- It asks for at most 1,000 documents each time. Put everything into the list
  itself, as here, rather than behind a `detailUrl` for every mod.
- A source that names other hosts than when it was added is not read until
  somebody has looked at the new ones.
- Before a mod from it is installed, DCMM says that nobody has checked it, unless
  somebody switched that off for this source.
- Not used yet: dependencies on other mods (such a mod is left out).

## Earlier versions

With `"capabilities": { "releaseHistory": true }` in `source.json` and a
`releaseHistoryUrl` at a mod, its page in DCMM has a list of earlier versions to read
about, as `history/example.json` has them: the releases, newest first, in `items`, with
`nextCursor` `null` at the end. A program that answers can give a mark there instead;
DCMM asks for the next page with `?cursor=<mark>`, and the address can stand in
`source.json` for all mods (`releaseHistoryUrlTemplate` with `{listingId}` in it).
Installed is always the newest version.

## Parts to choose from

The second mod of `list.json` has them. `installation` with `mode` `components` names
the VPKs in your files as parts (`components`), those that always belong to the mod
(`requiredComponents`), and groups of the others with how many of each may be chosen
(`choiceGroups`). Every part is in exactly one of these places. People choose on the
mod's page; DCMM fetches the files that the choice needs and uses only the VPKs that
were chosen. Keep the `id` of a part through all versions: an update keeps what was
chosen by it.

## Buttons on your website

```
dcmm://sources/add?url=<address of source.json>
dcmm://sources/install?url=<address of source.json>&source=<sourceId>&listing=<id of the mod>
```

The first opens DCMM on your source, the second on one of its mods; `&artifact=<id>` at
its end marks one of the mod's files. Encode every value, in JavaScript with
`encodeURIComponent`. These are the addresses Deadlock Mod Manager has, with another
scheme at the front, so one script can make both. Somebody who does not have your
source sees its addresses first and decides; a button never installs anything by itself.
It does nothing where DCMM is not installed, so put a link to your `source.json` beside
it.
