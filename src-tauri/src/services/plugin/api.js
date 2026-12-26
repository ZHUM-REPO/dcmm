// What the script of a plugin finds as `dcmm`. It runs in a worker: there is no
// page, no storage and no internet in here, only messages. docs/plugins says
// what every function does.
const dcmm = (() => {
  const waiting = new Map();
  const listeners = new Map();
  /** What still holds, for listeners that come later. */
  const holds = new Map();
  const opposite = { shown: "hidden", hidden: "shown" };
  const send = self.postMessage.bind(self);
  let last = 0;

  const call = (name, ...args) =>
    new Promise((resolve, reject) => {
      const id = ++last;
      waiting.set(id, { resolve, reject });
      send({ id, call: name, args });
    });

  self.addEventListener("message", ({ data: said }) => {
    if (said.event) {
      if (said.event === "theme" || said.event in opposite) {
        holds.delete(opposite[said.event]);
        holds.set(said.event, said.data);
      }
      for (const listener of listeners.get(said.event) ?? []) listener(said.data);
      return;
    }
    const answer = waiting.get(said.id);
    waiting.delete(said.id);
    if (said.error !== undefined) answer?.reject(new Error(said.error));
    else answer?.resolve(said.value);
  });
  self.addEventListener("unhandledrejection", ({ reason }) => send({ problem: [String(reason), String(reason?.stack ?? "")] }));

  const inLog = (thing) => {
    if (typeof thing === "string") return thing;
    try {
      return JSON.stringify(thing) ?? String(thing);
    } catch {
      return String(thing);
    }
  };

  class Html {
    constructor(text) {
      this.text = text;
    }
    toString() {
      return this.text;
    }
  }
  const inHtml = (value) => {
    if (value instanceof Html) return value.text;
    if (Array.isArray(value)) return value.map(inHtml).join("");
    if (value === null || value === undefined || value === false) return "";
    return String(value).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
  };

  return Object.freeze({
    info: () => call("info"),
    html: (parts, ...values) => new Html(parts.reduce((all, part, i) => all + inHtml(values[i - 1]) + part)),
    show: (page) => send({ show: String(page) }),
    fill: (values) => send({ fill: values }),
    log: (...things) => send({ log: things.map(inLog).join(" ") }),
    say: (text, level = "info") => call("say", text, level),
    open: (url) => call("open", url),
    store: Object.freeze({ get: () => call("store.get"), set: (value) => call("store.set", value) }),
    library: Object.freeze({
      mods: () => call("library.mods"),
      profiles: () => call("library.profiles"),
      loaded: () => call("library.loaded"),
      switch: (id, on) => call("library.switch", id, on),
      useProfile: (id) => call("library.useProfile", id),
    }),
    addMod: (name, bytes) => call("mods.add", name, bytes),
    downloads: () => call("downloads"),
    game: Object.freeze({
      running: () => call("game.running"),
      files: (kind, folder = "") => call("game.files", kind, folder),
      file: (path) => call("game.file", path),
    }),
    fetch: (url, options = {}) => call("fetch", url, options),
    file: (path) => call("file", path),
    on: (event, listener) => {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(listener);
      if (holds.has(event)) listener(holds.get(event));
      return () => listeners.get(event).delete(listener);
    },
  });
})();
