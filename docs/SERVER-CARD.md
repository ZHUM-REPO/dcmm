# Server cards

A server that players reach through Steam's relays has another address after every
start. A server card is a small JSON file on the web that says where the server is
right now. Players add the card's address to DCMM once (**Server Browser > Your list >
Add server**); from then on **Join** reads the card and goes to where the server is.

The host, or a program on the host's PC, writes the card again each time the server
starts.

```json
{
  "format": 1,
  "name": "Friday night defense",
  "address": "[A:1:3481551874:53236]",
  "started": "2026-12-27T13:20:05Z",
  "map": "dl_midtown",
  "password": false,
  "rules": { "dw_ver": "1" },
  "files": [
    { "name": "targets.vpk", "sha256": "e39cdb...51b6b7", "size": 4018, "data": "NBKqVQ..." }
  ]
}
```

| Field | | Meaning |
|---|---|---|
| `format` | needed | `1` |
| `name` | needed | The name in the list, up to 64 characters. A name the player typed comes first |
| `address` | needed | `[A:1:...]` or `[G:1:...]`, the server's Steam address, or `host:port`. `null` says that the server is closed |
| `started` | | When the server started, in UTC |
| `map` | | The map it plays |
| `password` | | `true` if DCMM should ask for one |
| `rules` | | What a Deadworks server would answer when it is asked for its rules. `"dw_ver": "1"` offers players Deadworks' additions to the game's interface; `dw_maps`, `dw_addons` and `dw_fastdl` name files of the server's own |
| `files` | | Small mods for the server's players, with the file itself inside: see below |

A server with Deadworks writes its Steam address into its console when it starts, in the
line with `ServerSteamID=`.

## Where it can be

- Any place that gives the file out over **https**. DCMM reads up to 7 MB and waits up to
  10 seconds.
- On a **secret page** on GitHub, a [gist](https://docs.github.com/en/get-started/writing-on-github/editing-and-sharing-content-with-gists/creating-gists)
  with a file called `server.json`: only those find it who have its address,
  `https://gist.github.com/<owner>/<number>`. That address stays the same when the file
  changes. DCMM asks GitHub's API for it, as below, and keeps the address out of its log
  and of reports about problems: they say `gist.github.com` and no more.
- In a public repository on GitHub. Players can use the address of the file's page
  (`https://github.com/<owner>/<repository>/blob/<branch>/<file>`). If the file is called
  `server.json` and lies in the first folder, the address of the repository is enough:
  `https://github.com/<owner>/<repository>`. DCMM asks GitHub's API, which shows a change at
  once. The plain file at `raw.githubusercontent.com` can be five
  minutes old. The API answers 60 times an hour for each home connection; after that DCMM
  takes the plain file and says that it may be old. DCMM reads a card when the list is
  opened, at **Refresh** and at **Join**, never by itself.

A card starts nothing and downloads nothing. If its rules name files, or it brings some,
the player sees the list first, with where they come from, and decides.

## Small mods in the card

A mode can show something that Deadlock itself does not have. What that takes can lie in
the card: up to five files of up to 1 MB each.

| Field | Meaning |
|---|---|
| `name` | What the player reads in the list |
| `sha256` | The checksum of the file, 64 hexadecimal digits |
| `size` | Its size in bytes |
| `data` | The file as base64 |

- Each has to be a whole VPK with everything inside, not one that needs `_000.vpk` beside
  it. One whose size or checksum is wrong is left out, and the player is told.
- The player is asked before the first use, and again when the checksum has changed.
- DCMM puts them into `citadel/deadworks_mods` right before it starts the game for this
  server, as `pak02_dir.vpk` or the next free name, and takes them out again when the game
  was closed. So they are there on this server only. `pak01_dir.vpk` in that folder belongs
  to Deadworks and is left alone.
- The game loads them when it starts. If Deadlock is open already, DCMM offers to close it
  first.
