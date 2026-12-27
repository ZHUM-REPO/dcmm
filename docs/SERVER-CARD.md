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
  "rules": { "dw_ver": "1" }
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

A server with Deadworks writes its Steam address into its console when it starts, in the
line with `ServerSteamID=`.

## Where it can be

- Any place that gives the file out over **https**. DCMM reads up to 64 KB and waits up to
  10 seconds.
- In a public repository on GitHub. Players can use the address of the file's page
  (`https://github.com/<owner>/<repository>/blob/<branch>/<file>`). If the file is called
  `server.json` and lies in the first folder, the address of the repository is enough:
  `https://github.com/<owner>/<repository>`. DCMM asks GitHub's API, which shows a change at
  once. The plain file at `raw.githubusercontent.com` can be five
  minutes old. The API answers 60 times an hour for each home connection; after that DCMM
  takes the plain file and says that it may be old. DCMM reads a card when the list is
  opened, at **Refresh** and at **Join**, never by itself.

A card starts nothing and downloads nothing. If its rules name files, the player sees the
list first, with where they come from, and decides.
