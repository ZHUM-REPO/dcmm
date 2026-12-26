// An example of a plugin for DCMM. It writes down when Deadlock ran and which
// mods were on. README.md beside this folder says all that `dcmm` can do.

const { html } = dcmm;

/** How many sessions are kept. */
const MOST = 200;

/** The newest first: { start, end, mods }. `end` is null while the game runs,
 *  and 0 when nobody saw it close. `mods` has the mods' names by their ids. */
let { sessions = [] } = await dcmm.store.get();

/** The names of the mods the game loads, by their ids. */
async function modsThatAreOn() {
  const mods = (await dcmm.library.loaded()) ? await dcmm.library.mods() : [];
  return Object.fromEntries(mods.filter((mod) => mod.on).map((mod) => [mod.id, mod.name]));
}

/** The names of what is in `mods` and not in `others`. */
const only = (mods, others) => Object.keys(mods).filter((id) => !(id in others)).map((id) => mods[id]).join(", ");

function length({ start, end }) {
  if (end === null) return "running now";
  if (end === 0) return "DCMM was closed before the game";
  const minutes = Math.round((end - start) / 60_000);
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

function changes(mods, before) {
  if (!before) return "";
  const came = only(mods, before);
  const went = only(before, mods);
  if (!came && !went) return html`<p class="muted">The same mods as the time before</p>`;
  return html`${came && html`<p class="came">New: ${came}</p>`}${went && html`<p class="went">Gone: ${went}</p>`}`;
}

function card(session, i) {
  const names = Object.values(session.mods);
  return html`
    <section class="card" id="${session.start}">
      <strong>${new Date(session.start).toLocaleString()}</strong> <span class="muted">· ${length(session)}</span>
      ${changes(session.mods, sessions[i + 1]?.mods)}
      <details><summary>${names.length} ${names.length === 1 ? "mod" : "mods"} on</summary><p>${names.join(", ") || "None"}</p></details>
    </section>`;
}

const show = () =>
  dcmm.show(html`
    <h1>Session Log</h1>
    <p class="muted">When you played, and which mods were on. If something in the game looks wrong, see what changed since it was fine.</p>
    ${sessions.length === 0 && html`<p>Nothing yet. Start Deadlock once while DCMM is open.</p>`}
    <div class="sessions">${sessions.map(card)}</div>
    ${sessions.length > 0 && html`<button data-do="forget">Forget all of it</button>`}`);

async function keep() {
  sessions = sessions.slice(0, MOST);
  await dcmm.store.set({ sessions });
  show();
}

async function gameIs(running) {
  const open = sessions[0]?.end === null;
  if (running && !open) sessions.unshift({ start: Date.now(), end: null, mods: await modsThatAreOn() });
  else if (!running && open) sessions[0].end = Date.now();
  else return;
  await keep();
}

dcmm.on("do", async ({ what }) => {
  if (what !== "forget") return;
  sessions = [];
  await keep();
});

show();
const running = await dcmm.game.running();
if (!running && sessions[0]?.end === null) {
  sessions[0].end = 0;
  await keep();
}
dcmm.on("game", (game) => gameIs(game.running));
await gameIs(running);
