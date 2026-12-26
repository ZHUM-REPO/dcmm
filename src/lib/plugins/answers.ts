// What plugins can ask DCMM for, and the answers. A plugin is closed off from
// the window; its messages are all it has, and nothing in them is taken for
// granted.

import type { AppStore } from "../../store/state";
import { activeProfile } from "../../store/selectors";
import { api } from "../api";
import { formatBytes } from "../format";
import { logger } from "../log";
import { webPage } from "../sites";
import type { InstalledMod, May, Plugin } from "../types";
import { shownDownload } from "./happened";

/** The version of what plugins can ask for. */
export const PLUGIN_API = 1;

/** Said to the plugin instead of an answer. */
class Refusal extends Error {}

const refuse = (why: string): never => {
  throw new Refusal(why);
};

function text(value: unknown, what: string, most: number): string {
  if (typeof value !== "string" || value.trim() === "") return refuse(`${what} has to be a text`);
  return value.length > most ? refuse(`${what} is longer than ${most} characters`) : value;
}

const modOf = (store: AppStore, id: unknown): InstalledMod => store.library.mods.find((m) => m.id === id) ?? refuse("there is no mod with this id");

/** A mod as plugins see it: nothing about folders on this PC. */
function shownMod(store: AppStore) {
  const entries = activeProfile(store.library).entries;
  return (mod: InstalledMod) => {
    const at = entries.findIndex((e) => e.modId === mod.id);
    return {
      id: mod.id,
      name: mod.name,
      author: mod.author,
      kind: mod.kind,
      category: mod.category,
      hero: mod.hero,
      version: mod.version,
      nsfw: mod.nsfw,
      on: at >= 0 && entries[at].enabled,
      /** Its place in the load order, from 1; the first wins. */
      place: at + 1,
      from: mod.source.type === "gameBanana" ? "gamebanana" : mod.source.type === "site" ? "site" : "file",
      page: webPage(mod),
      size: mod.size,
      installedAt: mod.installedAt,
      updatedAt: mod.updatedAt,
    };
  };
}

interface Answer {
  /** What the plugin has to have asked for in its manifest. */
  needs?: May;
  /** It brings something in front of the window: only while its page is open,
   *  one at a time, and not again right away. */
  asks?: boolean;
  run: (plugin: Plugin, args: unknown[], store: AppStore) => unknown;
}

const ANSWERS: Record<string, Answer> = {
  info: { run: (_plugin, _args, store) => ({ version: store.boot?.version ?? "", api: PLUGIN_API }) },
  say: {
    run: (plugin, [said, level], store) => {
      const levels = ["info", "success", "warning", "error"] as const;
      store.toast(levels.find((l) => l === level) ?? "info", `${plugin.name}: ${text(said, "the message", 200)}`);
    },
  },
  open: {
    asks: true,
    run: async (plugin, [url], store) => {
      const address = text(url, "the address", 2000);
      if (!/^https:\/\/[^/\s]+/i.test(address)) refuse("only https:// addresses can be opened");
      const sure = await store.ask({ title: "Open a page in your browser?", message: `The plugin "${plugin.name}" wants to open ${address}`, confirmLabel: "Open" });
      if (sure) await api.openExternal(address);
      return sure;
    },
  },
  "store.get": { run: (plugin) => api.pluginKept(plugin.id) },
  "store.set": { run: (plugin, [value]) => api.pluginKeep(plugin.id, value) },
  "library.mods": { needs: "library.read", run: (_plugin, _args, store) => store.library.mods.map(shownMod(store)) },
  "library.profiles": {
    needs: "library.read",
    run: (_plugin, _args, store) => {
      const { active, profiles } = store.library.profiles;
      return profiles.map((p) => ({ id: p.id, name: p.name, active: p.id === active, on: p.entries.filter((e) => e.enabled).length }));
    },
  },
  "library.loaded": { needs: "library.read", run: (_plugin, _args, store) => store.game.gameinfo?.patched ?? false },
  "library.switch": {
    needs: "library.change",
    run: async (plugin, [id, on], store) => {
      if (typeof on !== "boolean") refuse("say true or false");
      const mod = modOf(store, id);
      logger.info(`plugins: ${plugin.id} switches "${mod.name}" ${on ? "on" : "off"}`);
      store.setLibrary(await api.setModEnabled(mod.id, on as boolean));
    },
  },
  "library.useProfile": {
    needs: "library.change",
    run: async (plugin, [id], store) => {
      const profile = store.library.profiles.profiles.find((p) => p.id === id) ?? refuse("there is no profile with this id");
      logger.info(`plugins: ${plugin.id} changes to the profile "${profile.name}"`);
      store.setLibrary(await api.setActiveProfile(profile.id));
    },
  },
  "mods.add": {
    needs: "mods.add",
    asks: true,
    run: async (plugin, [name, given], store) => {
      const called = text(name, "the name", 80).trim();
      const bytes = given instanceof ArrayBuffer ? new Uint8Array(given) : given instanceof Uint8Array ? given : refuse("the mod has to be the bytes of a .vpk file");
      const sure = await store.ask({ title: "Add a mod?", message: `The plugin "${plugin.name}" made a mod, "${called}" (${formatBytes(bytes.length)}), and wants to add it to your library.`, confirmLabel: "Add" });
      if (!sure) return false;
      const outcome = await api.pluginAddMod(plugin.id, called, bytes);
      if (outcome.errors.length > 0) refuse(outcome.errors.join(" "));
      return true;
    },
  },
  downloads: { needs: "downloads", run: (_plugin, _args, store) => store.downloads.map(shownDownload) },
  "game.running": { needs: "game", run: (_plugin, _args, store) => store.gameRunning },
  "game.files": {
    run: (plugin, [kind, folder]) => {
      if (plugin.gameFiles.length === 0) refuse('it named no kinds of game files in its manifest ("gameFiles")');
      return api.pluginGameFiles(plugin.id, text(kind, "the kind of file", 20), typeof folder === "string" ? folder.slice(0, 400) : "");
    },
  },
  "game.file": {
    run: async (plugin, [path]) => {
      if (plugin.gameFiles.length === 0) refuse('it named no kinds of game files in its manifest ("gameFiles")');
      return new Uint8Array(await api.pluginGameFile(plugin.id, text(path, "the file", 400)));
    },
  },
  fetch: {
    run: async (plugin, [url, options]) => {
      if (plugin.hosts.length === 0) refuse('it named no hosts in its manifest ("hosts")');
      const { method, headers, body, bytes: raw } = (options ?? {}) as { method?: unknown; headers?: unknown; body?: unknown; bytes?: unknown };
      const said = headers && typeof headers === "object" ? Object.fromEntries(Object.entries(headers).map(([k, v]) => [k, String(v)])) : {};
      const { status, type, bytes } = await api.pluginFetch(plugin.id, { url: text(url, "the address", 8000), method: typeof method === "string" ? method : undefined, headers: said, body: typeof body === "string" ? body : undefined });
      return raw === true ? { status, type, bytes } : { status, type, text: new TextDecoder().decode(bytes) };
    },
  },
};

