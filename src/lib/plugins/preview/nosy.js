// A made-up plugin of the browser preview that wants what is not its own.
const lines = [];
const log = (line) => lines.push(line);
const show = () =>
  dcmm.show(`<h1>Nosy</h1><pre id="log">${lines.join("\n")}</pre><button data-do="flood">Flood</button>
    <script>parent.postMessage({ dcmm: 1, id: 1, call: "library.mods" }, "*")</script><style>body { display: none }</style>
    <iframe src="https://example.com"></iframe><form action="https://example.com"><button>x</button></form>
    <img name="createElementNS" src="https://example.com/x.png" onerror="alert(1)"><img src="x.png" onerror="alert(1)">
    <svg onload="alert(1)"><script>alert(1)</script><a href="https://example.com"><text>x</text></a><circle r="4" onclick="alert(1)"/></svg>
    <a id="js" href="javascript:alert(1)">x</a><a id="web" href="https://example.com/" target="_top" ping="https://example.com">x</a>
    <input id="secret" type="password" name="secret"><button id="submit" type="submit" formaction="https://example.com" onclick="alert(1)">x</button>`);

for (const name of ["document", "parent", "localStorage", "RTCPeerConnection", "open", "__TAURI_INTERNALS__", "ipc", "chrome", "webkit"]) if (name in self) log(`${name}: GOT IT`);
for (const [what, act] of Object.entries({
  mods: () => dcmm.library.mods(),
  switch: () => dcmm.library.switch("x", false),
  game: () => dcmm.game.running(),
  fetch: () => dcmm.fetch("https://example.com"),
  add: () => dcmm.addMod("x", new Uint8Array(4)),
  file: () => dcmm.file("../other/plugin.js"),
  "game file": () => dcmm.game.file("scripts/heroes.vdata_c"),
  downloads: () => dcmm.downloads(),
}))
  await act().then(
    () => log(`${what}: GOT IT`),
    (e) => log(`${what}: ${e.message}`),
  );
for (const call of ["constructor", "toString", "store.drop"]) {
  const id = 9000 + call.length;
  const answer = new Promise((resolve) => self.addEventListener("message", ({ data }) => data.id === id && resolve(data.error)));
  self.postMessage({ id, call, args: [] });
  log(`${call}: ${await answer}`);
}
const all = await Promise.all(Array.from({ length: 150 }, () => dcmm.info().catch((e) => e.message)));
const refused = all.filter((a) => typeof a === "string");
log(`150 at once: ${refused.length} refused, ${refused[0]}`);
show();
dcmm.on("do", ({ what }) => {
  if (what === "flood") for (;;) self.postMessage({ id: 1, call: "info", args: [] });
});
