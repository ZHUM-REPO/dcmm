// A made-up plugin of the browser preview that uses everything there is.
const { html } = dcmm;
const lines = [];
let about = "";
let mods = [];
let note = (await dcmm.store.get()).note ?? "";

function show() {
  dcmm.show(html`
    <h1>Souls Diary</h1>
    <p class="muted">${about}</p>
    <div class="card"><h2>On tonight</h2><ul id="mods">${mods.map((m) => html`<li>${m.name}</li>`)}</ul></div>
    <p>
      <input name="note" aria-label="Note" placeholder="How did it go?" value="${note}">
      <button data-do="save" class="primary">Save</button>
      <button data-do="off" data-value="${mods[0]?.id}">Switch the first one off</button>
      <button data-do="make">Make a mod</button>
      <button data-do="ask">Ask the service</button>
      <button data-do="game">Read the game</button>
      <label><input type="checkbox" name="late" data-do="late"> Late again</label>
      <a href="https://ivy.example/diary">Website</a>
    </p>
    <pre id="log">${lines.join("\n")}</pre>`);
}

const log = (line) => {
  lines.push(line);
  show();
};
const tried = (what, promise) => promise.then((v) => log(`${what}: ${JSON.stringify(v)}`), (e) => log(`${what} refused: ${e.message}`));
const look = async () => {
  mods = (await dcmm.library.mods()).filter((m) => m.on);
  show();
};

const acts = {
  save: async (_value, fields) => {
    note = fields.note;
    await dcmm.store.set({ note });
    await dcmm.say("saved", "success");
    dcmm.fill({ note: "" });
  },
  off: (id) => tried("switch", dcmm.library.switch(id, false)),
  make: () => tried("make", dcmm.addMod("Diary Cover", new Uint8Array([0x34, 0x12, 0xaa, 0x55, 1, 2, 3]))),
  ask: async () => {
    await tried("own host", dcmm.fetch("https://api.ivy.example/today"));
    await tried("other host", dcmm.fetch("https://elsewhere.example/"));
  },
  game: async () => {
    await tried("tables", dcmm.game.files("vdata_c", "scripts").then((files) => files.map((f) => f.path)));
    await tried("a table", dcmm.game.file("scripts/heroes.vdata_c").then((bytes) => new TextDecoder().decode(bytes)));
    await tried("a sound", dcmm.game.file("sounds/a.vsnd_c"));
  },
  late: (on, fields) => log(`late ${on} ${fields.late}`),
};
dcmm.on("do", ({ what, value, fields }) => acts[what](value, fields));
dcmm.on("library", look);
dcmm.on("mods", ({ added, removed, switchedOn, switchedOff }) => log(`mods +${added.length} -${removed.length} on ${switchedOn.map((m) => m.name)} off ${switchedOff.map((m) => m.name)}`));
dcmm.on("profile", ({ name }) => log(`profile ${name}`));
dcmm.on("download", ({ name, state }) => log(`download ${name} ${state}`));
dcmm.on("game", ({ running }) => log(`game ${running}`));
dcmm.on("shown", () => log("shown"));
dcmm.on("hidden", () => log("hidden"));
dcmm.on("theme", ({ dark }) => log(`theme ${dark ? "dark" : "light"}`));

const { version, api } = await dcmm.info();
about = `DCMM ${version}, plugins ${api}`;
dcmm.log("the diary is open");
await look();