/** How often a plugin may ask, and how much it may have waiting. */
const MOST_AT_ONCE = 32;
const MOST_A_SECOND = 100;
/** Lines in the log, in a second. */
const MOST_LINES = 20;
/** Between two messages, and between two questions to the person (ms). */
const MESSAGES_APART = 2_000;
const QUESTIONS_APART = 3_000;

/** Puts what a plugin says about itself, or its page about it, in the log. */
export function noting(plugin: Plugin) {
  let second = 0;
  let lines = 0;
  return ({ log, problem }: { log?: unknown; problem?: unknown }) => {
    const now = Math.floor(Date.now() / 1000);
    lines = now === second ? lines + 1 : 1;
    second = now;
    if (lines === MOST_LINES + 1) logger.warn(`plugins: ${plugin.id} writes too much; the rest of this second is left out`);
    if (lines > MOST_LINES) return;
    const line = (text: unknown) => `plugins: ${plugin.id}: ${String(text).replace(/\s+/g, " ").slice(0, 1000)}`;
    if (problem !== undefined) logger.warn(line(problem));
    else logger.info(line(log));
  };
}

/** Answers one plugin. `say` sends to its page; `shown`: that page is open. */
export function answering(plugin: Plugin, store: () => AppStore, say: (message: unknown) => void, shown: () => boolean) {
  let waiting = 0;
  let second = 0;
  let asked = 0;
  let asking = false;
  let quietUntil = 0;
  /** The last thing before a question or a message is in front of somebody. */
  const inFront = (call: string, asks: boolean) => {
    if (asks && !shown()) refuse("its page is not open");
    if (asking || Date.now() < quietUntil) refuse("one at a time; wait a moment");
    if (call === "say") quietUntil = Date.now() + MESSAGES_APART;
    else asking = true;
  };
  return async (message: unknown) => {
    const { id, call, args } = (message ?? {}) as { id?: unknown; call?: unknown; args?: unknown };
    if (typeof id !== "number" || typeof call !== "string") return;
    const now = Math.floor(Date.now() / 1000);
    asked = now === second ? asked + 1 : 1;
    second = now;
    try {
      if (asked > MOST_A_SECOND || waiting >= MOST_AT_ONCE) refuse("it asks too often; wait for answers");
      const answer = Object.hasOwn(ANSWERS, call) ? ANSWERS[call] : refuse(`DCMM knows no "${call.slice(0, 60)}"`);
      if (answer.needs && !plugin.may.includes(answer.needs)) refuse(`its manifest does not ask for "${answer.needs}"`);
      if (answer.asks || call === "say") inFront(call, !!answer.asks);
      waiting += 1;
      try {
        const value = await answer.run(plugin, Array.isArray(args) ? args : [], store());
        say({ dcmm: 1, id, value: value ?? null });
      } finally {
        waiting -= 1;
        if (answer.asks) {
          asking = false;
          quietUntil = Date.now() + QUESTIONS_APART;
        }
      }
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      logger.warn(`plugins: ${plugin.id} asked for ${call.slice(0, 60)} and was refused: ${why}`);
      say({ dcmm: 1, id, error: why });
    }
  };
}
