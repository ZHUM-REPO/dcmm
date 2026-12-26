# Making a plugin for DCMM

A plugin adds a page to DCMM, with an entry in the menu. It can work with the
mods in the library, know when Deadlock runs, add mods it makes, and ask web
addresses it names. Everything it may do is shown before somebody adds it.

[`session-log`](session-log) is a small working one: it writes down when you
played and which mods were on. [`session-log.zip`](session-log.zip) is the same
as a package. To try it, switch on *Settings > Plugins > Run plugins*, press
*Look at a plugin…* and choose the file.

## What is in one

A `.zip` with a `manifest.json`, a script and whatever that needs:

```json
{
  "format": "dcmm-plugin",
  "api": 1,
  "id": "my-plugin",
  "name": "My Plugin",
  "version": "1.0.0",
  "author": "You",
  "description": "What it is good for, in a sentence.",
  "homepage": "https://example.org/my-plugin",
  "icon": "icon.svg",
  "script": "plugin.js",
  "style": "look.css",
  "may": ["library.read"],
  "hosts": ["https://api.example.org"],
  "gameFiles": ["vdata_c"]
}
```

| Field | |
| --- | --- |
| `format`, `api` | Always `"dcmm-plugin"` and `1`. |
| `id` | 3 to 64 small letters, digits and dashes. A package with the same `id` takes the place of the one that is there. |
| `name`, `version` | Shown everywhere. |
| `author`, `description`, `homepage`, `icon`, `style` | May be left out. |
| `script` | The script that runs; `plugin.js` if it is left out. |
| `may` | What it wants to do, see below. |
| `hosts` | The web addresses it wants to ask, each with `https://` and without a path. |
| `gameFiles` | The kinds of Deadlock's own files it wants to read, as `["vdata_c", "vtex_c"]`: 20 at most. |

It can hold scripts, stylesheets, pictures, fonts, WebAssembly, JSON, text and
binary files (`.bin`, `.vpk`): 2,000 of them, 20 MB each and 50 MB together.

## The script

The script runs in the background of its page, in a worker. It has no document,
and `fetch`, storage and the other ways out of a page do not work in it. What it
needs comes through `dcmm`, which is there from the start. You can use `await`
anywhere. It has to be one file: put libraries into it with a bundler.

```js
const { html } = dcmm;
let count = 0;

const show = () => dcmm.show(html`
  <h1>Counter</h1>
  <p>You pressed it ${count} times.</p>
  <button class="primary" data-do="more">Once more</button>`);

dcmm.on("do", ({ what }) => {
  if (what === "more") count++;
  show();
});
show();
```

### Showing something

`dcmm.show(page)` shows a page, given as HTML. Call it again whenever something
changed: DCMM changes only what is different, so the focus, the scroll position
and what somebody typed stay. Ticks and choices become what your HTML says.
`dcmm.fill({ name: value })` changes what is in a field.

`` dcmm.html`…` `` builds HTML and makes everything you put in with `${…}`
harmless, so a mod called `<b>` is shown as that. Lists are joined, and `null`,
`undefined` and `false` show nothing.

The usual elements for text, lists, tables, pictures, fields and buttons are
there, and SVG for drawings. Scripts, `<style>`, forms, frames, videos, password
and file fields are left out; the log says when that happens. Pictures come from
your package (`<img src="pictures/a.png">`) or are `data:` addresses. A link
(`<a href="https://…">`) opens in the browser after a question.

Your page looks like DCMM, in the colors of the theme somebody chose. In your
stylesheet the colors are `var(--bg)`, `var(--surface)`, `var(--text)`,
`var(--text-muted)`, `var(--border)`, `var(--accent)`, `var(--success)`,
`var(--warning)` and `var(--danger)`. `class="card"` makes a card,
`class="primary"` a button in the accent color, `class="muted"` paler text.

### Reacting to somebody

Give a button `data-do="something"`, and a click on it tells you
`{ what: "something", value, fields }` in the event `do`. `value` is what its
`data-value` says; `fields` has all fields with a `name`: numbers as numbers,
ticks as `true` and `false`. A field with `data-do` tells you when it was
changed, with its new value.

