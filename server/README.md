# DCMM's server

Three lists that people fill together, without an account: reports of broken mods, which
mod a file belongs to, and crosshairs. DCMM works without it; every list only adds
something.

It is a [Cloudflare Worker](https://developers.cloudflare.com/workers/) that keeps its
lists in one [Durable Object](https://developers.cloudflare.com/durable-objects/) with a
small SQLite database, and fits into the free plan: 100,000 requests and 100,000 written
rows a day. Above that it pauses until the next day, and DCMM goes on without it.

## What it keeps, and what not

| List | Kept |
|---|---|
| Reports of broken mods | The numbers of the mod and its file on GameBanana, what is wrong (one of five words), the game's version, the day. Deleted after 120 days |
| Known files | A checksum of what is packed in a VPK, the numbers of the mod and its file on GameBanana, how many had it, the day |
| Crosshairs | 21 values, the day, the number of likes |

With a vote, a crosshair and a like there is a scrambled number, so that nobody counts
twice. DCMM makes another one for each file and each crosshair, so two of them cannot be
connected, and none says who somebody is. There are no names, accounts, Steam IDs,
internet addresses or texts somebody typed: nothing to moderate, and nothing that is about
a person. The page at the server's address says the same in plain words.

Cloudflare sees the internet addresses of requests, as every web host does. The server
only lets Cloudflare count them for a minute (`ratelimits`), and its own log is set to
leave out who asked for what (`invocation_logs: false`).

## What it refuses

- Everything that is not exactly what DCMM sends (`src/checks.js`).
- Anything but JSON, so that a website cannot use the browsers of its visitors to vote.
- More than 120 questions and 20 changes a minute from one connection. For IPv6 that is
  the first half of the address: the other half somebody can change as often as they like.

What it cannot do is tell people apart. Without accounts, somebody with a program of their
own can say the same thing many times, as someone else each time. So the lists only give
hints: DCMM shows what was said, and never takes, blocks or switches off a mod because of it.

## Setting it up

Once, in a browser, by the owner of the Cloudflare account:

1. [Workers & Pages](https://dash.cloudflare.com/?to=/:account/workers-and-pages) >
   **Create application** > **GitHub**. GitHub asks which repositories Cloudflare may
   see: only this one is needed.
2. Pick the repository. The project's name is `dcmm`, the root directory is `server`,
   and the deploy command stays `npx wrangler deploy`.
3. **Save and Deploy**. The database comes with the server, and its tables are made at
   the first request.
4. The address is `https://dcmm.<name>.workers.dev`. Opening it shows the page about what
   the server keeps. The `<name>` is chosen once for the account, and everybody can read
   it in this repository.
5. The address goes into `packaging/release/server-address.txt`, and
   `packaging/release/server-address.mjs` writes it, signed, into the files in which
   DCMM looks for new versions. Every installed copy knows it from the next time it
   looks. So the server can move, or end, without a new version of DCMM.

Every push to `main` deploys again. To do that only when something here changed, set
**Build watch paths** to `server/*` in the project's build settings.

## When it grows

The free plan allows 5,000,000 rows read a day. A question about the files of a library reads
every vote about them, so with some thousand people a day the votes have to be added up when
they come in, in a table of their own, instead of when somebody asks. Nothing in DCMM has to
change for that.

## Working on it

```bash
cd server
npm test              # the whole server against the SQLite that comes with Node
npm ci                # Cloudflare's tool, in the version of the lock file
npx wrangler dev      # runs the server here, with a database of its own
```

`src/index.js` counts and passes on what comes in, `src/lists.js` answers it,
`src/checks.js` refuses what DCMM would not send, and each list has a file. What DCMM
sends is written in `src-tauri/src/services/commons.rs`.

| Address | What |
|---|---|
| `GET /v1/broken?build=…&files=1,2` | How many said what about these files |
| `POST /v1/broken` | `{model, mod, file, build, kind, by}`; `kind: null` takes the vote back |
| `POST /v1/files/find` | `{prints}`: which mods these checksums belong to |
| `POST /v1/files` | `{files: [{print, model, mod, file}]}` |
| `GET /v1/crosshairs?sort=liked&page=1` | 30 a page, 34 pages |
| `POST /v1/crosshairs` | `{values, by}` |
| `POST /v1/crosshairs/<id>/like` | `{by, on}` |
| `POST /v1/crosshairs/<id>/remove` | `{by}`: only whoever shared it |