### What `dcmm` can do

Every function gives a promise, except `html`, `show`, `fill`, `log` and `on`.
It fails with an `Error` whose message says why.

| | Has to be in `may` | |
| --- | --- | --- |
| `info()` | | `{ version, api }` of this DCMM |
| `log(…)` | | Writes a line to DCMM's log (*Settings > Logging*) |
| `say(text, level)` | | A short message in the corner. `level`: `"info"`, `"success"`, `"warning"`, `"error"` |
| `open(url)` | | Asks, and opens an `https://` page in the browser. Gives whether it did |
| `store.get()`, `store.set(object)` | | What the plugin remembers: one object of up to 1 MB |
| `file(path)` | | A file of the package, as a `Uint8Array` |
| `library.mods()` | `library.read` | The mods: `id`, `name`, `author`, `kind`, `category`, `hero`, `version`, `nsfw`, `on`, `place` (in the load order, from 1), `from` (`"gamebanana"`, `"site"`, `"file"`), `page`, `size`, `installedAt`, `updatedAt` (seconds) |
| `library.profiles()` | `library.read` | The profiles: `id`, `name`, `active`, `on` (how many mods) |
| `library.loaded()` | `library.read` | Whether Deadlock loads mods at all: not after *Launch without mods* |
| `library.switch(id, on)` | `library.change` | Switches a mod on or off |
| `library.useProfile(id)` | `library.change` | Changes the profile |
| `addMod(name, bytes)` | `mods.add` | Asks, and adds a mod from the bytes of a `.vpk` file. Gives whether it did |
| `downloads()` | `downloads` | What is being downloaded or was since DCMM opened: `id`, `name`, `file`, `state` (`"queued"`, `"downloading"`, `"paused"`, `"waiting"`, `"installing"`, `"done"`, `"failed"`, `"cancelled"`), `percent`, `size`, `update`, `mod`, `error` |
| `game.running()` | `game` | Whether Deadlock runs |
| `game.files(kind, folder)` | the kind in `gameFiles` | The names of Deadlock's own files of a kind, in a folder and those below it: `[{ path, size }]`. Without a folder all of them, up to 50,000 |
| `game.file(path)` | the kind in `gameFiles` | One of them, as a `Uint8Array`, as it is in the game's archive. Never a mod's, and nothing else of this PC |
| `fetch(url, options)` | the host in `hosts` | `{ status, type, text }`. `options`: `method`, `headers`, `body` (a text), and `bytes: true` for `{ status, type, bytes }`. At most 10 MB come back |

`dcmm.on(event, listener)` tells you about things that happen, and gives a
function that ends it:

| Event | |
| --- | --- |
| `do` | Somebody pressed or changed something on your page |
| `mods` | What happened to the mods: `{ added, removed, updated, switchedOn, switchedOff }`, each a list of `{ id, name }` (`library.read`) |
| `profile` | Another profile is used: `{ id, name }` (`library.read`) |
| `library` | Something about the mods or profiles changed, the load order for example (`library.read`) |
| `download` | A download began or is in another state, as `downloads()` gives it (`downloads`) |
| `game` | Deadlock was started or closed: `{ running }` (`game`) |
| `shown`, `hidden` | The plugin's page was opened or closed |
| `theme` | Another theme: `{ dark }`. The colors of your page follow by themselves |

`shown`, `hidden` and `theme` come at once for what is so already.

A plugin runs while its page is open and starts anew the next time. With
`"background"` in `may` it runs all the time DCMM is open.

Questions (`open`, `addMod`) are only shown while the plugin's page is open.
Between two questions or two messages a few seconds have to pass. More than 100
requests in a second are refused, and a plugin that never stops sending is
stopped.

## Passing it on

Zip the files (`manifest.json` at the top or in one folder) and give people the
`.zip`. For a newer version raise `version` and keep the `id`: DCMM shows what
the new one wants to do more than the old one, and keeps what the plugin
remembered.

When something goes wrong in your script, DCMM's log says what and in which
line. *Reload* above the page starts the plugin again.
