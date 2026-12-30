// In-memory stand-in for the Rust backend. It is only loaded when the UI runs
// in a normal browser (`npm run dev` without Tauri), so the interface can be
// developed and previewed without building the desktop app. Nothing here
// touches the network or the disk, and all "mods" are made up.

import sampleFont from "@fontsource-variable/fraunces/files/fraunces-latin-wght-normal.woff2?url";
import { GAME_DEFAULT } from "./crosshair";
import { heroKey } from "./format";
import { canReplace } from "./health";
import { hintTiming } from "./hints";
import { LAUNCH_SWITCHES } from "./launchOptions";
import { RELEASES } from "./changelog";
import { commandWatch, gameWatch, launchTiming } from "./launchTiming";
import { buildDownloadRequest } from "./install";
import { commonsMock } from "./mockCommons";
import { pluginMock } from "./mockPlugins";
import { type SiteRequest, siteMock } from "./mockSites";
import { isUnchanged, type Recolor } from "./recolor";
import { scanWords } from "./scans";
import { bareAddress, isCard, isRelay } from "./serverAddress";
import type {
  EffectChoices,
  Ending,
  Problem,
  SupportBundle,
  DiscordPhase,
  DiscordOwn,
  DiscordPicture,
  DiscordPreset,
  DiscordSettings,
  DiscordShown,
  DiscordStatus,
  DiscordTexts,
  SkinOverlap,
  SteamAccountState,
  SteamSignedOut,
  SteamStep,
  AppUpdateStatus,
  Autoexec,
  Backups,
  Bootstrap,
  CommunityServer,
  CompareReport,
  Conflict,
  ConsoleKnown,
  CrashReport,
  Crosshair,
  CrosshairView,
  Damage,
  DownloadItem,
  EffectGroup,
  EffectsRequest,
  ExportSummary,
  Finding,
  FixChoice,
  FoundPlayer,
  GameInfoBackup,
  GameInfoReport,
  GameInfoRestored,
  GameStatus,
  GameUpdate,
  GbAuthor,
  GbCategory,
  GbCollection,
  GbCollectionItems,
  GbCollectionPage,
  GbDetails,
  GbFacts,
  GbPage,
  GbPostPage,
  GbQuery,
  GbSort,
  GbSummary,
  GbTopSub,
  GbUpdateNotes,
  Hero,
  HeroEffect,
  HeroNumbers,
  HeroSoundList,
  HeroStat,
  ImportDone,
  ImportModPreview,
  ImportOptions,
  ImportOutcome,
  ImportPreview,
  InstalledMod,
  ItemRef,
  LaunchOptions,
  Link,
  LibraryState,
  TakenOver,
  LinkSuggestion,
  LocalAccount,
  LocalModRequest,
  LocalPart,
  LocalPreview,
  MadeMod,
  MatchData,
  MatchPlayer,
  MatchView,
  MetPerson,
  ModGroup,
  ModFont,
  ModFile,
  ModHealth,
  Follow,
  FollowKind,
  OutdatedLayout,
  OutdatedSkeleton,
  OutdatedTable,
  ModKind,
  ModMark,
  ModSearch,
  OwnLaunchOption,
  PartyRating,
  PaintFrom,
  PaintRequest,
  Patch,
  PerfChange,
  PerfChoice,
  PerfConfig,
  PerfReview,
  PerfRows,
  PerfStep,
  PerfView,
  PictureKind,
  PicturesRequest,
  Player,
  PlayerItems,
  PlayerMatch,
  PlayerOverview,
  PlayerPeople,
  PlayerRecord,
  RankedSeason,
  PreviewModel,
  PreviewWith,
  Profile,
  ProxySettings,
  Purchase,
  ReinstallRow,
  RemoteFile,
  Scan,
  ReplaceRequest,
  ServerFile,
  ServerCard,
  ServerNeeds,
  ServerStatus,
  ServerTime,
  Settings,
  SharedMod,
  ShopItem,
  SoundGroup,
  SoundsRequest,
  StoragePlace,
  StorageState,
  StorageUsage,
  UnitFiles,
  UnmanagedFile,
  Verdict,
  VpkReport,
  Which,
  Votes,
  WrappedStory,
  RelayBlock,
  RelayPlace,
  RelayPlaces,
  RelayRegion,
  LiveGame,
  LivePlayer,
  LiveView,
} from "./types";

type Handler = (payload: unknown) => void;
const handlers = new Map<string, Set<Handler>>();

export function mockListen(event: string, handler: Handler): Promise<() => void> {
  if (!handlers.has(event)) handlers.set(event, new Set());
  handlers.get(event)?.add(handler);
  return Promise.resolve(() => handlers.get(event)?.delete(handler));
}

const notified: { title: string; body: string }[] = [];
function emit(event: string, payload: unknown) {
  for (const handler of handlers.get(event) ?? []) handler(structuredClone(payload));
}

const now = () => Math.floor(Date.now() / 1000);
const DAY = 86_400;
const params = new URLSearchParams(window.location.search);

/** `?damaged`: two of DCMM's own files could not be read at this start. */
const damaged: Damage[] = params.has("damaged")
  ? [
      { what: "mods", copy: Math.floor(Date.now() / 1000) - 3600, lost: 0, kept: "C:\\Users\\you\\AppData\\Roaming\\com.dcmm.modmanager\\store\\library.corrupt-1766640000" },
      { what: "profiles", copy: null, lost: 0, kept: "C:\\Users\\you\\AppData\\Roaming\\com.dcmm.modmanager\\store\\profiles.corrupt-1766640000" },
    ]
  : [];

/** Deterministic pseudo-random number in [0, 1) from a seed. */
function rand(seed: number): number {
  const x = Math.sin(seed * 9301 + 49297) * 233280;
  return x - Math.floor(x);
}

/** Abstract placeholder artwork as a data URI (no external images). */
function art(seed: number, label = ""): string {
  const hue = Math.floor(rand(seed) * 360);
  const hue2 = (hue + 40 + Math.floor(rand(seed + 1) * 80)) % 360;
  const cx = 60 + Math.floor(rand(seed + 2) * 200);
  const cy = 40 + Math.floor(rand(seed + 3) * 100);
  const initials = label
    .split(/\s+/)
    .map((w) => w[0])
    .join("")
    .slice(0, 2)
    .toUpperCase();
  // Every fifth picture is a tall one, as on GameBanana, where pictures come in every shape.
  const size = seed % 5 === 0 ? ' width="320" height="480" preserveAspectRatio="xMidYMid slice"' : "";
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"${size}>
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 55% 22%)"/><stop offset="1" stop-color="hsl(${hue2} 60% 12%)"/></linearGradient></defs>
<rect width="320" height="180" fill="url(#g)"/>
<circle cx="${cx}" cy="${cy}" r="${50 + Math.floor(rand(seed + 4) * 40)}" fill="hsl(${hue2} 70% 55%)" opacity=".28"/>
<path d="M0 ${130 + Math.floor(rand(seed + 5) * 30)} L110 ${90 + Math.floor(rand(seed + 6) * 30)} L200 ${120 + Math.floor(rand(seed + 7) * 30)} L320 80 L320 180 L0 180Z" fill="hsl(${hue} 50% 8%)" opacity=".7"/>
<text x="160" y="104" text-anchor="middle" font-family="Georgia, serif" font-size="46" font-weight="700" fill="hsl(${hue2} 80% 86%)" opacity=".85">${initials}</text>
</svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

const discordOwn = (own: Partial<DiscordOwn>): DiscordOwn => ({ top: "", bottom: "", large: { kind: "usual" }, largeText: "", small: { kind: "usual" }, smallText: "", ...own });

const HEROES = ["Abrams", "Bebop", "Dynamo", "Haze", "Infernus", "Ivy", "Kelvin", "Lady Geist", "Lash", "McGinnis", "Paradox", "Pocket", "Seven", "Vindicta", "Warden", "Wraith", "Yamato"];

/** Like launch.rs: an own option that DCMM has a switch for becomes that switch. */
function withSwitches(launch: LaunchOptions): LaunchOptions {
  const next = { ...launch, own: [] as OwnLaunchOption[] };
  for (const own of launch.own) {
    let args = own.args.trim();
    if (own.on) {
      for (const s of LAUNCH_SWITCHES) {
        const padded = ` ${args} `;
        if (padded.includes(` ${s.flag} `)) {
          next[s.id] = true;
          args = padded.replace(` ${s.flag} `, " ").trim();
        }
      }
      for (const [flag, renderer] of [["-dx11", "dx11"], ["-vulkan", "vulkan"]] as const) {
        const padded = ` ${args} `;
        if (padded.includes(` ${flag} `)) {
          next.renderer = renderer;
          args = padded.replace(` ${flag} `, " ").trim();
        }
      }
    }
    if (args) next.own.push({ ...own, args });
  }
  return next;
}

// -- state ------------------------------------------------------------------

let settings: Settings = {
  gamePath: null,
  steamPath: null,
  launch: { skipIntro: true, console: false, consoleLog: false, highPriority: false, noController: false, noVsync: false, autoexec: false, renderer: "game", window: "game", own: [], withoutMods: true },
  autoApply: true,
  checkUpdatesOnStart: false,
  updateBadges: true,
  backupBeforeUpdate: true,
  filesFolder: null,
  proxy: { mode: "system", kind: "http", host: "", port: 0, user: "", bypass: "" },
  fileServer: "",
  maxSnapshots: 5,
  autoSnapshot: "several",
  keptVersions: 2,
  deployMethod: "auto",
  nsfwMode: "blur",
  nsfwLikely: true,
  nsfwBlur: 18,
  nsfwRemember: true,
  zoom: 100,
  theme: params.get("theme") ?? "nocturne",
  logLevel: "info",
  concurrentDownloads: 2,
  fasterDownloads: params.has("faster"),
  onboarded: !params.has("welcome"),
  autoUpdateApp: true,
  updateChannel: "experimental",
  holdWhileGameRuns: true,
  waitWhileGameRuns: true,
  vanillaFromSteam: false,
  releaseHeldMods: true,
  enableNewMods: true,
  makeCovers: params.has("covers"),
  heroConflictWarning: true,
  // ?discord: switched on, with texts of the player's own for matches.
  liveView: params.has("live"),
  shareMatches: false,
  commons: params.get("shared") === "on" ? { asked: true, reports: true } : { asked: false, reports: false },
  pluginsOn: params.has("plugins"),
  onlyMods: params.has("onlymods"),
  extrasOff: [],
  notifications: params.has("notices"),
  serverPresets: [],
  discord: { enabled: params.has("discord"), manager: true, hero: true, mods: true, party: true, texts: params.has("discord") ? { match: discordOwn({ top: "Losing as {hero}" }) } : {}, buttons: [], inList: "name", presets: [] },
  skinsTogether: true,
  mapModWarning: true,
  needsWarning: true,
  crashCheck: true,
  storeMapsTab: params.has("mapstab"),
  outdatedBefore: "2026-10-16",
  storeScrolling: params.has("scrolling"),
  storeDefaultSort: "default",
  storeDownloadCounts: !params.has("nocounts"),
  autoFixMods: params.has("autofix"),
  combineTables: false,
};

// "Deadlock is running": with ?gamerunning in the address the preview behaves
// as if the game were open. The interface checks flip it through this hook.
/** When the last launch reached Steam. */
/** What Steam does with ?steamsteps, and for how long at least. */
const STEAM_STEPS: [SteamStep, number][] = [["checking", 900], ["updating", 1200], ["installing", 3200], ["starting", 0]];
let steam = { at: 0, since: 0, asked: 0 };
let gameRunning = params.has("gamerunning");
// ?steamupdate=running|paused|waiting|updated: Steam at work on the game, or
// done with it (then the mods are switched off, as after many updates).
const steamAt = params.get("steamupdate");
let gameUpdate: GameUpdate = {
  state: steamAt === "running" || steamAt === "paused" || steamAt === "waiting" ? steamAt : "none",
  percent: steamAt === "running" ? 43 : null,
  updated: steamAt === "updated",
};
const HELD_STAYS_NOTE = "Added switched off because Deadlock is running. Switch it on after you close the game.";
const HELD_RELEASE_NOTE = "Added switched off because Deadlock is running. It is switched on when you close the game.";
const heldNote = () => (settings.releaseHeldMods ? HELD_RELEASE_NOTE : HELD_STAYS_NOTE);
let launchCancelled = false;
const WAITING_NOTE = "Waiting for Deadlock to close. The update is installed right after.";
const JOINED_OFF_NOTE = 'Added to the mod you already have from this page, not in use yet: it changes the same things as the file in use. Open the mod and choose "Use this one" to switch.';
const JOINED_USED_NOTE = "Added to the mod you already have from this page and put in use. A file that changes the same things stays in the mod, switched off.";
// ?launchslow: the pretend game never opens, so the wait is cut short.
if (params.has("launchslow")) Object.assign(launchTiming, { waitMs: 3500, giveUpMs: 7000, pollMs: 500 });
// ?steamsteps: before the game opens, Steam updates it and installs something.
if (params.has("steamsteps")) Object.assign(launchTiming, { waitMs: 4500, askMs: 1200, pollMs: 250 });
// ?mapmod: a map mod in the library; ?mapquiet: the game never writes the map's address.
// ?hints: "Did you know" comes as soon as the checks call `hintsNow`; otherwise
// only after hours, as in the app.
if (params.has("hints")) Object.assign(hintTiming, { quiet: Number.POSITIVE_INFINITY, still: 150, look: 100 });
if (params.has("mapmod")) Object.assign(launchTiming, { pollMs: 400, mapMs: 3000 });
/** The map the pretend game was started with, and when its server is ready. */
let openedMap: { name: string; readyAt: number } | null = null;
// -- performance configs --
/** What the pretend game's own gameinfo.gi says. */
const GAME_CONVARS: Record<string, string> = { sv_minrate: "133120", rate: "786432", fps_max: "400", fps_max_ui: "120", cl_interp_ratio: "0", cl_updaterate: "128", snd_steamaudio_enable_reverb: "0", cl_aggregate_particles: "true", panorama_js_minidumps: "1", r_particle_batch_collections: "1" };
/** What the pretend game's own video.txt says; ?novideo: it has not written one. */
const gameVideo = new Map(params.has("novideo") ? [] : Object.entries({ r_citadel_shadow_quality: "3", r_citadel_ssao_quality: "4", mat_viewportscale: "1.000000", fps_max: "240", r_post_bloom: "1", mat_vsync: "0" }));
const GAME_ENGINE: Record<string, string> = { "SceneSystem/MaxAutoPartitions": "8", "RenderSystem/LowLatency": "1" };
let perfConfigs: PerfConfig[] = params.has("perf")
  ? [
      {
        id: "perf-1",
        name: "Smooth and plain",
        author: "nightowl",
        page: null,
        addedAt: now() - 3 * DAY,
        settings: [
          { name: "fps_max", value: "240" },
          { name: "r_citadel_shadow_quality", value: "0" },
          { name: "lb_enable_shadow_casting", value: "0" },
          { name: "cl_ragdoll_limit", value: "0" },
          { name: "cl_interp_ratio", value: "0" },
          { name: "citadel_camera_fov", value: "110" },
          { name: "r_gone_with_an_update", value: "1" },
        ],
        engine: [{ path: ["SceneSystem", "MaxAutoPartitions"], value: "2" }],
        engineOn: false,
        video: [],
        videoOn: false,
        off: ["citadel_camera_fov"],
        came: {},
      },
      { id: "perf-2", name: "Potato", author: null, page: null, addedAt: now() - 20 * DAY, settings: [{ name: "fps_max", value: "0" }, { name: "r_shadows", value: "0" }], engine: [], engineOn: false, video: [], videoOn: false, off: [], came: {} },
    ]
  : [];
/** The config the player chose, and the one that is in the pretend file. */
let perfActive: string | null = params.has("perfupdated") ? "perf-1" : null;
let perfInFile: string | null = null;
const perfOn = (c: PerfConfig) => c.settings.filter((s) => !c.off.some((o) => o.toLowerCase() === s.name.toLowerCase()) && GAME_CONVARS[s.name] !== s.value);
const perfRowsOf = (c: Pick<PerfConfig, "settings" | "engine" | "video" | "off">): PerfRows => ({
  settings: c.settings.map((s) => ({ name: s.name, value: s.value, game: GAME_CONVARS[s.name] ?? null, on: !c.off.includes(s.name) })),
  engine: c.engine.map((s) => ({ name: s.path.join("/"), value: s.value, game: GAME_ENGINE[s.path.join("/")] ?? null, on: true })),
  video: c.video.map((s) => ({ name: s.name, value: s.value, game: gameVideo.get(s.name) ?? null, on: !c.off.includes(`video/${s.name}`) })),
});
/** ?edited: somebody changed gameinfo.gi outside DCMM. */
let perfOutside: PerfView["outside"] = params.has("edited") ? { settings: [{ name: "r_shadows", value: "0", more: [] }, { name: "fps_max", value: "300", more: [] }], engine: [] } : null;
function perfView(): PerfView {
  const chosen = perfConfigs.find((c) => c.id === perfActive) ?? null;
  const want = chosen ? inFile(chosen) : null;
  return { configs: perfConfigs, active: chosen?.id ?? null, inGame: want === perfInFile ? (chosen ? "yes" : "none") : "no", written: chosen ? perfOn(chosen).length + (chosen.engineOn ? chosen.engine.length : 0) : 0, skipped: [], problem: null, video: videoView(chosen), outside: perfOutside };
}
/** Video settings that were written, with what was there before. */
let videoOurs = new Map<string, { value: string; before: string | null; kept: boolean }>();
let videoSaved: { at: number; copy: [string, string][] } | null = null;
const videoWanted = (c: PerfConfig | null) => (c?.videoOn ? c.video.filter((s) => !c.off.includes(`video/${s.name}`)) : []);
function videoView(chosen: PerfConfig | null): PerfView["video"] {
  const wanted = videoWanted(chosen);
  const changed = [...videoOurs].filter(([name, o]) => !o.kept && gameVideo.get(name) !== o.value).map(([name, o]) => ({ name, ours: o.value, now: gameVideo.get(name) ?? null }));
  return { file: gameVideo.size > 0, written: wanted.filter((s) => gameVideo.get(s.name) === s.value).length, waiting: gameVideo.size === 0 && wanted.length > 0, changed, savedAt: videoSaved?.at ?? null, problem: params.has("videolocked") && wanted.length > 0 ? 'video.txt is write-protected, so its settings cannot be changed. Take "Read-only" off in the file\'s properties and try again.' : null };
}
function videoSync(chosen: PerfConfig | null) {
  if (gameVideo.size === 0 || params.has("videolocked")) return;
  const wanted = videoWanted(chosen);
  if (wanted.length > 0) wanted.unshift({ name: "useadvanced", value: "1" } as PerfConfig["video"][number]);
  if (videoOurs.size === 0 && wanted.length > 0) videoSaved = { at: now(), copy: [...gameVideo] };
  for (const [name, o] of videoOurs) {
    if (wanted.some((s) => s.name === name)) continue;
    if (gameVideo.get(name) === o.value) {
      if (o.before === null) gameVideo.delete(name);
      else gameVideo.set(name, o.before);
    }
    videoOurs.delete(name);
  }
  for (const s of wanted) {
    const old = videoOurs.get(s.name);
    if (old?.value === s.value && gameVideo.get(s.name) !== s.value) continue;
    videoOurs.set(s.name, { value: s.value, before: old ? old.before : (gameVideo.get(s.name) ?? null), kept: false });
    gameVideo.set(s.name, s.value);
  }
}
const inFile = (c: PerfConfig) => JSON.stringify([c.id, c.off, c.engineOn, c.settings, c.engine, c.videoOn, c.video]);
/** What was done, newest last, each with the config and the one in use as they were before. */
let perfPast: { step: Omit<PerfStep, "kept" | "same">; config: PerfConfig; place: number; active: string | null }[] = [];
function perfNote(done: PerfStep["done"], config: PerfConfig, diffs: PerfStep["diffs"] = []) {
  perfPast.push({ step: { id: `step-${perfPast.length}-${Date.now().toString(36)}`, at: now(), done, name: config.name, diffs }, config, place: Math.max(0, perfConfigs.findIndex((c) => c.id === config.id)), active: perfActive });
}
const perfForce = (c: PerfConfig) => new Map([...c.settings.map((s) => [s.name, s.value] as const), ...(c.videoOn ? c.video.map((s) => [`video/${s.name}`, s.value] as const) : [])].filter(([name]) => !c.off.includes(name)));
function perfDiffs(before: PerfConfig, after: PerfConfig): PerfStep["diffs"] {
  const [a, b] = [perfForce(before), perfForce(after)];
  return [...new Set([...a.keys(), ...b.keys()])].filter((n) => a.get(n) !== b.get(n)).map((name) => ({ name, before: a.get(name) ?? null, after: b.get(name) ?? null }));
}
let perfWaits = false;
function perfSync(): PerfView {
  const chosen = perfConfigs.find((c) => c.id === perfActive) ?? null;
  perfWaits = gameRunning;
  if (!gameRunning) {
    perfInFile = chosen ? inFile(chosen) : null;
    videoSync(chosen);
  }
  return perfView();
}
/** A much simpler reader than the real one: one setting a line. */
function perfReview(text: string): PerfReview {
  const found: PerfReview["found"] = { settings: [], engine: [], video: [], leftOut: [], wholeFile: /^\s*"?GameInfo"?/i.test(text), former: [], madeFrom: null };
  let section = "";
  for (const raw of text.split("\n")) {
    const line = raw.replace(/\/\/.*$/, "").trim();
    if (!line || line === "{") continue;
    if (line === "}") {
      section = "";
      continue;
    }
    const [name, value, more] = [...line.matchAll(/"([^"]*)"|(\S+)/g)].map((m) => m[1] ?? m[2]);
    if (value === undefined) section = name;
    else if (/^setting\.default/.test(name)) found.leftOut.push(line);
    else if (name.startsWith("setting.")) found.video.push({ name: name.slice(8), value });
    else if (section === "video.cfg") continue;
    else if (more !== undefined || /^(bind|exec|echo|alias)$/.test(name)) found.leftOut.push(line);
    else if (/^(SceneSystem|RenderSystem)$/.test(section)) found.engine.push({ path: [section, name], value });
    else if (!found.wholeFile || GAME_CONVARS[name] !== value) found.settings.push({ name, value });
  }
  if (found.wholeFile && found.settings.some((s) => s.name === "sv_minrate" && s.value === "98304")) Object.assign(found, { former: ["sv_minrate"], madeFrom: "2026-10-13" });
  if (found.settings.length + found.engine.length + found.video.length === 0) throw { code: "invalid", message: 'No settings were found. Paste a gameinfo.gi, its ConVars block, a video.txt, or lines such as "fps_max 240".' };
  return { found, rows: perfRowsOf({ ...found, off: [] }) };
}
/** An archive as authors share them: a folder for each config, and a translated copy. */
function perfArchive(): PerfChoice[] {
  const best = perfReview('ConVars\n{\n"fps_max" "240"\n"r_shadows" "0"\n}\n"video.cfg"\n{\n"setting.r_citadel_shadow_quality" "0"\n}\n');
  return [
    { file: "Night (Recommended)/gameinfo.gi", videoFile: "Night (Recommended)/video.txt", sameAs: null, ...best },
    { file: "Night (Recommended)/ru/gameinfo.gi", videoFile: "Night (Recommended)/video.txt", sameAs: "Night (Recommended)/gameinfo.gi", ...best },
    { file: "Night Potato/gameinfo.gi", videoFile: null, sameAs: null, ...perfReview('ConVars\n{\n"fps_max" "60"\n}\n') },
  ];
}
const perfNeed = (id: string): PerfConfig => {
  const c = perfConfigs.find((p) => p.id === id);
  if (!c) throw { code: "invalid", message: "This performance config is no longer there." };
  return c;
};

/** The servers that were joined. */
const joined: string[] = [];
/** The passwords that went along, and the servers that were asked something. */
const joinPasswords: (string | null)[] = [];
const askedServers: string[] = [];
const cardsRead: string[] = [];
/** Servers with a card that left the list. */
const forgotten: string[] = [];
/** The maps Deadlock was asked to open. */
const launchedMaps: (string | null)[] = [];
// The checks see the game open and close sooner; ?nowatch: the interface
// never asks (so it can be made to launch while the game is open).
Object.assign(gameWatch, { everyMs: params.has("nowatch") ? 0 : 700 });
if (params.has("stuck")) Object.assign(commandWatch, { waitingMs: 1200 });
/** Every list the store asked for, so a check can see what was requested. */
const listQueries: GbQuery[] = [];
const factQueries: { model: string; ids: number[] }[] = [];
const openedLinks: string[] = [];
/** Clicked on a website, and not shown yet. */
const clickedLinks: Link[] = [];
const crashAnswers: boolean[] = [];
const revealed: string[] = [];
/** The reports somebody made. */
const reports: { problem: Problem; folder: string | null; withDump: boolean }[] = [];
let endingAnswered = false;
/** What the interface asked to export. */
const exports: { destination: string; profiles: boolean; crosshairs: boolean }[] = [];
/** What the interface asked to import from a bundle. */
const imports: { path: string; options: ImportOptions }[] = [];
const collectionQueries: { page: number; perPage?: number; sort: GbSort; search: string | null }[] = [];
/** What the command library asked the game about. */
const consoleQueries: string[][] = [];
/** The matches whose details were asked for. */
const matchQueries: number[] = [];
/** ?statsfail: the player page's tabs get no numbers until the check allows it. */
let statsFail = new URLSearchParams(location.search).has("statsfail");
/** The saved background picture; undefined until it is first asked for. */
let backdropPicture: string | null | undefined;
/** A drawn picture for the preview: a sunset in bands. */
function samplePicture(width: number, height: number, type: "image/png" | "image/jpeg"): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (context) {
    const sky = context.createLinearGradient(0, 0, width, height);
    sky.addColorStop(0, "#1b2a6b");
    sky.addColorStop(0.55, "#c2477a");
    sky.addColorStop(1, "#f2b45a");
    context.fillStyle = sky;
    context.fillRect(0, 0, width, height);
  }
  return canvas.toDataURL(type, 0.8);
}
(window as unknown as { __dcmmPreview?: unknown }).__dcmmPreview = {
  hintsNow: () => void (hintTiming.quiet = 0),
  siteNews: () => sitesMade.news(),
  /** What went to DCMM's own server, and what others say there. */
  shared: () => ({ questions: commonsMade.questions, answers: commonsMade.answers }),
  moveServer: (url: string | null) => {
    commonsMade.move(url);
    emit("commons://server", null);
  },
  othersSay: (file: number, votes: Partial<Votes>) => commonsMade.others(file, votes),
  /** The groups of a profile, by its name; the active one without: "Name:mods" of each. */
  groups: (profile?: string) => ((profile ? profiles.profiles.find((p) => p.name === profile) : activeProfile())?.groups ?? []).map((g) => `${g.name}:${g.mods.length}`).join(" "),
  /** Which matches the numbers per hero were asked for last. */
  lastWhich: () => lastWhich,
  /** The mods in the active profile's load order. */
  loadOrder: () => activeProfile().entries.map((e) => e.modId),
  /** The VPKs of a mod that are used. */
  unitsOf: (name: string) =>
    mods
      .find((m) => m.name === name)
      ?.units.filter((u) => u.enabled)
      .map((u) => u.label)
      .sort()
      .join(" "),
  /** A button of a website was pressed. */
  followLink: (link: Link) => {
    clickedLinks.push(link);
    emit("link://open", null);
  },
  setGameRunning: (on: boolean) => {
    gameRunning = on;
    // Like the real watch: a moment after the game closes, held mods go on.
    if (!on) window.setTimeout(releaseHeld, 600);
  },
  listQueries,
  collectionQueries,
  factQueries,
  /** A file is asked for that nobody was asked about, as with the mods of a shared profile. */
  downloadUnasked: (at: number) => {
    const details = gbDetails(CATALOGUE[at].id);
    (commands.download_mod as (a: { request: SiteRequest }) => unknown)({ request: buildDownloadRequest(details, details.files[0]) });
  },
  consoleQueries,
  matchQueries,
  launchedMaps,
  joined,
  joinPasswords,
  askedServers,
  cardsRead,
  forgotten,
  get serverNeeds() {
    return serverNeeds;
  },
  get cards() {
    return cards;
  },
  /** A video setting is changed in the game's own menu; null reads one. */
  videoInGame: (name: string, value: string | null) => {
    if (value !== null) gameVideo.set(name, value);
    return gameVideo.get(name) ?? null;
  },
  closeGame: () => {
    gameRunning = false;
    lookAgain();
  },
  /** The game was launched with mods: gameinfo.gi has DCMM's lines. */
  launchedWithMods: () => {
    setPatched(true);
    gameRunning = true;
    emit("game://status", structuredClone(game));
    emit("game://running", true);
  },
  /** Deadlock opens or closes, as the program tells the window. */
  tellRunning: (on: boolean) => {
    gameRunning = on;
    if (!on && settings.vanillaFromSteam) {
      setPatched(false);
      emit("game://status", structuredClone(game));
    }
    emit("game://running", on);
  },
  /** The program has something to say. */
  say: (level: string, message: string, whilePlaying?: boolean) => emit("app://toast", { level, message, whilePlaying }),
  /** Notifications that the system would have shown. */
  notified,
  follows: () => followView(),
  /** Something new is written to what a mod is made in; `problem`: it is broken, `gone`: it is deleted. */
  build: (modId: string, how: { problem?: string; gone?: boolean } = {}) => {
    const follow = followed.find((f) => f.modId === modId);
    if (!follow) throw new Error("not followed");
    follow.next = how;
    if (follow.on) lookAgain();
  },
  allowStats: () => {
    statsFail = false;
  },
  backdrop: () => backdropPicture ?? null,
  openedLinks,
  crashAnswers,
  /** Names of the mods that are on, in load order. */
  enabledMods: () => activeProfile().entries.filter((e) => e.enabled).map((e) => mods.find((m) => m.id === e.modId)?.name),
  /** The search for a broken mod as it stands. */
  search: () => searchView(),
  /** Another skin without a picture. */
  bareSkin: (name: string) => {
    mods = [...mods, bare(100 + mods.length, name, "Haze", [{ label: "haze.vpk", enabled: true }])];
    emit("library://changed", changed());
  },
  /** The pictures that were made of mods without one, by mod. */
  covers: () => Object.fromEntries([...covers].map(([id, made]) => [mods.find((m) => m.id === id)?.name ?? id, made.size])),
  /** The backend says something by itself; `code`: the kind of error. */
  tell: (level: string, message: string, code: string | null = null) => emit("app://toast", { level, message, code }),
  /** Something inside DCMM breaks now, and DCMM goes on. */
  breakNow: () => {
    params.set("ended", "on");
    endingAnswered = false;
    emit("app://broke", null);
  },
  /** The game crashes now. */
  crashNow: () => {
    crash = { seconds: 30, dump: null, modded: true, compared: false, changes: [], suspects: [] };
    emit("game://crashed", null);
  },
  /** Steam gets on with the game's update. */
  steam: (next: GameUpdate) => (gameUpdate = next),
  /** The settings as they are saved. */
  settings: () => settings,
  /** Unmanaged VPKs shown in the file manager. */
  revealed,
  reports,
  exports,
  imports,
  /** Pictures the interface asked to save. */
  get effectsAsked() {
    return effectsAsked;
  },
  get previews() {
    return previews;
  },
  get paints() {
    return paints;
  },
  get heroRequests() {
    return heroRequests;
  },
  get soundRequests() {
    return soundRequests;
  },
  get effectRequests() {
    return effectRequests;
  },
  get heardSounds() {
    return heardSounds;
  },
  /** What works out how loud a sound is and makes it louder. */
  soundTools: () => import("./heroSounds"),
  /** A recolor worked out by the window's code and by its drawing program. */
  paintBoth: async (recolor: Recolor, colors: [number, number, number][], places?: [number, number, number][]) => (await import("./mockPaint")).paintBoth(recolor, colors, places),
  get pictures() {
    return pictures;
  },
  /** What the interface saved under a name (themes, favorites, ...). */
  stored: (name: string) => stores.get(name) ?? null,
  /** The files of an installed mod: name, and whether each is in use. */
  files: (name: string) => mods.find((m) => m.name === name)?.files.map((f) => [f.label ?? f.fileName, usesFile(mods.find((m) => m.name === name) as InstalledMod, f.key)]) ?? null,
  /** Which VPKs of an installed mod are in use, by the mod's name. */
  units: (name: string) => mods.find((m) => m.name === name)?.units.map((u) => u.enabled) ?? null,
};
// A Mod Interchange bundle for the import dialog: two new mods, one the
// library already has and one with a file missing; two profiles.
const SAMPLE_BUNDLE_MODS: Omit<ImportModPreview, "status" | "reason">[] = [
  { key: "gamebanana:mod:61001", name: "Ember Wraith", enabled: true, origin: "GameBanana", link: "https://gamebanana.com/mods/61001", hero: "Wraith", files: 1, size: 18_200_000 },
  { key: "local:3f2a91", name: "Sunset Scoreboard", enabled: false, origin: "Local file", link: null, hero: null, files: 2, size: 2_400_000 },
  { key: "gamebanana:mod:7003", name: "Brass Automaton Abrams", enabled: true, origin: "GameBanana", link: "https://gamebanana.com/mods/7003", hero: "Abrams", files: 1, size: 40_100_000 },
  { key: "local:9c1d07", name: "Old Crosshair Pack", enabled: true, origin: "Local file", link: null, hero: null, files: 1, size: 300_000 },
];
const SAMPLE_BUNDLE_PROFILES = [
  { key: "profile:default", name: "Default", active: true, mods: 3, keys: ["gamebanana:mod:61001", "local:3f2a91", "gamebanana:mod:7003"] },
  { key: "profile:scrims", name: "Scrims", active: false, mods: 2, keys: ["gamebanana:mod:61001", "gamebanana:mod:7003"] },
];
/** The sample bundle's mods with what importing each would do now. */
function bundleMods(): ImportModPreview[] {
  return SAMPLE_BUNDLE_MODS.map((m) => {
    const there = mods.find((x) => x.name === m.name);
    if (there) return { ...m, status: "inLibrary", reason: `In your library as "${there.name}"` };
    if (m.key === "local:9c1d07") return { ...m, status: "missing", reason: "1 of its files is not in the bundle" };
    return { ...m, status: "new", reason: null };
  });
}
const holding = () => gameRunning && settings.holdWhileGameRuns;
function releaseHeld() {
  if (gameRunning) return;
  if (waitingForGame) {
    // The saved changes go in now (with any held mods below).
    waitingForGame = false;
    pendingChanges = 0;
    if (!settings.releaseHeldMods || !mods.some((m) => m.held)) {
      emit("library://changed", library());
      emit("app://toast", { level: "success", message: "Deadlock is closed: your changes are in the game now." });
      return;
    }
  }
  if (!settings.releaseHeldMods) return;
  const held = mods.filter((m) => m.held);
  if (held.length === 0) return;
  const profile = profiles.profiles.find((p) => p.id === profiles.active) ?? profiles.profiles[0];
  for (const mod of held) {
    mod.held = false;
    const entry = profile.entries.find((e) => e.modId === mod.id);
    if (entry) entry.enabled = true;
  }
  emit("library://changed", library());
  emit("app://toast", {
    level: "success",
    message:
      held.length === 1
        ? `Deadlock is closed: "${held[0].name}" is switched on now.`
        : `Deadlock is closed: ${held.length} mods that were waiting are switched on now.`,
  });
}

const game: GameStatus = {
  found: !params.has("nogame"),
  path: params.has("nogame") ? null : "D:\\SteamLibrary\\steamapps\\common\\Deadlock",
  manual: false,
  steamPath: "C:\\Program Files (x86)\\Steam",
  steamManual: false,
  addonsPath: "D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\citadel\\addons",
  gameinfo: params.has("nogame")
    ? null
    : {
        patched: !params.has("vanilla"),
        managed: !params.has("vanilla"),
        manual: false,
        searchPaths: [
          { key: "Game", value: "citadel/addons" },
          { key: "Mod", value: "citadel" },
          { key: "Write", value: "citadel" },
          { key: "Game", value: "citadel" },
          { key: "Game", value: "core" },
        ],
      },
  problem: params.has("nogame") ? "Deadlock was not found." : null,
};
/** gameinfo.gi loads mods, or is the game's own. */
const setPatched = (on: boolean) => {
  if (game.gameinfo) Object.assign(game.gameinfo, { patched: on, managed: on });
};

// gameinfo.gi's kept copies; ?gameinfobroken: the file has lost DCMM's end marker.
const gameinfoBackups: GameInfoBackup[] = [
  { name: "gameinfo_20261212-180405.gi", created: now() - 7 * DAY, size: 1874, patched: false },
  { name: "gameinfo_20261201-093010.gi", created: now() - 18 * DAY, size: 2012, patched: true },
];
let gameinfoBroken = params.has("gameinfobroken");
const gameinfoPath = "D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\citadel\\gameinfo.gi";
function gameinfoReport(): GameInfoReport {
  const patched = game.gameinfo?.patched ?? false;
  const findings: GameInfoReport["findings"] = gameinfoBroken
    ? [{ level: "problem", message: "DCMM's lines are damaged (a marker comment is missing or there twice). Switching Load mods off and on again writes them anew." }]
    : [{ level: "ok", message: `gameinfo.gi looks right: ${patched ? "the game loads the addons folder" : "mods are switched off"}.` }];
  return structuredClone({ path: gameinfoPath, findings, backups: gameinfoBackups });
}

function installed(
  n: number,
  name: string,
  kind: ModKind,
  hero: string | null,
  extra: Partial<InstalledMod> = {},
): InstalledMod {
  const local = extra.source?.type === "local";
  // A few preview mods also exist in the fake catalogue so "Installed" shows up there.
  const itemId = n <= 2 ? 5000 + n * 4 : 7000 + n;
  return {
    id: local ? `local-${n}` : `gb-${itemId}-${9000 + n}`,
    name,
    author: local ? null : ["nightowl", "brassworks", "velvetfox", "kiln", "ashgrove"][n % 5],
    category: kind === "skin" ? "Skins" : kind === "hud" ? "HUD" : kind === "sound" ? "Sounds" : "Other/Misc",
    hero,
    kind,
    thumbnail: art(n * 7 + 3, name),
    images: [art(n * 7 + 3, name), art(n * 7 + 4, name), art(n * 7 + 5, name)],
    description: "A made-up mod used to preview the interface.",
    version: `1.${n % 4}`,
    nsfw: false,
    source: { type: "gameBanana", model: "Mod", itemId, fileId: 9000 + n, fileName: `${name.toLowerCase().replace(/\W+/g, "_")}_a1b2c.zip`, fileAdded: now() - (20 + n) * DAY, profileUrl: `https://gamebanana.com/mods/${itemId}` },
    installedAt: now() - (12 + n) * DAY,
    updatedAt: now() - (12 + n) * DAY,
    size: Math.floor(4_000_000 + rand(n) * 90_000_000),
    units: [{ label: "pak01_dir.vpk", file: "u00_pak01_dir.vpk", chunks: [], enabled: true, size: 12_000_000, entryCount: 40 + n * 13, folders: { models: 12, materials: 28 } }],
    hasVariants: false,
    notes: null,
    update: null,
    files: [],
    ...extra,
  };
}

/** Like the real library: a mod from GameBanana has a list of files (made
 *  from its source when it has none), every VPK names its file, and `source`
 *  and `update` repeat the first file and the first pending update. */
function syncFiles(mod: InstalledMod): InstalledMod {
  if (mod.source.type === "local") {
    mod.files = [];
    for (const unit of mod.units) unit.part = null;
    return mod;
  }
  if (mod.files.length === 0) {
    const { fileId, fileName, fileAdded } = mod.source;
    mod.files = [{ key: fileId ? String(fileId) : "x1", fileId, fileName, fileAdded, label: null, installedAt: mod.updatedAt, update: mod.update }];
  }
  for (const unit of mod.units) if (!mod.files.some((f) => f.key === unit.part)) unit.part = mod.files[0].key;
  if (mod.files.length > 1) mod.files = mod.files.filter((f) => mod.units.some((u) => u.part === f.key));
  const first = mod.files[0];
  mod.source = { ...mod.source, fileId: first.fileId, fileName: first.fileName, fileAdded: first.fileAdded };
  mod.update = mod.files.find((f) => f.update)?.update ?? null;
  return mod;
}
/** The library's entry of a GameBanana page. */
const pageEntry = (itemId: number) => mods.find((m) => m.source.type === "gameBanana" && m.source.itemId === itemId);
const usesFile = (mod: InstalledMod, key: string) => mod.units.some((u) => u.part === key && u.enabled);
/** Switches a file of a mod on and the ones that change the same things off
 *  (in the preview: files with a folder in common). */
function useFile(mod: InstalledMod, key: string) {
  const mine = mod.units.filter((u) => u.part === key);
  if (mine.length === 0) throw { code: "invalid", message: `"${mod.name}" has no file ${key}` };
  if (!mine.some((u) => u.enabled)) mine[0].enabled = true;
  const folders = new Set(mine.flatMap((u) => Object.keys(u.folders)));
  for (const unit of mod.units) if (unit.part !== key && Object.keys(unit.folders).some((f) => folders.has(f))) unit.enabled = false;
}

let mods: InstalledMod[] = [
  installed(1, "Neon Infernus", "skin", "Infernus"),
  installed(2, "Noir Detective Haze", "skin", "Haze", {
    update: { fileId: 9902, fileName: "noir_haze_v2_d4e5f.zip", fileAdded: now() - DAY, fileSize: 31_400_000, downloadUrl: "https://gamebanana.com/dl/9902", version: "2.0", checkedAt: now() },
  }),
  installed(3, "Brass Automaton Abrams", "skin", "Abrams"),
  installed(4, "Midnight Haze", "skin", "Haze"),
  installed(5, "Minimal Health Bars", "hud", null),
  installed(6, "Jazz Club Menu Music", "sound", null),
  installed(7, "Seven: Storm Chaser", "skin", "Seven", {
    hasVariants: true,
    units: [
      { label: "Blue/pak01_dir.vpk", file: "u00_pak01_dir.vpk", chunks: [], enabled: true, size: 9_000_000, entryCount: 61, folders: { models: 20, materials: 41 } },
      { label: "Gold/pak01_dir.vpk", file: "u01_pak01_dir.vpk", chunks: [], enabled: false, size: 9_100_000, entryCount: 61, folders: { models: 20, materials: 41 } },
    ],
  }),
  installed(8, "hit_sounds", "sound", null, { source: { type: "local", originalPath: "C:\\Users\\you\\Downloads\\hit_sounds.vpk" }, author: null, category: null, thumbnail: null, images: [], description: null, version: null, units: [{ label: "hit_sounds.vpk", file: "u00_hit_sounds.vpk", chunks: [], enabled: true, size: 3_400_000, entryCount: 53, folders: { sounds: 53 } }] }),
  installed(9, "Clean Minimap", "hud", null),
  // ?heromods: mods made for one hero that are no skins.
  ...(params.has("heromods") ? [installed(10, "Haze Noir Voice Lines", "sound", "Haze"), installed(11, "Lash Ground Slam Sparks", "effects", "Lash")] : []),
];
// ?heronames: effects from "VFX/Particles", a category that names no hero.
if (params.has("heronames")) {
  const effects = ["Lady Geist's Candle Smoke", "PurpleGeist_v2", "Haze & Infernus: matching smoke", "Lady in Red Tracers"];
  mods.push(...effects.map((name, i) => installed(26 + i, name, "effects", null, { category: "VFX/Particles" })));
}
// ?nsfwmods: one that is marked, and one whose name says so.
if (params.has("nsfwmods")) {
  mods[3].nsfw = true;
  mods.push(installed(31, "Velvet Vindicta NSFW", "skin", "Vindicta"));
}
// ?covers: a skin that was added from a file, without a picture, one with two
// variants, and a pack of props with nothing to see in it.
const bare = (n: number, name: string, hero: string | null, units: { label: string; enabled: boolean }[]) =>
  installed(n, name, "skin", hero, { source: { type: "local", originalPath: `D:\\Mods\\${name}.vpk` }, author: null, category: null, thumbnail: null, images: [], description: null, version: null, hasVariants: units.length > 1, units: units.map((u, i) => ({ label: u.label, file: `u0${i}_${u.label}`, chunks: [], enabled: u.enabled, size: 9_000_000, entryCount: 40, folders: { models: 10, materials: 30 } })) });
if (params.has("covers")) {
  mods.push(bare(20, "My Old Haze Skin", "Haze", [{ label: "haze.vpk", enabled: true }]), bare(21, "Seven in Red or Green", "Seven", [{ label: "red.vpk", enabled: true }, { label: "green.vpk", enabled: false }]), bare(22, "Empty Props", null, [{ label: "props.vpk", enabled: true }]));
}
// ?fonts: a HUD mod with fonts, one of them for one of the game's own, and
// another mod below it that brings one of the same name.
if (params.has("fonts")) mods.push(installed(23, "Gothic HUD", "hud", null), installed(24, "Fancy Timer", "hud", null));
const FONTS: Record<string, [file: string, family: string, style: string, games: boolean][]> = {
  "Gothic HUD": [
    ["gothic-bold.ttf", "Gothic", "Bold", false],
    ["retaildemo-bold.otf", "Gothic", "Black", true],
  ],
  "Fancy Timer": [["gothic-bold.ttf", "Other Gothic", "Regular", false], ...["one", "two", "three", "four"].map((n): [string, string, string, boolean] => [`fancy-${n}.ttf`, `Fancy ${n}`, "Regular", false])],
};
function modFonts(mod: InstalledMod): ModFont[] {
  const on = (m: InstalledMod | undefined) => !!m && !m.fontsOff && !!game.gameinfo?.patched && activeProfile().entries.some((e) => e.modId === m.id && e.enabled);
  const above = mods.find((m) => m.name === "Gothic HUD");
  return (FONTS[mod.name] ?? []).map(([file, family, style, games]) => {
    const beaten = mod !== above && on(above) && FONTS["Gothic HUD"].some((f) => f[0] === file);
    return { file, family, style, size: 60_000, replaces: games, same: false, beatenBy: beaten ? (above?.name ?? null) : null, inGame: on(mod) && !beaten, problem: null };
  });
}
// ?needs: "Minimal Health Bars" needs a mod that is off, "Jazz Club Menu Music"
// one that is not in the library. All three are off, and a mod from the store
// needs what its page says.
if (params.has("needs")) {
  const needs: Record<string, [name: string, id: number]> = { "Minimal Health Bars": ["Clean Minimap", 7009], "Jazz Club Menu Music": ["A mod that is not installed", 5001] };
  for (const mod of mods) if (needs[mod.name]) mod.requires = [{ model: "Mod", itemId: needs[mod.name][1], name: needs[mod.name][0] }];
}
// ?mapmod: a map mod that is switched on.
if (params.has("mapmod")) mods.push(installed(10, "Rooftop Arena", "map", null, { category: "Maps" }));
// ?files: "Midnight Haze" holds three files of its page: two color schemes
// (one with an update) and optional voice lines.
if (params.has("files")) {
  const mod = mods[3];
  const file = (fileId: number, fileName: string, label: string, days: number): ModFile => ({ key: String(fileId), fileId, fileName, fileAdded: now() - days * DAY, label, installedAt: now() - 3 * DAY, update: null });
  // Its page is one of the catalogue's: the first file is that page's main file.
  if (mod.source.type === "gameBanana") mod.source = { ...mod.source, itemId: 5088, profileUrl: "https://gamebanana.com/mods/5088" };
  mod.files = [file(9088, "midnight_haze_classic_a1b2c.zip", "Classic color scheme", 30), file(9102, "midnight_haze_winter_b2c3d.zip", "Winter Frontier color scheme", 28), file(9103, "midnight_haze_voice_c3d4e.zip", "Voice lines", 20)];
  mod.files[1].update = { fileId: 9112, fileName: "midnight_haze_winter_v2_d4e5f.zip", fileAdded: now() - 2 * DAY, fileSize: 24_000_000, downloadUrl: "https://gamebanana.com/dl/9112", version: "1.4", checkedAt: now() };
  mod.units = [
    { label: "pak01_dir.vpk", file: "u00_pak01_dir.vpk", chunks: [], enabled: true, size: 21_000_000, entryCount: 88, folders: { models: 30, materials: 58 }, part: "9088" },
    { label: "pak01_dir.vpk", file: "u01_pak01_dir.vpk", chunks: [], enabled: false, size: 21_400_000, entryCount: 88, folders: { models: 30, materials: 58 }, part: "9102" },
    { label: "pak01_dir.vpk", file: "u02_pak01_dir.vpk", chunks: [], enabled: true, size: 6_300_000, entryCount: 41, folders: { sounds: 41 }, part: "9103" },
  ];
  mod.hasVariants = true;
  mod.size = mod.units.reduce((n, u) => n + u.size, 0);
}
// ?many=400: a library with so many mods more.
{
  const models = [...mods];
  for (let i = 0; i < Number(params.get("many") ?? 0); i++) {
    const copy = structuredClone(models[i % models.length]!);
    mods.push({ ...copy, id: `many-${i}`, name: `${copy.name} ${i + 2}` });
  }
}
for (const mod of mods) syncFiles(mod);

let profiles: { active: string; profiles: Profile[] } = {
  active: "default",
  profiles: [
    { id: "default", name: "Default", createdAt: now() - 30 * DAY, entries: mods.map((m, i) => ({ modId: m.id, enabled: i !== 3 && !(params.has("needs") && ["Minimal Health Bars", "Clean Minimap", "Jazz Club Menu Music"].includes(m.name)) })) },
    { id: "ranked", name: "Ranked", createdAt: now() - 9 * DAY, entries: mods.map((m, i) => ({ modId: m.id, enabled: i === 4 })) },
  ],
};

// The search for a broken mod, worked out like search.rs does it.
let search: { mods: ModMark[]; answers: boolean[] } | null = null;
function switchMod(id: string, on: boolean) {
  const entry = activeProfile().entries.find((e) => e.modId === id);
  if (entry) entry.enabled = on;
}
function searchView(): ModSearch | null {
  if (!search) return null;
  const count = search.mods.length;
  const view = (on: number[], culprits: number[] | null): ModSearch => ({
    mods: search?.mods ?? [],
    on: on.map((i) => search?.mods[i].id ?? ""),
    answers: search?.answers.length ?? 0,
    least: count < 2 ? count : Math.floor(Math.log2(count)) + 1,
    most: count < 2 ? count : Math.ceil(Math.log2(count)) + 2,
    culprits: culprits?.map((i) => (search?.mods ?? [])[i]) ?? null,
  });
  const answers = [...search.answers];
  if (answers.length === 0) return view([], null);
  if (answers.shift()) return view([], []);
  const known: number[] = [];
  let open = search.mods.map((_, i) => i);
  while (open.length > 0) {
    let [works, breaks] = [0, open.length];
    while (breaks - works > 1) {
      const middle = works + Math.floor((breaks - works) / 2);
      const answer = answers.shift();
      if (answer === undefined) return view([...known, ...open.slice(0, middle)], null);
      if (answer) breaks = middle;
      else works = middle;
    }
    known.push(open[breaks - 1]);
    open = open.slice(0, breaks - 1);
    if (open.length === 0) break;
    const answer = answers.shift();
    if (answer === undefined) return view(known, null);
    if (answer) break;
  }
  return view([], known);
}
function searchRound() {
  const now = searchView();
  if (now && !now.culprits) for (const m of now.mods) switchMod(m.id, now.on.includes(m.id));
  return { search: now, library: library(), again: false };
}

// ?crash: Deadlock crashed after two mods, autoexec.cfg and the launch options
// changed, and its crash report names one of the mods; ?crash=plain: without
// mods, and with nothing to compare with.
const marked = (n: number): ModMark => ({ id: mods[n].id, name: mods[n].name, files: "" });
let crash: CrashReport | null = !params.has("crash")
  ? null
  : params.get("crash") === "plain"
    ? { seconds: 41, dump: null, modded: false, compared: false, changes: [], suspects: [] }
    : {
        seconds: 172,
        dump: "D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\bin\\win64\\deadlock_2026_1223_041211_0_accessviolation.mdmp",
        modded: true,
        compared: true,
        changes: [
          { type: "modsAdded", mods: [marked(2), marked(8)] },
          { type: "modsUpdated", mods: [marked(0)] },
          { type: "autoexec" },
          { type: "performance", name: "Potato" },
          { type: "launchOptions", added: ["-dx11"], removed: ["-vulkan"] },
          { type: "gameUpdated" },
        ],
        suspects: [marked(2)],
      };

const DISCORD_USUAL: DiscordTexts["usual"] = {
  manager: { top: "Choosing mods", bottom: "{mods}" },
  playing: { top: "Playing Deadlock", bottom: "{mods}" },
  menu: { top: "In the main menu", bottom: "{mods}" },
  hideout: { top: "In the hideout with {party}", bottom: "{mods}" },
  queue: { top: "Looking for a match with {party}", bottom: "{mods}" },
  practice: { top: "Practicing as {hero}", bottom: "{mods}" },
  match: { top: "In a match as {hero}", bottom: "{mods}" },
  after: { top: "After a match as {hero}", bottom: "{mods}" },
  ownMap: { top: "On {map} as {hero}", bottom: "{mods}" },
  watching: { top: "Watching a match", bottom: "{mods}" },
};
/** What the program would say, in short. */
// The live view of a match. ?live=closed, nolog, vanilla, hideout, waiting,
// match or over; a match goes on a little with every look. &uncounted: nobody
// has opened the scoreboard yet.
let liveLooks = 0;
function livePlayer(hero: string, name: string, at: number, richness: number, more: Partial<LivePlayer> = {}): LivePlayer {
  const souls = Math.round(600 + at * 9.5 * richness);
  return { hero, name, level: 1 + Math.floor(at / 75), souls, kills: Math.floor(at / 210), deaths: Math.floor(at / 320), assists: Math.floor(at / 150), objectiveDamage: Math.round(at * 2.4 * richness), me: false, dead: false, backIn: null, disconnected: false, ...more };
}
function liveGame(at: number, over: boolean): LiveGame {
  const team = (players: LivePlayer[]) => ({ players, souls: players.reduce((n, p) => n + (p.souls ?? 0), 0), kills: players.reduce((n, p) => n + (p.kills ?? 0), 0) });
  const friends = (t: number) =>
    team([
      livePlayer("Haze", "velvetfox", t, 1.32, { me: true, kills: 7 }),
      livePlayer("Abrams", "kiln", t, 0.94),
      livePlayer("Ivy", "ashgrove", t, 0.9, { dead: true, backIn: 14 }),
      livePlayer("Dynamo", "nightowl", t, 0.8),
      livePlayer("Seven", "brassworks", t, 1.1),
      livePlayer("Kelvin", "someone with quite a long name", t, 0.72, { disconnected: true }),
    ]);
  const enemies = (t: number) => team(["Wraith", "Infernus", "Bebop", "Lash", "Warden", "Vindicta"].map((hero, i) => livePlayer(hero, `player ${i + 1}`, t, 1.12 - i * 0.055 + 0.12 * Math.sin(t / 210))));
  const moments = Array.from({ length: Math.floor(at / 5) }, (_, i) => (i + 1) * 5).map((t) => {
    const mine = friends(t);
    return { at: t, lead: mine.souls - enemies(t).souls, mine: mine.players[0].souls };
  });
  return { clock: at, counted: params.has("uncounted") ? null : at - (at % 60), friends: friends(at), enemies: enemies(at), moments, over };
}
function liveView(): LiveView {
  const what = params.get("live") || "closed";
  const running = what !== "closed";
  const scene = (phase: DiscordPhase) => ({ phase, hero: null, map: null });
  const view = { on: settings.liveView, logging: settings.launch.consoleLog || params.has("live"), applied: settings.liveView, running, modded: what !== "vanilla", live: null } as LiveView;
  if (!settings.liveView || !running || what === "vanilla" || what === "nolog") return view;
  if (what === "hideout") return { ...view, live: { scene: scene("hideout"), game: null } };
  if (what === "waiting") return { ...view, live: { scene: scene("match"), game: null } };
  return { ...view, live: { scene: scene(what === "over" ? "hideout" : "match"), game: liveGame(1180 + (what === "over" ? 0 : liveLooks++ * 5), what === "over") } };
}

// The Server Picker. ?relayblocks: some are blocked already, in every way
// there is; ?relayoff: Windows' firewall is off for private networks;
// ?nowindows: no such firewall; ?nogame: Deadlock was not found; ?relayno: the
// player says No to Windows; ?norelays and ?oldrelays: Valve cannot be reached.
const relay = (code: string, name: string, region: RelayRegion, block: RelayBlock = "open"): RelayPlace => ({ code, name, region, relays: 4, block: params.has("relayblocks") ? block : "open" });
const relayList: RelayPlace[] = [
  relay("ams", "Amsterdam (Netherlands)", "europe", "dcmm"),
  relay("fra", "Frankfurt (Germany)", "europe", "outdated"),
  relay("hel", "Helsinki (Finland)", "europe", "blocker"),
  relay("lhr", "London (England)", "europe", "dcmm"),
  relay("sto", "Stockholm (Kista)", "europe"),
  relay("vie", "Vienna (Austria)", "europe"),
  relay("dxb", "Dubai (United Arab Emirates)", "middleEast"),
  relay("jnb", "Johannesburg (South Africa)", "africa"),
  relay("bom2", "Mumbai (India)", "asia"),
  relay("sgp", "Singapore", "asia"),
  relay("tyo", "Tokyo (Japan)", "asia"),
  relay("syd", "Sydney (Australia)", "oceania"),
  relay("iad", "Sterling (Virginia)", "northAmerica"),
  relay("lax", "Los Angeles (California)", "northAmerica"),
  relay("gru", "Sao Paulo (Brazil)", "southAmerica"),
];
const RELAY_MS: Record<string, number> = { ams: 88, fra: 81, hel: 118, lhr: 95, sto: 109, vie: 79, dxb: 21, jnb: 164, bom2: 46, sgp: 97, tyo: 171, syd: 187, iad: 172, lax: 231 };
let relayFetched = Math.floor(Date.now() / 1000) - 3600;
let relayLeftOver = params.has("relayblocks") ? 1 : 0;
const relayPlaces = (oldBecause: string | null): RelayPlaces => ({
  supported: !params.has("nowindows"),
  places: relayList.map((p) => ({ ...p })),
  fetched: relayFetched,
  oldBecause,
  firewallOff: params.has("relayoff") ? ["private"] : [],
  program: params.has("nogame") ? null : "C:\\Steam\\steamapps\\common\\Deadlock\\game\\bin\\win64\\deadlock.exe",
  running: gameRunning,
  leftOver: relayLeftOver,
});

/** Like the core's: the hero's own first, then the part of the game's, then
 *  what holds everywhere, and in the end the usual. */
function discordShown(of: DiscordSettings, phase: DiscordPhase, hero: string): DiscordShown {
  const on = activeProfile().entries.filter((e) => e.enabled).length;
  const played = ["match", "after", "practice", "ownMap"].includes(phase) ? hero : null;
  const own = [played && of.texts[`hero:${played}`], of.texts[phase], of.texts.all].filter((o): o is DiscordOwn => !!o);
  const values: Record<string, string | null> = {
    hero: of.hero ? played : null,
    map: ["match", "after", "ownMap"].includes(phase) ? "Midtown" : null,
    party: of.party && ["match", "after", "queue", "hideout"].includes(phase) ? "a party of 3" : null,
    mods: of.mods ? `With ${on} mods` : null,
    profile: activeProfile().name,
  };
  const fill = (text: string) =>
    text
      .replace(/\{([^{}|]*)\|[^{}]*\}/g, "$1")
      .replace(/( as| with| on)? ?\{(\w+)\}/g, (_, word: string | undefined, name: string) => (values[name] ? `${word ?? ""} ${values[name]}` : ""))
      .trim() || null;
  const text = (which: "top" | "bottom" | "largeText" | "smallText") => own.map((o) => o[which]).find(Boolean);
  const picture = (which: "large" | "small"): DiscordPicture => own.map((o) => o[which]).find((p) => p.kind !== "usual") ?? { kind: "usual" };
  const there = (p: DiscordPicture): DiscordPicture => (p.kind === "hero" && !values.hero ? { kind: "logo" } : p);
  const large = there(picture("large").kind === "usual" ? { kind: "hero" } : picture("large"));
  const beside = picture("small").kind === "usual" ? ({ kind: "logo" } as const) : there(picture("small"));
  const small: DiscordPicture = JSON.stringify(beside) === JSON.stringify(large) ? { kind: "none" } : beside;
  const about = (p: DiscordPicture) => (p.kind === "hero" ? values.hero : p.kind === "logo" ? "Deadlock Custom Mod Manager" : p.kind === "game" ? "Deadlock" : null);
  return {
    top: fill(text("top") ?? DISCORD_USUAL[phase].top),
    bottom: fill(text("bottom") ?? DISCORD_USUAL[phase].bottom),
    large,
    largeText: text("largeText") ? fill(text("largeText")!) : about(large),
    small,
    smallText: small.kind === "none" ? null : text("smallText") ? fill(text("smallText")!) : about(small),
    buttons: of.buttons.filter((b) => b.label && /^https:\/\/\S+\.\S+/.test(b.link)),
    inList: of.inList,
  };
}
/** ?nocache: Steam has kept nothing yet; ?sharefail: the service is away. */
let matchData: MatchData = { cache: !params.has("nocache"), total: 0, sent: null, looked: null };

/** ?steamaccount: signed in already. ?nophone: nobody scans the code.
 *  ?steambusy: the account plays something, so nothing was asked. */
let steamAccount: SteamAccountState = {
  account: params.has("steamaccount") ? "velvetfox" : null,
  until: params.has("steamaccount") ? 1_815_000_000 : null,
  code: null,
  signingIn: false,
  asking: false,
  left: 28,
  problem: params.has("steambusy") ? "Your Steam account plays something right now. DCMM asks for your matches later." : null,
};
let steamStopped = false;
function tellSteamAccount(change: Partial<SteamAccountState>) {
  steamAccount = { ...steamAccount, ...change };
  emit("steam-account://state", { ...steamAccount });
}
/** Looks like a code, and says nothing. */
const fakeCode = (seed: number) => {
  const eye = (x: number, y: number) => (x < 7 && y < 7) || (x > 17 && y < 7) || (x < 7 && y > 17);
  const ring = (x: number, y: number) => {
    const [a, b] = [x > 17 ? x - 18 : x, y > 17 ? y - 18 : y];
    return a === 0 || b === 0 || a === 6 || b === 6 || (a > 1 && a < 5 && b > 1 && b < 5);
  };
  return Array.from({ length: 25 }, (_, y) => Array.from({ length: 25 }, (_, x) => (eye(x, y) ? (ring(x, y) ? "1" : "0") : (x * 7 + y * 13 + x * y * seed) % 5 < 2 ? "1" : "0")).join(""));
};

/** ?nodiscord: the Discord app does not run. ?refused: it runs and does not
 *  take what it is told. */
function discordStatus(): DiscordStatus {
  const { discord } = settings;
  if (!discord.enabled) return { state: "off", user: null, scene: null, shown: null, refused: null };
  const shown = discord.manager ? { scene: { phase: "manager", hero: null, map: null, party: null } as const, shown: discordShown(discord, "manager", "Haze") } : { scene: null, shown: null };
  if (params.has("nodiscord")) return { state: "waiting", user: null, ...shown, refused: null };
  return { state: "connected", user: "velvetfox", ...shown, refused: params.has("refused") ? 'child "activity" fails because "large_image" is not a valid address' : null };
}

const activeProfile = () => profiles.profiles.find((p) => p.id === profiles.active) ?? profiles.profiles[0];

function conflicts(): Conflict[] {
  const profile = activeProfile();
  const enabled = profile.entries.filter((e) => e.enabled).map((e) => e.modId);
  const out: Conflict[] = [];
  // Two mods of the same kind for the same hero (or two HUD mods) conflict.
  for (let i = 0; i < enabled.length; i++) {
    for (let j = i + 1; j < enabled.length; j++) {
      const a = mods.find((m) => m.id === enabled[i]);
      const b = mods.find((m) => m.id === enabled[j]);
      if (!a || !b || a.kind !== b.kind) continue;
      const clash = a.kind === "skin" ? a.hero && a.hero === b.hero : a.kind === "hud";
      if (clash) {
        out.push({
          winner: a.id,
          loser: b.id,
          files: a.kind === "hud" ? 3 : 27,
          examples: a.kind === "hud" ? ["panorama/layout/hud/hud_health.vxml_c"] : [`models/heroes_staging/${(a.hero ?? "hero").toLowerCase()}/${(a.hero ?? "hero").toLowerCase()}.vmdl_c`],
          tables: [],
          combined: false,
        });
      }
      // ?sharedlists: two skins that both have the game's list of heroes, and
      // two HUD mods with a list of theirs among other files.
      const shares = params.has("sharedlists") && (([a.name, b.name].includes("Neon Infernus") && [a.name, b.name].includes("Brass Automaton Abrams")) || clash);
      if (shares && !clash) out.push({ winner: a.id, loser: b.id, files: 1, examples: ["scripts/heroes.vdata_c"], tables: ["scripts/heroes.vdata_c"], combined: settings.combineTables });
      else if (shares) Object.assign(out[out.length - 1], { tables: ["scripts/generic_data.vdata_c"], combined: settings.combineTables });
    }
  }
  return out;
}

// ?outdated: two of the made-up mods were made for an older game version.
const OUTDATED = params.has("outdated") ? ["Minimal Health Bars", "Clean Minimap"] : [];
// ?oldskins: one skin without footstep sounds and with old camera points
// (like a real skin from August 2026), one with only old camera points DCMM
// converts, and one whose camera points it cannot convert.
const SILENT_SKIN = params.has("oldskins") ? "Neon Infernus" : "";
const OLD_CAMERA_SKIN = params.has("oldskins") ? "Brass Automaton Abrams" : "";
const STUCK_CAMERA_SKIN = params.has("oldskins") ? "Midnight Haze" : "";
// ?stiffskins: a skin from before the game's present animations, and one of
// which the shape does not fit them.
const STIFF_SKINS: Record<string, string | null> = params.has("stiffskins") ? { "Noir Detective Haze": null, "Midnight Haze": "the hero's body was changed since: the skin would be stretched by 3.1% of its height at the joints" } : {};
// ?formerskins: skins for heroes that have got another model since; one of
// them has another body now.
const FORMER_SKINS: Record<string, string | null> = params.has("formerskins") ? { "Neon Infernus": null, "Brass Automaton Abrams": "the hero's body was changed since: the skin would be stretched by 3.1% of its height at the joints" } : {};
// ?oldlayouts: a HUD mod that lacks what came to the game since.
const OLD_LAYOUTS: Record<string, OutdatedLayout[]> = params.has("oldlayouts")
  ? {
      "Clean Minimap": [
        { path: "panorama/layout/hud_minimap.vxml_c", lacks: ["DraftPanel", "FlexSlot", "~PingWheel", "~PlayerDot#Rank", "SafeToLeave", "SoulTimer", "StreetScore", "WeatherIcon"], since: 1_790_899_200 },
        { path: "panorama/layout/hud.vxml_c", lacks: ["PersonalBest"], since: null },
      ],
    }
  : {};
// ?oldskeletons: a skin with an old copy of a skeleton, one that has animations
// of its own for that copy, and one that has them without it.
const OLD_SKELETONS: Record<string, OutdatedSkeleton> = params.has("oldskeletons")
  ? {
      "Noir Detective Haze": { path: "models/heroes_staging/haze/haze.vnmskel_c", copy: true, lacks: 2, clips: 0, stuck: 0 },
      "Neon Infernus": { path: "models/heroes_wip/inferno/inferno.vnmskel_c", copy: true, lacks: 1, clips: 2, stuck: 0 },
      "Midnight Haze": { path: "models/heroes_staging/haze/haze.vnmskel_c", copy: false, lacks: 0, clips: 3, stuck: 3 },
    }
  : {};
// ?oldtables: a mod with an old list of heroes, and one with an old list of
// abilities that nobody can tell the version of.
const OLD_TABLES: Record<string, OutdatedTable> = params.has("oldtables")
  ? {
      "Neon Infernus": { path: "scripts/heroes.vdata_c", from: "2026-10-14", missing: 8, examples: ["Rat King", "Chessmaster", "Artist"], old: 312, own: 3, ownRows: ["Infernus", "Haze"], lost: 1 },
      "Clean Minimap": { path: "scripts/abilities.vdata_c", from: null, missing: 1, examples: ["upgrade_new_item"], old: 0, own: 0, ownRows: [], lost: 0 },
    }
  : {};
// ?lostfiles: a skin of which two files are gone from the game, and one that
// needs files of a mod that is switched off.
const LOST_FILES: Record<string, { path: string; by: string }[]> = params.has("lostfiles")
  ? {
      "Neon Infernus": [
        { path: "materials/effects/neon_noise.vtex_c", by: "models/heroes_wip/inferno/materials/inferno_coat.vmat_c" },
        { path: "models/heroes_wip/inferno/materials/inferno_flask.vmat_c", by: "models/heroes_wip/inferno/inferno.vmdl_c" },
      ],
      "Noir Detective Haze": Array.from({ length: 11 }, (_, i) => ({ path: `models/heroes_staging/haze/materials/noir_${i}.vtex_c`, by: "models/heroes_staging/haze/materials/haze_body.vmat_c" })),
    }
  : {};
const LOST_HOLDER = "Midnight Haze";
const fixChoices = new Map<string, FixChoice>();
/** Pictures made of mods without one: by mod, then by the state they are of. */
const covers = new Map<string, Map<string, string>>();

/** Mods that are being made, with what was written last and not taken yet. */
let followed: (Follow & { next?: { problem?: string; gone?: boolean } })[] = [];
const followView = () => followed.map(({ next: _, ...f }) => ({ ...f, builds: [...f.builds], stands: f.on ? f.stands : ("paused" as const) }));
const tellFollows = () => emit("follow://changed", followView());
/** Two looks, as the real watch: the first sees a change, the second takes it. */
function lookAgain() {
  for (const f of followed.filter((f) => f.on && f.next)) {
    const next = f.next!;
    if (next.gone) {
      Object.assign(f, { stands: "missing", why: `${f.path} is not there`, next: undefined });
      tellFollows();
      continue;
    }
    Object.assign(f, { stands: "changing", why: null });
    tellFollows();
    setTimeout(() => {
      if (f.next !== next || !f.on) return;
      if (gameRunning) {
        f.stands = "waiting";
        return tellFollows();
      }
      const last = f.builds.find((b) => !b.problem)?.number ?? 0;
      if (f.builds[0]?.problem) f.builds.shift();
      const bytes = 9_000_000 + last * 100_000;
      f.builds.unshift({ number: next.problem ? last : last + 1, at: now(), files: 40, bytes, problem: next.problem ?? null });
      Object.assign(f, { stands: "taken", next: undefined, taken: { files: 40, bytes, leftOut: f.kind === "folder" ? 12 : 0 } });
      if (!next.problem) mods = mods.map((m) => (m.id === f.modId ? { ...m, updatedAt: now() } : m));
      tellFollows();
    }, 120);
  }
}

function health(): ModHealth[] {
  return mods.map((m) => {
    const hero = (m.hero ?? "hero").toLowerCase();
    const outdatedModels =
      m.name === SILENT_SKIN || m.name === OLD_CAMERA_SKIN || m.name === STUCK_CAMERA_SKIN
        ? [
            {
              path: `models/heroes_staging/${hero}/${hero}.vmdl_c`,
              former: null,
              animations: false,
              misfit: null,
              footsteps: m.name === SILENT_SKIN,
              camera: true,
              cameraFixable: m.name !== STUCK_CAMERA_SKIN,
              bones: false,
            },
          ]
        : m.name in STIFF_SKINS
          ? [{ path: `models/heroes_staging/${hero}/${hero}.vmdl_c`, former: null, animations: true, misfit: STIFF_SKINS[m.name], footsteps: false, camera: false, cameraFixable: false, bones: false }]
          : m.name in FORMER_SKINS
            ? [{ path: `models/heroes_staging/${hero}/${hero}.vmdl_c`, former: m.hero, animations: false, misfit: FORMER_SKINS[m.name], footsteps: false, camera: false, cameraFixable: false, bones: false }]
            : [];
    const outdatedText = OUTDATED.includes(m.name)
      ? [
          {
            path: "resource/localization/citadel_mods/citadel_mods_english.txt",
            missing: m.name === "Clean Minimap" ? 1 : 37,
            examples: ["citadel_mod_upgrade_new_item", "citadel_mod_upgrade_new_item_desc", "citadel_mod_spirit_new"].slice(0, m.name === "Clean Minimap" ? 1 : 3),
          },
        ]
      : [];
    const choice = fixChoices.get(m.id) ?? "ask";
    const effective = choice === "ask" && settings.autoFixMods ? "fix" : choice;
    const outdatedTables = OLD_TABLES[m.name] ? [OLD_TABLES[m.name]] : [];
    const outdatedSkeletons = OLD_SKELETONS[m.name] ? [OLD_SKELETONS[m.name]] : [];
    const outdatedLayouts = OLD_LAYOUTS[m.name] ?? [];
    const fixable = outdatedText.length > 0 || outdatedTables.length > 0 || outdatedSkeletons.some(canReplace) || outdatedModels.some((o) => !o.misfit && (o.former || o.animations || o.footsteps || o.cameraFixable));
    const holder = m.name === "Noir Detective Haze" ? mods.find((other) => other.name === LOST_HOLDER) : undefined;
    const holderOn = !!holder && activeProfile().entries.some((e) => e.modId === holder.id && e.enabled);
    const lostFiles = holderOn ? [] : (LOST_FILES[m.name] ?? []).map((f) => ({ ...f, heldBy: holder?.id ?? null }));
    const status: ModHealth["status"] = fixable
      ? effective === "fix"
        ? "fixed"
        : effective === "original"
          ? "originalFiles"
          : "fixable"
      : outdatedModels.length > 0 || outdatedSkeletons.length > 0 || outdatedLayouts.length > 0 || lostFiles.length > 0
        ? "needsUpdate"
        : "works";
    return { modId: m.id, status, choice, outdatedText, outdatedModels, outdatedTables, outdatedSkeletons, outdatedLayouts, lostFiles, note: null };
  });
}

let pendingChanges = params.has("pending") ? 2 : 0;
/** Changes saved while the game ran wait for it to close. */
let waitingForGame = false;
// ?unmanaged: one VPK placed by hand in the addons folder; ?unmanaged=3: three
// (a Haze skin, a sound pack in three parts and a file that is no VPK).
const unmanaged = params.has("unmanaged") ? (params.get("unmanaged") === "3" ? ["pak07_dir.vpk", "pak08_dir.vpk", "pak11_dir.vpk"] : ["pak07_dir.vpk"]) : [];
const UNMANAGED_DETAILS: Record<string, Omit<UnmanagedFile, "name" | "path">> = {
  "pak07_dir.vpk": { chunks: [], size: 18_400_000, modified: now() - 40 * DAY, kind: "skin", hero: "Haze", entries: 64, problem: null },
  "pak08_dir.vpk": { chunks: ["pak08_000.vpk", "pak08_001.vpk"], size: 220_000_000, modified: now() - 3 * DAY, kind: "sound", hero: null, entries: 412, problem: null },
  "pak11_dir.vpk": { chunks: [], size: 1_200, modified: now() - 200 * DAY, kind: null, hero: null, entries: null, problem: "this is not a VPK file (its first bytes are not a VPK signature)" },
};

let revision = 0;
// ?looking: the game was updated, and the mods are held against its files. That takes three seconds, or as many as it says.
let looking = params.has("looking");

// ?missing: two mods' files were deleted outside DCMM (a GameBanana mod and
// one added from a file).
const missingNames = new Set(params.has("missing") ? ["Neon Infernus", "hit_sounds"] : []);

// ?unplugged: the drive with the mod files is not connected.
const DATA_FOLDER = "C:\\Users\\preview\\AppData\\Roaming\\gg.zhum.dcmm";
let place: StoragePlace = params.has("unplugged") ? { folder: "E:\\Mods\\DCMM files", standard: false, ready: false } : { folder: DATA_FOLDER, standard: true, ready: true };
let cacheWaits = false;
let shuffles: Record<string, string[]> = {};
let proxyPassword: string | null = null;
let moveStopped = false;
let usage: StorageUsage[] = [
  { kind: "mods", bytes: 2_480_000_000, files: 61 },
  { kind: "versions", bytes: 310_000_000, files: 4 },
  { kind: "snapshots", bytes: 95_000_000, files: 12 },
  { kind: "downloads", bytes: 0, files: 0 },
  { kind: "cache", bytes: 148_000_000, files: 900 },
  { kind: "logs", bytes: 9_400_000, files: 4 },
];
/** Deadlock is on D: in the preview. */
const storageState = (): StorageState => ({
  place: { ...place },
  withGame: place.ready ? place.folder.startsWith("D:") : null,
  usage: place.ready ? usage : usage.filter((u) => u.kind === "cache" || u.kind === "logs"),
  free: place.ready ? (place.folder.startsWith("D:") ? 410_000_000_000 : 21_000_000_000) : null,
  cacheWaits,
});
const movable = () => usage.filter((u) => ["mods", "versions", "snapshots", "downloads"].includes(u.kind)).reduce((n, u) => n + u.bytes, 0);

function library(applyError: string | null = null): LibraryState {
  for (const mod of mods) syncFiles(mod);
  for (const p of profiles.profiles) for (const g of p.groups ?? []) g.mods = g.mods.filter((id) => mods.some((m) => m.id === id));
  const deployed = activeProfile().entries.filter((e) => e.enabled).length;
  revision += 1;
  return structuredClone({
    revision,
    mods,
    profiles,
    deploy: game.found ? { inSync: pendingChanges === 0, pending: pendingChanges, deployed, unmanaged } : null,
    conflicts: conflicts(),
    health: looking ? [] : health(),
    looking: looking ? mods.length : 0,
    missing: mods.filter((m) => missingNames.has(m.name)).map((m) => m.id),
    nsfwByName: mods.filter((m) => !m.nsfw && /\b(nsfw|nude|lewd)\b/i.test(m.name)).map((m) => m.id),
    place: { ...place },
    applyError,
    waitingForGame: waitingForGame && pendingChanges > 0,
  });
}

function changed(): LibraryState {
  if (!settings.autoApply) pendingChanges += 1;
  else if (gameRunning && settings.waitWhileGameRuns) {
    // Like the real app: saved, and applied when the game closes.
    pendingChanges += 1;
    waitingForGame = true;
  }
  return library();
}

// -- GameBanana catalogue ----------------------------------------------------

const ADJECTIVES = ["Neon", "Noir", "Brass", "Midnight", "Velvet", "Crimson", "Ivory", "Arcane", "Gilded", "Smoky", "Electric", "Frosted", "Rusted", "Opal", "Shadow"];
const NOUNS = ["Enforcer", "Detective", "Automaton", "Phantom", "Showman", "Alchemist", "Drifter", "Sentinel", "Trickster", "Warden", "Oracle", "Smuggler"];
const OTHER = ["Minimal Health Bars", "Compact Kill Feed", "Jazz Club Menu Music", "Vinyl Hit Sounds", "Clean Minimap", "Art Deco Loading Screen", "Quiet Announcer", "Rooftop Practice Map", "Brighter Souls", "Classic Font Pack"];

/** A clip to listen to in the preview: three seconds of silence, as a WAV file. */
const SILENCE = (() => {
  const samples = 3 * 8000;
  const word = (n: number) => String.fromCharCode(n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >> 24) & 255);
  const half = (n: number) => String.fromCharCode(n & 255, (n >> 8) & 255);
  const format = `fmt ${word(16)}${half(1)}${half(1)}${word(8000)}${word(8000)}${half(1)}${half(8)}`;
  return `data:audio/wav;base64,${btoa(`RIFF${word(36 + samples)}WAVE${format}data${word(samples)}${"\x80".repeat(samples)}`)}`;
})();
/** Which of the made-up mods are sounds. */
const isSoundName = (name: string) => /Menu Music|Hit Sounds|Announcer/.test(name);

const CATALOGUE: GbSummary[] = Array.from({ length: 150 }, (_, i) => {
  const skin = i % 4 !== 3;
  const hero = HEROES[i % HEROES.length];
  const name = skin ? `${ADJECTIVES[(i * 7) % ADJECTIVES.length]} ${NOUNS[(i * 5) % NOUNS.length]} ${hero}` : `${OTHER[i % OTHER.length]}${i >= OTHER.length * 4 ? ` ${Math.floor(i / 40) + 1}` : ""}`;
  // A few of the other mods are custom maps (for the store's Maps tab).
  const root = skin ? "Skins" : name.startsWith("Rooftop Practice Map") ? "Maps" : "Other/Misc";
  return {
    id: 5000 + i,
    model: "Mod",
    name,
    profileUrl: `https://gamebanana.com/mods/${5000 + i}`,
    thumbnail: art(i * 7 + 3, name),
    images: [art(i * 7 + 3, name), art(i * 7 + 4, name), art(i * 7 + 5, name)],
    audioUrl: isSoundName(name) ? SILENCE : null,
    author: ["nightowl", "brassworks", "velvetfox", "kiln", "ashgrove"][i % 5],
    authorId: 900 + (i % 5),
    authorAvatar: null,
    likes: Math.floor(rand(i) * 900),
    views: Math.floor(rand(i + 100) * 60_000),
    comments: Math.floor(rand(i + 700) * 60),
    dateAdded: now() - (i + 1) * DAY * 1.7,
    dateModified: now() - i * DAY * 0.9,
    dateUpdated: now() - i * DAY * 0.9,
    nsfw: i % 23 === 11,
    // ?likely: one mod is not marked, but its name would say so.
    nsfwLikely: params.has("likely") && i === 2,
    obsolete: i % 19 === 6,
    hasFiles: true,
    rootCategory: root,
    category: skin ? hero : null,
    hero: skin ? hero : null,
  };
});

/** Made-up works in progress: unfinished, most without a file. */
const WIPS: GbSummary[] = Array.from({ length: 14 }, (_, i) => {
  const hero = HEROES[(i * 3) % HEROES.length];
  const name = `${ADJECTIVES[(i * 4 + 2) % ADJECTIVES.length]} ${hero} (WIP)`;
  const state = i % 5 === 4 ? "On Hold" : i % 7 === 6 ? "Completed" : "In Development";
  return {
    id: 9000 + i,
    model: "Wip",
    name,
    profileUrl: `https://gamebanana.com/wips/${9000 + i}`,
    thumbnail: art(i * 11 + 9, name),
    images: [art(i * 11 + 9, name)],
    audioUrl: null,
    author: ["nightowl", "brassworks", "velvetfox"][i % 3],
    authorId: 900 + (i % 3),
    authorAvatar: null,
    likes: Math.floor(rand(i + 300) * 150),
    views: Math.floor(rand(i + 400) * 9000),
    dateAdded: now() - (i + 2) * DAY * 3,
    dateModified: now() - i * DAY,
    dateUpdated: now() - i * DAY,
    nsfw: false,
    hasFiles: true,
    rootCategory: "Skins",
    category: null,
    hero: null,
    devState: state,
    progress: state === "Completed" ? 100 : 10 + ((i * 17) % 85),
  };
});
const WIP_CATEGORIES: GbCategory[] = [
  { id: 201, name: "Audio", count: 0, icon: null, children: [] },
  { id: 202, name: "Skins", count: WIPS.length, icon: null, children: [] },
];

const CATEGORIES: GbCategory[] = [
  { id: 1, name: "HUD", count: 38, icon: null, children: [] },
  { id: 2, name: "Maps", count: 12, icon: null, children: [] },
  { id: 3, name: "Other/Misc", count: 37, icon: null, children: [] },
  { id: 4, name: "Skins", count: 113, icon: null, children: HEROES.map((h, i) => ({ id: 100 + i, name: h, count: 6 + (i % 5), icon: null, children: [] })) },
  { id: 5, name: "Sounds", count: 38, icon: null, children: [] },
];

/** Like GameBanana: a text is one piece that has to occur in the name, and
 *  then category and sort order apply; the full-text search matches words in
 *  any order (also the author), ignores the category and sorts coarsely. */
function gbList(query: GbQuery): GbPage {
  const section = query.model === "Wip" ? WIPS : CATALOGUE.filter((m) => query.model === "Mod" || m.rootCategory === "Sounds");
  const categories = query.model === "Wip" ? WIP_CATEGORIES : CATEGORIES;
  const text = (query.search ?? "").split(",")[0].trim().toLowerCase();
  const fullTextMatches = () => {
    const words = (query.search ?? "").toLowerCase().split(/\s+/).filter(Boolean);
    return section.filter((m) => words.every((w) => `${m.name} ${m.author ?? ""} ${m.hero ?? ""}`.toLowerCase().includes(w)));
  };
  let fullText = !!query.fullText && text !== "";
  let list = section;
  if (fullText) {
    list = fullTextMatches();
  } else {
    if (text) list = list.filter((m) => m.name.toLowerCase().includes(text));
    if (query.authorId) list = list.filter((m) => m.authorId === query.authorId);
    // Preview data: every ninth mod was featured by GameBanana's staff.
    if (query.featured) list = list.filter((m) => m.id % 9 === 2);
    if (query.categoryId) {
      const root = categories.find((c) => c.id === query.categoryId);
      const sub = categories.flatMap((c) => c.children).find((c) => c.id === query.categoryId);
      if (root) list = list.filter((m) => m.rootCategory === root.name);
      if (sub) list = list.filter((m) => m.hero === sub.name);
    }
    if (text && list.length === 0 && !query.categoryId && !query.authorId) {
      // No name contains it: the full-text results stand in.
      fullText = true;
      list = fullTextMatches();
    }
  }
  const popularity = (m: GbSummary) => m.likes * 40 + m.views;
  const by = (value: (m: GbSummary) => number) => (list = [...list].sort((a, b) => value(b) - value(a)));
  if (query.sort === "newest") by((m) => m.dateAdded);
  else if (query.sort === "updated") by((m) => m.dateUpdated);
  else if (query.sort !== "default" && fullText) by(popularity);
  else if (query.sort === "likes") by((m) => m.likes);
  else if (query.sort === "views") by((m) => m.views);
  else if (query.sort === "downloads") by((m) => Math.floor(m.views / 9));
  else if (query.sort === "comments") by((m) => m.comments ?? 0);
  else if (query.sort === "latestComment") by((m) => (m.comments ?? 0) % 7);
  else if (query.sort === "oldest") list = [...list].sort((a, b) => a.dateAdded - b.dateAdded);
  else if (query.sort === "name") list = [...list].sort((a, b) => a.name.localeCompare(b.name));
  else if (query.sort === "nameReverse") list = [...list].sort((a, b) => b.name.localeCompare(a.name));
  const start = (query.page - 1) * query.perPage;
  return { records: list.slice(start, start + query.perPage), total: list.length, page: query.page, perPage: query.perPage, isComplete: start + query.perPage >= list.length, fullText };
}

/** What every fourth preview mod says it needs: one mod that is installed, one that is not. */
const REQUIRED_INSTALLED = { id: 7003, name: "Brass Automaton Abrams" };
const REQUIRED_MISSING = { id: 5001, name: "A mod that is not installed" };


/** What GameBanana's scan says about the files of a page. ?scans: not only good things. */
function scanOf(id: number): Scan {
  const at = params.has("scans") ? CATALOGUE.findIndex((m) => m.id === id) : -1;
  if (at === 0) return { state: "found", note: "infected" };
  if (at === 1) return { state: "waiting", note: null };
  if (at === 2) return { state: "unscanned", note: "Archive extraction failed (corrupt or password-protected)" };
  return { state: "clean", note: null };
}

function gbDetails(id: number): GbDetails {
  const wip = WIPS.find((m) => m.id === id);
  if (wip) {
    // Like on GameBanana: only some works in progress carry a file.
    const hasFile = id % 3 === 0;
    return {
      ...wip,
      descriptionHtml: `<p><b>${wip.name}</b> is an unfinished mod (preview data).</p>`,
      shortDescription: "A made-up work in progress.",
      version: null,
      license: null,
      downloads: hasFile ? 40 : 0,
      files: hasFile ? [{ id: 60_000 + id, name: `wip_${id}_test_build.zip`, size: 3_400_000, dateAdded: wip.dateModified, downloadUrl: "", downloads: 40, description: "Test build", md5: null, archived: false, scan: scanOf(id) }] : [],
      externalLinks: [],
      credits: [`${wip.author} (Author)`],
      removed: false,
      withheld: false,
      otherGame: null,
      videos: [],
      embeds: [],
      commentsHidden: false,
      requirements: [],
      support: [],
      licenseTerms: { allowed: [], ask: [], forbidden: [] },
      updateCount: 0,
    };
  }
  // The library's sound mod has a page as well, with something to listen to.
  const mine = mods.find((m) => m.kind === "sound" && m.source.type === "gameBanana" && m.source.itemId === id);
  const summary = CATALOGUE.find((m) => m.id === id) ?? (mine ? { ...CATALOGUE[3], id, name: mine.name } : id === 999_001 ? { ...CATALOGUE[3], id, name: "Dance off", hero: null } : undefined);
  if (!summary) throw { code: "gamebanana", message: "GameBanana: this mod does not exist (preview data)." };
  const slug = summary.name.toLowerCase().replace(/\W+/g, "_");
  const newer = pageEntry(id)?.files.flatMap((f) => (f.update ? [f.update] : [])) ?? [];
  return {
    ...summary,
    // A mod that replaces sounds has a preview to listen to (here: a moment of silence).
    audioUrl: isSoundName(summary.name) ? SILENCE : summary.audioUrl,
    descriptionHtml: `<p><b>${summary.name}</b> is placeholder content for the DCMM interface preview.</p><ul><li>Replaces the default look</li><li>Works with the current patch</li></ul><p>Made-up link: <a href="https://example.com/">example.com</a></p>`,
    shortDescription: "A made-up mod used to preview the interface.",
    version: "1.2",
    license: null,
    downloads: Math.floor(summary.views / 9),
    files: [
      ...newer.map((u) => ({ id: u.fileId, name: u.fileName, size: u.fileSize, dateAdded: u.fileAdded, downloadUrl: "", downloads: 12, description: "Fixed hair physics", md5: null, archived: false, scan: scanOf(id) })),
      { id: 4000 + id, name: `${slug}_a1b2c.zip`, size: Math.floor(6_000_000 + rand(id) * 60_000_000), dateAdded: summary.dateModified, downloadUrl: "", downloads: Math.floor(summary.views / 10), description: id % 3 === 0 ? "Main file" : null, md5: null, archived: false, scan: scanOf(id) },
      ...(id % 3 === 0 ? [{ id: 30_000 + id, name: `${slug}_no_fx_9f8e7.7z`, size: 5_200_000, dateAdded: summary.dateModified - DAY, downloadUrl: "", downloads: 41, description: "Without particle effects", md5: null, archived: false, scan: scanOf(id) }] : []),
      // ?manyfiles: a mod whose page has add-ons and other colors besides.
      ...(params.has("manyfiles")
        ? ["(optional) pink hair", "(optional) white hair", "Bow for the hat, goes with every version", "Shorter coat"].map((description, i) => ({ id: 40_000 + id * 10 + i, name: `${slug}_part_${i + 1}.7z`, size: 800_000 + i * 2_400_000, dateAdded: summary.dateModified - (i + 2) * DAY, downloadUrl: "", downloads: 20 + i, description, md5: null, archived: false, scan: scanOf(id) }))
        : []),
      ...(id % 2 === 0 ? [{ id: 20_000 + id, name: `${slug}_old_3c2b1.zip`, size: 4_100_000, dateAdded: summary.dateAdded, downloadUrl: "", downloads: 300, description: null, md5: null, archived: true, scan: scanOf(id) }] : []),
    ],
    externalLinks: id % 5 === 0 ? [{ url: "https://example.com/mirror", description: "Mirror (example)" }] : [],
    credits: [`${summary.author} (Author)`],
    removed: id % 29 === 13,
    withheld: id % 29 === 13,
    // An address can name a mod for any game.
    otherGame: id === 999_001 ? "Another Game" : null,
    // Every fourth mod needs two others and something from elsewhere.
    // Every fourth mod has a YouTube video, every eighth also one on Vimeo,
    // every twelfth also one on a site that does not play here.
    videos: [
      ...(id % 4 === 0 ? ["https://www.youtube.com/watch?v=preview0001"] : []),
      ...(id % 8 === 0 ? ["https://vimeo.com/1203014251"] : []),
      ...(id % 12 === 0 ? ["https://streamable.com/preview"] : []),
    ],
    embeds: [
      ...(id % 4 === 0 ? [{ provider: "youtube" as const, id: "preview0001", hash: null, url: "https://www.youtube.com/watch?v=preview0001" }] : []),
      ...(id % 8 === 0 ? [{ provider: "vimeo" as const, id: "1203014251", hash: null, url: "https://vimeo.com/1203014251" }] : []),
    ],
    // As on GameBanana, an author can turn comments off.
    commentsHidden: summary.name === "Compact Kill Feed",
    requirements:
      id % 4 === 0
        ? [
            { name: REQUIRED_INSTALLED.name, url: `https://gamebanana.com/mods/${REQUIRED_INSTALLED.id}`, model: "Mod", itemId: REQUIRED_INSTALLED.id },
            { name: REQUIRED_MISSING.name, url: `https://gamebanana.com/mods/${REQUIRED_MISSING.id}`, model: "Mod", itemId: REQUIRED_MISSING.id },
            { name: "A tool from elsewhere", url: "https://example.com/tool", model: null, itemId: null },
          ]
        : [],
    support: id % 4 === 0 ? [{ url: "https://ko-fi.com/preview", description: "Ko-fi Profile" }] : [],
    licenseTerms: { allowed: ["Share it unchanged"], ask: ["Modify it", "Convert it to another game"], forbidden: id % 2 === 0 ? ["Sell it"] : [] },
    updateCount: id % 2 === 0 ? 2 : 0,
  };
}

/** Preview collections: 60 of them, in six sizes. */
const COLLECTION_SIZES = [5, 8, 12, 30, 81, 120];
const COLLECTIONS: GbCollection[] = Array.from({ length: 60 }, (_, i) => {
  const author = ["nightowl", "brassworks", "velvetfox", "kiln", "ashgrove"][i % 5];
  const theme = ["Winter", "Neon", "Classic", "Arcade"][i % 4];
  return {
    id: 8000 + i,
    name: `${theme} pack ${i + 1}`,
    profileUrl: `https://gamebanana.com/collections/${8000 + i}`,
    thumbnail: art(300 + i, `${theme} ${i + 1}`),
    author,
    authorId: 900 + (i % 5),
    items: COLLECTION_SIZES[i % 6],
    likes: (i * 7) % 23,
    dateAdded: now() - (i + 2) * DAY,
    dateUpdated: now() - i * DAY,
    nsfw: i % 13 === 7,
    descriptionHtml: "",
  };
});

function gbCollections(query: { page: number; perPage?: number; sort: GbSort; search: string | null }): GbCollectionPage {
  const text = (query.search ?? "").split(",")[0].trim().toLowerCase();
  let list = text ? COLLECTIONS.filter((c) => c.name.toLowerCase().includes(text)) : COLLECTIONS;
  if (query.sort === "likes") list = [...list].sort((a, b) => b.likes - a.likes);
  if (query.sort === "name") list = [...list].sort((a, b) => a.name.localeCompare(b.name));
  if (query.sort === "newest") list = [...list].sort((a, b) => b.dateAdded - a.dateAdded);
  const perPage = query.perPage || 24;
  const start = (Math.max(1, query.page) - 1) * perPage;
  return { records: list.slice(start, start + perPage), total: list.length, page: query.page, isComplete: start + perPage >= list.length };
}

/** A preview collection holds the first mods of the catalogue, and one request DCMM cannot install. */
function gbCollectionItems(id: number, page: number): GbCollectionItems {
  const collection = COLLECTIONS.find((c) => c.id === id);
  if (!collection) throw { code: "gamebanana", message: "GameBanana: this collection does not exist (preview data)." };
  const mods = CATALOGUE.slice(0, Math.min(collection.items - 1, CATALOGUE.length));
  const start = (page - 1) * 15;
  const records = mods.slice(start, start + 15);
  const last = start + 15 >= mods.length;
  return { records, other: last ? 1 : 0, total: collection.items, page, isComplete: last };
}

/** Preview data for a mod page's changelog. */
function gbUpdates(id: number): GbUpdateNotes {
  if (id % 2 !== 0) return { total: 0, records: [] };
  return {
    total: 2,
    records: [
      { id: id * 10 + 2, name: "Second release", version: "1.2", date: now() - 2 * DAY, textHtml: "<p>Fixed the <b>hair physics</b>.</p>", changes: [{ kind: "Bugfix", text: "Hair no longer clips" }, { kind: "Addition", text: "A second color" }] },
      { id: id * 10 + 1, name: "First release", version: "1.0", date: now() - 30 * DAY, textHtml: "", changes: [] },
    ],
  };
}

/** Preview data for a mod page's comments: 32 of them, 15 to a page. */
function gbPosts(id: number, page: number): GbPostPage {
  const total = 32;
  const start = (page - 1) * 15;
  const records = Array.from({ length: Math.max(0, Math.min(15, total - start)) }, (_, i) => {
    const n = start + i + 1;
    return { id: id * 100 + n, author: n % 7 === 0 ? null : `commenter${n}`, date: now() - n * 3600, textHtml: `<p>Comment ${n} on this mod. <script>window.__hacked = true</script><a href="https://example.com/c${n}">a link</a></p>`, replies: n % 3, pinned: n === 1, profileUrl: `https://gamebanana.com/posts/${id * 100 + n}` };
  });
  return { total, page, isComplete: start + 15 >= total, records };
}

// -- downloads ---------------------------------------------------------------

let downloads: DownloadItem[] = params.has("downloads")
  ? [
      { id: "dl-1", name: "Gilded Showman Lash", fileId: 1, fileName: "gilded_showman_lash_a1b2c.zip", thumbnail: art(301, "Gilded Lash"), status: "downloading", received: 18_400_000, total: 46_000_000, speed: 3_200_000, server: "filecache39.gamebanana.com", pieces: 4, switched: params.has("switched") ? "filecache20.gamebanana.com sent nothing for 20 seconds, so the rest of part 3 comes from filecache39.gamebanana.com." : null, quiet: params.has("quiet") ? 9 : 0, slow: params.has("slow"), error: null, scan: null, note: null, modId: null, config: null, nsfw: false, nsfwLikely: false, isUpdate: false, site: null, chosen: false, startedAt: now() - 6, finishedAt: null },
      { id: "dl-2", name: "Noir Detective Haze", fileId: 2, fileName: "noir_haze_v2_d4e5f.zip", thumbnail: art(17, "Noir Haze"), status: "queued", received: 0, total: 31_400_000, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: null, scan: null, note: null, modId: null, config: null, nsfw: false, nsfwLikely: false, isUpdate: true, site: null, chosen: false, startedAt: now() - 3, finishedAt: null },
      { id: "dl-3", name: "Compact Kill Feed", fileId: 3, fileName: "compact_kill_feed.zip", thumbnail: art(77, "Kill Feed"), status: "done", received: 2_100_000, total: 2_100_000, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: null, scan: null, note: null, modId: mods[4].id, config: null, nsfw: false, nsfwLikely: false, isUpdate: false, site: null, chosen: false, startedAt: now() - 400, finishedAt: now() - 380 },
      { id: "dl-4", name: "Rooftop Practice Map", fileId: 4, fileName: "rooftop_practice.rar", thumbnail: art(91, "Rooftop"), status: "failed", received: 0, total: 88_000_000, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: "the download was cut off (39.1 MB of 83.9 MB). Retry continues where it stopped.", scan: null, note: null, modId: null, config: null, nsfw: false, nsfwLikely: false, isUpdate: false, site: null, chosen: false, startedAt: now() - 900, finishedAt: now() - 860 },
      { id: "dl-5", name: "Velvet Night Seven", fileId: 5, fileName: "velvet_night_seven.zip", thumbnail: art(52, "Velvet Seven"), status: "paused", received: 12_600_000, total: 40_000_000, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: null, scan: null, note: "Stopped when DCMM closed. Resume continues where it stopped.", modId: null, config: null, nsfw: params.has("nsfwmods"), nsfwLikely: false, isUpdate: false, site: null, chosen: false, startedAt: now() - 7200, finishedAt: null },
    ]
  : [];

/** Download id -> the installed mod it updates. */
const replaceTargets = new Map<string, string>();
/** Download id -> the request that started it. */
const requests = new Map<string, SiteRequest>();

/** The VPKs a download brings. The "without particle effects" files hold
 *  three color variants, like archives that ship alternatives: the first is
 *  switched on. */
function downloadedUnits(fileName: string, from: number, paths?: string[]): InstalledMod["units"] {
  const name = (i: number) => `u${String(from + i).padStart(2, "0")}_pak01_dir.vpk`;
  if (paths) return paths.map((label, i) => ({ label, file: name(i), chunks: [], enabled: true, size: 900_000 + i * 200_000, entryCount: 9 + i, folders: { materials: 9 + i } }));
  if (/_no_fx_/.test(fileName))
    return ["Crimson", "Teal", "Gold"].map((color, i) => ({ label: `${color}/pak01_dir.vpk`, file: name(i), chunks: [], enabled: i === 0, size: 4_000_000 + i * 600_000, entryCount: 30 + i, folders: { materials: 30 + i } }));
  return [{ label: "pak01_dir.vpk", file: name(0), chunks: [], enabled: true, size: 12_000_000, entryCount: 64, folders: { models: 12, materials: 52 } }];
}

let ticking = false;
function tick() {
  if (ticking) return;
  ticking = true;
  const timer = window.setInterval(() => {
    let active = false;
    for (const item of downloads) {
      if (item.status === "queued" && !downloads.some((d) => d.status === "downloading")) item.status = "downloading";
      if (item.status === "downloading" && item.quiet > 0) {
        // A server that has gone silent: nothing arrives.
        active = true;
        item.speed = 0;
      } else if (item.status === "downloading" && item.slow) {
        active = true;
        item.speed = 60_000 + Math.floor(Math.random() * 40_000);
        item.received = Math.min(item.total - 1, item.received + item.speed / 4);
      } else if (item.status === "downloading") {
        active = true;
        item.server ??= "filecache39.gamebanana.com";
        if (item.received === 0) item.pieces = settings.fasterDownloads && item.total >= 8 * 1024 * 1024 ? 4 : 1;
        item.speed = 2_500_000 + Math.floor(Math.random() * 2_000_000);
        item.received = Math.min(item.total, item.received + item.speed / 4);
        if (item.received >= item.total) {
          item.status = "installing";
          item.speed = 0;
          item.switched = null;
        }
      } else if (item.status === "waiting") {
        // An update that arrived while the game runs is installed once it closes.
        active = true;
        if (!holding()) {
          item.status = "installing";
          item.note = null;
        }
      } else if (item.status === "installing") {
        active = true;
        const request = requests.get(item.id);
        // An update, or a file the library has already, takes that file's place.
        const existing =
          mods.find((m) => m.id === replaceTargets.get(item.id)) ??
          (request ? mods.find((m) => m.files.some((f) => f.fileId === request.fileId && f.fileId !== 0)) : undefined);
        if (existing && holding()) {
          item.status = "waiting";
          item.note = WAITING_NOTE;
          continue;
        }
        item.status = "done";
        item.finishedAt = now();
        // ?configdl=only: a download is a performance config; =with: a mod with one.
        const inIt = params.get("configdl");
        if (inIt && request) item.config = { author: request.author, page: `https://gamebanana.com/mods/${request.itemId}`, only: inIt === "only" };
        if (inIt === "only") {
          item.note = "This is a performance config, not a mod: nothing was added to your library.";
          continue;
        }
        const joined = !existing && request ? (request.from ? mods.find((m) => m.source.type === "site" && m.source.itemId === request.itemId) : pageEntry(request.itemId)) : undefined;
        if (existing && request) {
          // An update happens in place, like in the real backend: same id,
          // same position and enabled state; name, hero and notes stay, and
          // the file it replaces is now the one that was downloaded.
          const old =
            existing.files.find((f) => f.key === request.replacesFile) ??
            existing.files.find((f) => f.fileId === request.fileId) ??
            existing.files[0];
          const oldKey = old.key;
          Object.assign(old, { key: String(request.fileId), fileId: request.fileId, fileName: request.fileName, fileAdded: request.fileAdded, label: request.fileLabel ?? old.label, update: null, installedAt: now(), remote: request.from?.file });
          if (request.from) existing.source = request.from;
          for (const unit of existing.units) if (unit.part === oldKey) unit.part = old.key;
          missingNames.delete(existing.name);
          existing.updatedAt = now();
          existing.version = request.from ? request.version : existing.version ? `${existing.version}+` : "2.0";
          syncFiles(existing);
          item.modId = existing.id;
        } else if (joined && request) {
          // Another file of a page the library has joins its entry; it is
          // off until it is chosen, as it changes the same things.
          const key = String(request.fileId);
          joined.files = joined.files.filter((f) => f.key !== key);
          joined.files.push({ key, fileId: request.fileId, fileName: request.fileName, fileAdded: request.fileAdded, label: request.fileLabel, installedAt: now(), update: null, remote: request.from?.file });
          joined.units = [...joined.units.filter((u) => u.part !== key), ...downloadedUnits(request.fileName, joined.units.length, request.from?.parts?.inFile).map((u) => ({ ...u, enabled: false, part: key }))];
          joined.hasVariants = true;
          joined.updatedAt = now();
          joined.size = joined.units.reduce((n, u) => n + u.size, 0);
          if (request.useAfter) useFile(joined, key);
          item.note = request.useAfter ? JOINED_USED_NOTE : JOINED_OFF_NOTE;
          if (request.from?.parts) useVpks(joined, request.from.parts.vpks);
          syncFiles(joined);
          item.modId = joined.id;
        } else {
          const n = 50 + mods.length;
          const mod = installed(n, item.name, "skin", HEROES.find((h) => item.name.includes(h)) ?? null);
          mod.units = downloadedUnits(request?.fileName ?? "", 0, request?.from?.parts?.inFile);
          mod.hasVariants = mod.units.length > 1;
          // Like the real backend, the installed mod remembers which store
          // item and file it came from, so the store shows it as installed.
          if (request && mod.source.type === "gameBanana") {
            mod.source = { ...mod.source, model: request.model, itemId: request.itemId, fileId: request.fileId, fileName: request.fileName, fileAdded: request.fileAdded };
            mod.files = [{ key: String(request.fileId), fileId: request.fileId, fileName: request.fileName, fileAdded: request.fileAdded, label: request.fileLabel, installedAt: now(), update: null, remote: request.from?.file }];
            mod.thumbnail = request.thumbnail ?? mod.thumbnail;
            if (params.has("needs")) mod.requires = gbDetails(request.itemId).requirements.flatMap((r) => (r.model && r.itemId ? [{ model: r.model, itemId: r.itemId, name: r.name }] : []));
            if (request.from) Object.assign(mod, { source: request.from, author: request.author, category: request.category, hero: request.hero, description: request.description, version: request.version, images: request.images });
          }
          for (const u of mod.units) u.part ??= mod.files[0]?.key ?? null;
          if (request?.from?.parts) useVpks(mod, request.from.parts.vpks);
          syncFiles(mod);
          mods = [...mods.filter((m) => m.name !== item.name), mod];
          // While the game runs a new mod is added switched off, and with
          // "Switch new mods on" off it always is.
          const wanted = settings.enableNewMods;
          const held = holding() && wanted;
          if (held) {
            item.note = heldNote();
            mod.held = true;
          } else if (!wanted) {
            item.note = "Added switched off, as Settings > Mods > Switch new mods on is off. Switch it on in the Mods Library.";
          }
          for (const p of profiles.profiles) {
            p.entries = [{ modId: mod.id, enabled: p.id === profiles.active && wanted && !held }, ...p.entries.filter((e) => mods.some((m) => m.id === e.modId) && e.modId !== mod.id)];
          }
          item.modId = mod.id;
        }
        emit("library://changed", library());
      }
    }
    emit("downloads://changed", downloads);
    if (!active) {
      window.clearInterval(timer);
      ticking = false;
    }
  }, 250);
}
if (downloads.some((d) => d.status === "downloading")) window.setTimeout(tick, 1200);

// -- the player profile --------------------------------------------------------

/** ?player: a Steam account is connected from the start. */
let player: Player | null = params.has("player") ? { accountId: 1234567, name: "Preview Player", avatar: art(640, "Preview Player"), connectedBy: "signIn", connectedAt: now() - DAY } : null;
/** Ends the sign-in under way, as Cancel does. */
let endSignIn: (() => void) | null = null;
const PC_ACCOUNTS: LocalAccount[] = [
  { accountId: 1234567, name: "Preview Player", mostRecent: true, lastLogin: now() - 3 * 3600 },
  { accountId: 7654321, name: "Second Account", mostRecent: false, lastLogin: now() - 40 * DAY },
];
const PLAYERS: FoundPlayer[] = [
  { accountId: 2223334, name: "nightowl", avatar: art(641, "Night Owl"), recentMatches: 31 },
  { accountId: 2223335, name: "nightowl_2", avatar: null, recentMatches: 0 },
];
/** 160 made-up matches over the year, newest first. */
const PLAYED: PlayerMatch[] = Array.from({ length: 160 }, (_, i) => {
  const r = (n: number) => rand(9000 + i * 7 + n);
  const kind = i % 9 === 4 ? "streetBrawl" : i % 3 === 0 ? "ranked" : "standard";
  const won = r(1) < 0.55;
  return {
    id: 90_000_000 - i * 411,
    start: now() - 5400 - Math.floor(i * 2.1 * DAY + r(2) * 40_000),
    durationS: kind === "streetBrawl" ? 700 + Math.floor(r(3) * 400) : 1700 + Math.floor(r(3) * 1300),
    heroId: [4, 4, 5, 13, 4, 5, 9][Math.floor(r(4) * 7)],
    kind,
    won,
    kills: Math.floor((won ? 6 : 3) + r(5) * 11),
    deaths: Math.floor((won ? 2 : 5) + r(6) * 7),
    assists: Math.floor(4 + r(7) * 14),
    souls: Math.floor(28_000 + r(8) * 34_000),
    lastHits: Math.floor(90 + r(9) * 210),
    denies: Math.floor(r(10) * 14),
    heroLevel: Math.floor(24 + r(11) * 12),
    badge: kind === "ranked" ? 82 + Math.floor((160 - i) / 60) : null,
  };
});
function recordOf(list: PlayerMatch[]): PlayerRecord {
  const total = (pick: (m: PlayerMatch) => number, of = list) => of.reduce((n, m) => n + pick(m), 0);
  let run = 0;
  let streak = 0;
  let ended = false;
  let longestWins = 0;
  let longestLosses = 0;
  for (const m of list) {
    if (run !== 0 && m.won !== run > 0) {
      ended = true;
      run = 0;
    }
    run += m.won ? 1 : -1;
    if (!ended) streak = run;
    longestWins = Math.max(longestWins, run);
    longestLosses = Math.max(longestLosses, -run);
  }
  const heroes = [...new Set(list.map((m) => m.heroId))].map((heroId) => {
    const of = list.filter((m) => m.heroId === heroId);
    return { heroId, matches: of.length, wins: of.filter((m) => m.won).length, kills: total((m) => m.kills, of), deaths: total((m) => m.deaths, of), assists: total((m) => m.assists, of), souls: total((m) => m.souls, of), lastHits: total((m) => m.lastHits, of), denies: total((m) => m.denies, of), timeS: total((m) => m.durationS, of) };
  });
  heroes.sort((a, b) => b.matches - a.matches);
  return { matches: list.length, wins: list.filter((m) => m.won).length, kills: total((m) => m.kills), deaths: total((m) => m.deaths), assists: total((m) => m.assists), souls: total((m) => m.souls), timeS: total((m) => m.durationS), streak, longestWins, longestLosses, heroes };
}
let lastWhich: Which | null = null;
/** Which made-up matches count. */
const counts = (which: Which) => (m: PlayerMatch) =>
  (which.kind === null || m.kind === which.kind) && (which.since === null || m.start >= which.since) && (which.until === null || m.start < which.until);
function playerOverview(which: Which): PlayerOverview {
  if (!player) throw { code: "invalid", message: "no Steam account is connected" };
  const known = params.has("nomatches") ? [] : PLAYED;
  const list = known.filter(counts({ ...which, kind: null }));
  const of = (kind: PlayerMatch["kind"]) => recordOf(list.filter((m) => m.kind === kind));
  const activity = Array.from({ length: 91 }, (_, i) => known.filter((m) => Math.floor((now() - m.start) / DAY) === 90 - i).length);
  return {
    player,
    rank: known.length > 0 ? { badge: 84, name: "Oracle 4", color: "#955138", image: null } : null,
    records: { all: recordOf(list), standard: of("standard"), ranked: of("ranked"), streetBrawl: of("streetBrawl") },
    matches: list.slice(0, 100),
    since: known.at(-1)?.start ?? null,
    activity,
    notes: [],
  };
}

/** The preview's shop: made-up items, twelve of each kind. */
const SHOP: ShopItem[] = (["weapon", "vitality", "spirit"] as const).flatMap((slot, s) =>
  Array.from({ length: 12 }, (_, i) => ({
    id: 5000 + s * 100 + i,
    name: `${["Brass", "Copper", "Silver", "Velvet"][i % 4]} ${{ weapon: ["Barrel", "Trigger", "Scope"], vitality: ["Vest", "Tonic", "Charm"], spirit: ["Candle", "Totem", "Veil"] }[slot][Math.floor(i / 4)]}`,
    image: null,
    slot,
    tier: Math.floor(i / 3) + 1,
    cost: [800, 1600, 3200, 6400][Math.floor(i / 3)],
  })),
);
/** One made-up match: the preview's player and eleven others. */
function matchView(id: number): MatchView {
  const known = PLAYED.find((m) => m.id === id);
  if (!known) throw { code: "not_found", message: "api.deadlock-api.com could not find that item (HTTP 404)." };
  const r = (n: number) => rand(id * 3 + n);
  const end = known.durationS;
  const times = [180, 360, 540, 720, 900, 1200, 1500, 1800, 2100, 2400, 2700, 3000].filter((t) => t < end).concat(end);
  const players: MatchPlayer[] = Array.from({ length: 12 }, (_, i) => {
    const me = i === 2;
    const team = i < 6 ? 0 : 1;
    const strong = (team === 0) === known.won ? 1.08 : 0.94;
    const souls = me ? known.souls : Math.floor((26_000 + r(i) * 30_000) * strong * (end / 2400));
    // The other team starts better, the winner ends better.
    const curve = times.map((at) => ({ at, souls: Math.floor(souls * (at / end) ** (team === 0 ? 1.18 : 1.02)) }));
    const purchases: Purchase[] = [];
    for (let n = 0; n < 9; n += 1) {
      const item = SHOP[Math.floor(r(i * 40 + n) * SHOP.length)];
      purchases.push({ item: item.id, at: Math.floor(60 + (n / 9) * (end - 200)), until: null, gone: null });
    }
    // The first item becomes part of the fourth, the second is sold late.
    purchases[0].until = purchases[3].at;
    purchases[0].gone = "usedUp";
    purchases[1].until = Math.floor(end * 0.8);
    purchases[1].gone = "sold";
    return {
      accountId: me ? (player?.accountId ?? 1) : 700_000 + i,
      heroId: me ? known.heroId : ((i * 3 + known.heroId) % 20) + 1,
      team,
      level: me ? known.heroLevel : 20 + Math.floor(r(i + 60) * 14),
      kills: me ? known.kills : Math.floor(r(i + 70) * 12),
      deaths: me ? known.deaths : Math.floor(1 + r(i + 80) * 9),
      assists: me ? known.assists : Math.floor(r(i + 90) * 16),
      souls,
      lastHits: me ? known.lastHits : Math.floor(80 + r(i + 100) * 180),
      denies: me ? known.denies : Math.floor(r(i + 110) * 12),
      heroDamage: Math.floor(9000 + r(i + 120) * 32_000),
      objectiveDamage: Math.floor(r(i + 130) * 9000),
      healing: Math.floor(500 + r(i + 140) * 14_000),
      damageTaken: Math.floor(12_000 + r(i + 150) * 30_000),
      accuracy: 0.35 + r(i + 160) * 0.3,
      headshots: r(i + 170) * 0.25,
      mvp: i === 4 ? 1 : null,
      leftAt: i === 9 ? Math.floor(end * 0.6) : null,
      purchases,
      curve,
    };
  });
  players.sort((a, b) => a.team - b.team || b.souls - a.souls);
  const souls = times.map((at) => ({
    at,
    teams: [0, 1].map((team) => players.filter((p) => p.team === team).reduce((n, p) => n + (p.curve.find((s) => s.at === at)?.souls ?? 0), 0)) as [number, number],
  }));
  const bought = new Set(players.flatMap((p) => p.purchases.map((b) => b.item)));
  return {
    details: {
      id,
      start: known.start,
      durationS: end,
      kind: known.kind,
      winner: known.won ? 0 : 1,
      badges: known.kind === "ranked" ? [82, 84] : [null, null],
      players,
      souls,
      fallen: [
        { team: 0, building: "guardian", at: 420 },
        { team: 1, building: "guardian", at: 610 },
        { team: 1, building: "guardian", at: 700 },
        { team: 1, building: "walker", at: 1100 },
      ],
      rejuvenators: [1, 0],
    },
    items: SHOP.filter((i) => bought.has(i.id)),
    // Steam shows no name for one of them.
    people: players.filter((p) => p.accountId !== 700_007).map((p) => ({ accountId: p.accountId, name: p.accountId < 700_000 || p.accountId > 700_011 ? (player?.name ?? "You") : `Player ${p.accountId - 700_000}`, avatar: null })),
    ranks: known.kind === "ranked" ? [{ badge: 82, name: "Oracle 2", color: "#955138", image: null }, { badge: 84, name: "Oracle 4", color: "#955138", image: null }] : [null, null],
  };
}

/** The matches that count and, when asked for, on one hero. */
const playedAs = (which: Which, hero: number | null = null) => PLAYED.filter((m) => counts(which)(m) && (hero === null || m.heroId === hero));
/** What was bought in a made-up match: twelve items, the same ones each time. */
const boughtIn = (m: PlayerMatch) => [...new Set(Array.from({ length: 12 }, (_, n) => Math.floor(rand(m.id + n * 13) ** 1.6 * SHOP.length)))].map((i) => SHOP[i]);
function playerItems(which: Which, hero: number | null): PlayerItems {
  const list = playedAs(which, hero);
  const items = SHOP.map((item) => {
    const matches = list.filter((m) => boughtIn(m).includes(item));
    return { item: item.id, matches: matches.length, wins: matches.filter((m) => m.won).length, boughtAt: 150 + Math.floor((item.cost / 6400) * 1100 + rand(item.id) * 300) };
  }).filter((i) => i.matches > 0);
  items.sort((a, b) => b.matches - a.matches || b.wins - a.wins);
  return { items, shop: SHOP.filter((i) => items.some((r) => r.item === i.id)) };
}
/** Fourteen people of the preview's matches; the third has no name to show. */
function playerPeople(which: Which, friends: boolean): PlayerPeople {
  const list = playedAs(which);
  const side = (from: number, often: number): MetPerson[] =>
    Array.from({ length: 7 }, (_, i) => {
      const matches = list.filter((m) => rand(m.id + from + i) < often / (i + 1));
      return { accountId: 710_000 + from + i, matches: matches.length, wins: matches.filter((m) => m.won).length, name: i === 2 ? null : `${from === 0 ? "Teammate" : "Rival"} ${i + 1}`, avatar: null };
    })
      .filter((p) => p.matches >= 2)
      .sort((a, b) => b.matches - a.matches);
  const mates = side(0, 0.4);
  return { mates: friends ? mates.slice(0, 2) : mates, opponents: side(100, 0.15) };
}

/** What the interface asked to save as a picture. */
/** What the 3D preview asked for, for the checks. */
const previews: { from: PaintFrom; path: string; look: number; with: PreviewWith; plain: boolean }[] = [];
/** The effects the window asked for: "own", or what they go with. */
const effectsAsked: string[] = [];
/** The pictures of heroes it asked to save, and those of the mods made of them. */
const heroRequests: PicturesRequest[] = [];
const heroPixels = new Map<string, Uint8Array>();
/** "<mod> <path>" -> a WAV; null: silence. */
const heroSounds = new Map<string, Uint8Array | null>();
const soundRequests: (SoundsRequest & { sounds: { files: string[]; own: { channels: number; count: number; peak: number; mp3: number | null } | null }[] })[] = [];
/** What was asked for to be played: "game sounds/..." or "mod sounds/...". */
const heardSounds: string[] = [];
/** The colors for effects it was asked to save. */
const effectRequests: EffectsRequest[] = [];

/** A sound file from a function that gives each sample. */
function mockWav(channels: number, at: (i: number) => number, count: number): Uint8Array {
  const out = new Uint8Array(44 + count * channels * 2);
  const view = new DataView(out.buffer);
  const text = (from: number, value: string) => [...value].forEach((c, i) => view.setUint8(from + i, c.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, out.length - 8, true);
  text(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, channels, true);
  view.setUint32(24, 44100, true);
  view.setUint32(28, 88200 * channels, true);
  view.setUint16(32, channels * 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, out.length - 44, true);
  for (let i = 0; i < count * channels; i++) view.setInt16(44 + i * 2, Math.round(at(i) * 32767), true);
  return out;
}

function mockSoundGroups(code: string): SoundGroup[] {
  const at = (path: string) => `sounds/${path}.vsnd_c`;
  const lines = ["They took out Abrams!", "Sweet dreams…", "Behind you.", "I need a moment."];
  return [
    {
      id: "ability1",
      name: "Sleep Dagger",
      events: [
        { name: "Cast", seconds: 1.7, files: [at(`abilities/${code}/dagger_cast`)] },
        { name: "Projectile loop", seconds: 7.5, files: [at(`abilities/${code}/dagger_lp`)] },
        { name: "Sleep", seconds: 7.6, files: [at("gameplay/sleep")], also: ["items", "the game itself"] },
      ],
    },
    {
      id: "weapon",
      name: "Weapon",
      events: [
        { name: "Fire", seconds: 0.5, files: [1, 2, 3].map((n) => at(`weapons/${code}/fire_0${n}`)) },
        { name: "Fire, tail", seconds: 1.2, files: [at(`weapons/${code}/fire_tail_01`)] },
        { name: "Reload start", seconds: 1.05, files: [at(`weapons/${code}/reload_01`)] },
      ],
    },
    { id: "voice", name: "Voice lines", events: Array.from({ length: 300 }, (_, i) => ({ name: `Line ${String(i + 1).padStart(3, "0")}`, text: lines[i % lines.length]!, seconds: 1 + (i % 30) / 10, files: [at(`vo/${code}/line_${String(i + 1).padStart(3, "0")}`)] })) },
  ];
}

/** Puts a mod made in DCMM into the library, or changes it. */
function addMade(old: InstalledMod | null, id: string, r: { name: string; hero: string; cover: string | null }, made: { kind: ModKind; label: string; count: number; folder: string; about: string; set: Partial<InstalledMod> }): MadeMod {
  const held = holding() && settings.enableNewMods && !old;
  const on = settings.enableNewMods && !held;
  if (old) Object.assign(old, { name: r.name, thumbnail: r.cover ?? old.thumbnail }, made.set);
  else {
    const mod = installed(70 + mods.length, r.name, made.kind, r.hero, {
      id,
      source: { type: "local", originalPath: "" },
      author: null,
      category: null,
      thumbnail: r.cover,
      images: [],
      description: made.about,
      version: null,
      hasVariants: false,
      units: [{ label: made.label, file: `u00_${made.label.replaceAll(" ", "_")}`, chunks: [], enabled: true, size: 600_000, entryCount: made.count, folders: { [made.folder]: made.count } }],
      ...made.set,
    });
    mod.held = held;
    mods = [...mods, mod];
    for (const p of profiles.profiles) p.entries.unshift({ modId: id, enabled: p.id === profiles.active && on });
  }
  emit("library://changed", changed());
  return { id, name: r.name, held, on: activeProfile().entries.some((e) => e.modId === id && e.enabled) };
}
/** The changed skins it asked for. */
const paints: PaintRequest[] = [];
const pictures: { path: string; bytes: number; png: boolean; data: number[] }[] = [];
/** ?notype: too few matches for a player type; ?unranked, ?alone: no rank, no teammates. */
function wrapped(wanted: number | null): WrappedStory {
  if (!player) throw { code: "invalid", message: "no Steam account is connected" };
  const list = params.has("nomatches") ? [] : PLAYED;
  const yearOf = (m: PlayerMatch) => new Date(m.start * 1000).getFullYear();
  const main = list.filter((m) => m.kind !== "streetBrawl");
  // The preview tells the same matches for two years, so the year can be changed.
  const newest = main.length > 0 ? yearOf(main[0]) : new Date().getFullYear();
  const year = wanted ?? newest;
  const months = Array.from({ length: 12 }, () => ({ matches: 0, wins: 0, timeS: 0 }));
  const hours = Array.from({ length: 24 }, () => 0);
  const weekdays = Array.from({ length: 7 }, () => 0);
  main.forEach((m, i) => {
    const t = new Date(m.start * 1000);
    const month = months[t.getMonth()];
    month.matches += 1;
    month.wins += m.won ? 1 : 0;
    month.timeS += m.durationS;
    hours[[21, 22, 23, 20, 22, 19, 22, 13, 0][i % 9]] += 1;
    weekdays[(t.getDay() + 6) % 7] += 1;
  });
  const record = recordOf(main);
  const runOf = (won: boolean) => {
    let best: PlayerMatch[] = [];
    let now: PlayerMatch[] = [];
    for (const m of main) {
      now = m.won === won ? [...now, m] : [];
      if (now.length > best.length) best = now;
    }
    return best.length > 0 ? { length: best.length, from: best[best.length - 1].start, to: best[0].start, days: best.length, heroes: best.map((m) => m.heroId).reverse() } : null;
  };
  const ranked = main.filter((m) => m.kind === "ranked").reverse();
  const points = ranked.map((m, i) => ({ at: m.start, badge: [73, 74, 74, 75, 76, 81, 81, 82, 81, 82, 83, 84, 85, 84, 83, 84][Math.floor((i / ranked.length) * 16)] }));
  const badge = (b: number) => ({ badge: b, name: `${b > 80 ? "Oracle" : "Emissary"} ${b % 10}`, color: "#955138", image: null });
  const few = params.has("notype");
  return {
    player,
    years: main.length > 0 ? [newest, newest - 1] : [],
    complete: year < new Date().getFullYear(),
    year:
      main.length === 0
        ? null
        : {
            year,
            matches: record.matches,
            wins: record.wins,
            ranked: ranked.length,
            kills: record.kills,
            deaths: record.deaths,
            assists: record.assists,
            souls: main.reduce((n, m) => n + m.souls, 0),
            timeS: record.timeS,
            daysPlayed: 97,
            months,
            hours,
            weekdays,
            busiestDay: { at: main[30].start, matches: 6 },
            heroes: record.heroes,
            best: [...main].sort((a, b) => b.kills - b.deaths - (a.kills - a.deaths))[0],
            winRun: runOf(true),
            lossRun: runOf(false),
            rank: params.has("unranked") ? null : { matches: ranked.length, wins: ranked.filter((m) => m.won).length, first: 73, peak: 85, peakAt: points.find((p) => p.badge === 85)?.at ?? 0, last: 84, points },
            brawl: { matches: 18, wins: 9, timeS: 14_000 },
          },
    ranks: params.has("unranked") || main.length === 0 ? null : { first: badge(73), peak: badge(85), last: badge(84) },
    strengths:
      few || main.length === 0
        ? []
        : [
            { of: "souls", value: 1402, beats: 91.4 },
            { of: "jungle", value: 702, beats: 82.6 },
            { of: "damage", value: 1188, beats: 81.9 },
            { of: "accuracy", value: 0.57, beats: 67.8 },
            { of: "survival", value: 6, beats: 58.2 },
            { of: "objectives", value: 133, beats: 53.9 },
            { of: "headshots", value: 0.14, beats: 35.1 },
          ],
    mainTrait: few || main.length === 0 ? null : "souls",
    medals: { first: 14, second: 11, third: 17, matches: 142 },
    teammates: params.has("alone")
      ? []
      : [
          { accountId: 11, name: "nightowl", avatar: art(641, "Night Owl"), matches: 41, wins: 25 },
          { accountId: 12, name: "Brass Knuckles", avatar: null, matches: 23, wins: 11 },
          { accountId: 13, name: "velvet", avatar: art(642, "Velvet"), matches: 12, wins: 9 },
          { accountId: 14, name: "a very long player name indeed", avatar: null, matches: 5, wins: 2 },
        ],
  };
}

// -- other data --------------------------------------------------------------

/** ?heroart: made-up portraits, cut out like the game's (280 by 380). */
function portrait(i: number): string | null {
  if (!params.has("heroart")) return null;
  const hue = (i * 47) % 360;
  return `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 280 380" width="280" height="380"><path d="M0 380Q10 250 100 232L104 190Q62 160 66 96Q72 24 142 22Q214 24 216 98Q216 160 178 192L182 232Q272 250 280 380Z" fill="hsl(${hue} 45% 34%)"/><path d="M96 110Q98 60 142 56Q186 60 188 112Q184 176 142 186Q100 176 96 110Z" fill="hsl(${hue + 24} 45% 66%)"/></svg>`)}`;
}
const heroList: Hero[] = HEROES.map((name, i) => ({ id: i + 1, name, className: `hero_${name.toLowerCase().replace(/\W+/g, "")}`, icon: null, card: portrait(i), color: ["#c2703d", "#6f9b5e", "#b05aa0", "#ac6133", "#d8542f", "#5e9a57", "#6fb2c9", "#7d5a9e", "#c7a24b"][i % 9], role: null }));

function heroStats(days: number, minBadge: number | null): HeroStat[] {
  const total = days * 90_000 * (minBadge ? 0.2 : 1);
  return heroList
    .map((hero, i) => {
      const share = 0.3 + rand(i + 5 + (minBadge ?? 0)) * 0.6;
      const matches = Math.floor(total * share);
      const winRate = 0.44 + rand(i + 11 + days) * 0.13;
      return { heroId: hero.id, matches, wins: Math.floor(matches * winRate), losses: Math.floor(matches * (1 - winRate)), winRate, pickRate: share, avgKills: 5 + rand(i) * 6, avgDeaths: 4 + rand(i + 2) * 4, avgAssists: 7 + rand(i + 3) * 8, avgNetWorth: 28_000 + rand(i + 4) * 14_000 };
    })
    .sort((a, b) => b.winRate - a.winRate);
}

const patches: Patch[] = [
  { title: "Gameplay update (preview data)", date: new Date(Date.now() - 2 * DAY * 1000).toUTCString(), link: "https://forums.playdeadlock.com/", excerpt: "These patch notes are placeholders shown in the browser preview. In the desktop app the real notes are loaded from the community Deadlock API." },
  { title: "Hero balance changes (preview data)", date: new Date(Date.now() - 9 * DAY * 1000).toUTCString(), link: "https://forums.playdeadlock.com/", excerpt: "Placeholder: adjusted several heroes and items." },
  { title: "Map and performance update (preview data)", date: new Date(Date.now() - 20 * DAY * 1000).toUTCString(), link: "https://forums.playdeadlock.com/", excerpt: "Placeholder: map changes, bug fixes and performance work." },
];

let autoexec: Autoexec = {
  path: "D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\citadel\\cfg\\autoexec.cfg",
  exists: true,
  // ?automap: a command that loads a map at every start.
  userContent: `// my settings\nfps_max 240\nbind "F5" "toggleconsole"${params.has("automap") ? "\nmap dl_practice" : ""}`,
  blocks: [],
};

const deadworksOwn: ServerFile = { kind: "interface", name: "interface", size: null, state: "missing", offered: true };
/** Where the card of one of them lies: whoever has this address has the server. */
const SECRET_PAGE = "https://gist.github.com/some-one/0123456789abcdef0123456789abcdef";
/** What some of the servers below say they need, by the address they are asked at. */
const serverNeeds: Record<string, ServerNeeds> = {
  "203.0.113.22:27015": {
    files: [
      { kind: "map", name: "dl_jump_school", size: 48_300_000, state: "missing", offered: true },
      { kind: "map", name: "dl_rooftops", size: 310_000_000, state: "yours", offered: true },
      { kind: "addon", name: "jump_signs", size: 3_100_000, state: "older", offered: true },
      { ...deadworksOwn },
    ],
    host: "files.jumpschool.example",
    incomplete: false,
    loaded: false,
    leftOut: [],
  },
  "203.0.113.24:27015": { files: [{ ...deadworksOwn }], host: null, incomplete: false, loaded: false, leftOut: [] },
  "203.0.113.27:27015": { files: [{ kind: "map", name: "dl_midtown", size: 1_231_000_000, state: "otherGame", offered: true }], host: "dl.example.com", incomplete: false, loaded: false, leftOut: [] },
  "203.0.113.26:27015": { files: [{ kind: "addon", name: "tag_hats", size: 900_000, state: "here", offered: true }], host: "dl.example.com", incomplete: false, loaded: false, leftOut: [] },
  // The mode of this one shows windows of its own; what it needs stands in its card.
  "https://cards.example.com/harbor.json": { files: [{ ...deadworksOwn }], host: null, incomplete: false, loaded: false, leftOut: [] },
  // This one is on a secret page, with a small mod in it.
  [SECRET_PAGE]: { files: [{ ...deadworksOwn, state: "here" }, { kind: "mod", name: "harbor_targets.vpk", size: 4018, state: "missing", offered: true }], host: null, incomplete: false, loaded: false, leftOut: [] },
};
/** The cards of servers, by address. The checks write another one as a host would. */
const cards: Record<string, ServerCard | string> = {
  "https://cards.example.com/harbor.json": { name: "Harbor defense", address: "[A:1:3481551874:53236]", started: Math.floor(Date.now() / 1000) - 40 * 60, map: "dl_midtown", password: false, mayBeOld: false },
  "https://github.com/some-one/cards/blob/main/arena.json": { name: "Arena with a password", address: "arena.example.com:27016", started: null, map: null, password: true, mayBeOld: true },
  [SECRET_PAGE]: { name: "Harbor at night", address: "[A:1:7:8]", started: Math.floor(Date.now() / 1000) - 5 * 60, map: "dl_midtown", password: false, mayBeOld: false },
  "https://cards.example.com/closed.json": { name: "Weekend server", address: null, started: null, map: null, password: false, mayBeOld: false },
  "https://cards.example.com/newer.json": "This server card is for a newer DCMM than yours. Update DCMM, then try again.",
  "https://cards.example.com/broken.json": "The file at this address is not a server card: it cannot be read (EOF while parsing an object at line 3 column 0).",
  "https://cards.example.com/large.json": "The file at this address is far too large for a server card.",
};
function readCard(address: string): ServerCard {
  const card = cards[address] ?? "There is no server card at this address (any more). Ask whoever runs the server for the right one.";
  if (typeof card === "string") throw { code: "invalid", message: card };
  return structuredClone(card);
}
let serverFetchStopped = false;

const communityServers: CommunityServer[] = [
  { address: "203.0.113.20:27015", askedAt: "203.0.113.20:27016", name: "Lantern Street | Free for all", map: "dl_midtown", players: 14, maxPlayers: 24, bots: 0, country: "DE", addons: false, atHome: false },
  { address: "203.0.113.21:27015", askedAt: "203.0.113.21:27015", name: "Rooftop runners", map: "rooftop_arena", players: 12, maxPlayers: 12, bots: 0, country: "US", addons: false, atHome: false },
  { address: "203.0.113.22:27015", askedAt: "203.0.113.22:27015", name: "Jump school for beginners", map: "dl_jump_school", players: 5, maxPlayers: 31, bots: 0, country: "NL", addons: true, atHome: false },
  { address: "203.0.113.23:27015", askedAt: "203.0.113.23:27015", name: "Friends of Baba", map: "dl_midtown", players: 3, maxPlayers: 16, bots: 5, country: null, addons: false, atHome: false },
  { address: "203.0.113.24:27015", askedAt: "203.0.113.24:27015", name: "Hero wars, new every week", map: "dl_harbor", players: 1, maxPlayers: 16, bots: 9, country: "DE", addons: false, atHome: false },
  { address: "203.0.113.25:27015", askedAt: "203.0.113.25:27015", name: "Quiet corner", map: "dl_midtown", players: 0, maxPlayers: 31, bots: 0, country: null, addons: false, atHome: false },
  { address: "203.0.113.26:27015", askedAt: "203.0.113.26:27015", name: "Tag, you are it", map: "dl_midtown", players: 0, maxPlayers: 32, bots: 1, country: "LT", addons: false, atHome: false },
  { address: "203.0.113.27:27015", askedAt: "203.0.113.27:27015", name: "Tournament practice", map: "dl_midtown", players: 0, maxPlayers: 31, bots: 20, country: null, addons: false, atHome: false },
  // Games people started on their own PC: most of what the real list has.
  ...[
    { ip: "203.0.113.101:27311", players: 1, bots: 9, map: "dl_midtown" },
    { ip: "203.0.113.102:27264", players: 1, bots: 0, map: "dl_midtown" },
    { ip: "203.0.113.103:27790", players: 0, bots: 0, map: "osic_level" },
  ].map(({ ip, ...game }) => ({ address: ip, askedAt: ip, name: "Deadlock", maxPlayers: 16, country: null, addons: false, atHome: true, ...game })),
];

let backups: Backups = {
  snapshots: [{ id: "2026-12-10_19-02-11_before-tournament", label: "before tournament", createdAt: now() - 4 * DAY, profile: "Default", files: ["pak01_dir.vpk", "pak02_dir.vpk", "pak03_dir.vpk", ".dcmm-deploy.json"], size: 61_000_000, auto: false }],
  modBackups: [{ id: "gb-5002-9002/2026-12-01_08-15-00", modId: mods[1].id, name: "Noir Detective Haze", version: "1.0", fileName: "noir_haze_v1_a1b2c.zip", createdAt: now() - 13 * DAY, size: 29_000_000, installed: true }],
};

/** The small stores the app lets the interface keep (STORES in commands/app.rs). Any other name is refused there, so it is refused here too. */
const STORES = ["themes", "crosshairs", "servers", "ui", "favorites", "counts", "nsfw-choices", "shortcuts", "player-pages"];
function storeNamed(name: string): string {
  if (!STORES.includes(name)) throw { code: "invalid", message: `unknown store: ${name}` };
  return name;
}

/** `?unread=favorites,servers`: these cannot be read the first time. `?slowstore`: every list takes its time. */
const unreadable = new Set((params.get("unread") ?? "").split(",").filter(Boolean));
const unread = new Set<string>();

const stores = new Map<string, unknown>([
  ["servers", [
    { id: "srv-1", name: "Friday Night Customs", address: "203.0.113.10:27015" },
    { id: "srv-2", name: "Practice Range EU", address: "play.example.org:27016" },
    { id: "srv-3", name: "Old test server", address: "198.51.100.7:27015" },
    { id: "srv-4", name: "Blue lane with friends", address: "[A:1:3481551874:53236]" },
    { id: "srv-5", name: "Harbor defense", address: "[A:1:3481551874:53230]", askedAt: "https://cards.example.com/harbor.json", seenAt: Math.floor(Date.now() / 1000) - 26 * 3600 },
  ]],
]);

/** The real codes are made by the app; here only their beginning is alike. */
const crosshairCode = (c: Crosshair) => `DL.${btoa(JSON.stringify(c)).replace(/\+/g, ".").replace(/\//g, "_")}`;

function parseCrosshair(code: string): Crosshair {
  const own = /DL\.([\w.=]+)/.exec(code);
  if (own) {
    try {
      return JSON.parse(atob(own[1].replace(/\./g, "+").replace(/_/g, "/"))) as Crosshair;
    } catch {
      throw { code: "invalid", message: "That code of the game is not whole. Copy it again, from DL. to its end." };
    }
  }
  const names: Record<string, keyof Crosshair> = {
    color_r: "red", color_g: "green", color_b: "blue", pip_gap: "gap", pip_width: "width", pip_height: "height", pip_opacity: "pipOpacity",
    pip_outline_border: "pipOutline", dot_size: "dotSize", dot_opacity: "dotOpacity", dot_outline_opacity: "dotOutlineOpacity",
  };
  const c: Crosshair = { ...GAME_DEFAULT, themed: false };
  let known = 0;
  for (const part of code.split(/[;\n]/)) {
    const [name, raw] = part.trim().split(/\s+/);
    const key = names[(name ?? "").toLowerCase().replace("citadel_crosshair_", "")];
    if (!key || raw === undefined) continue;
    Object.assign(c, { [key]: Number(raw) });
    known += 1;
  }
  if (known === 0) throw { code: "invalid", message: "That is no crosshair code. The game's own begin with DL., older ones are citadel_crosshair_ commands." };
  return c;
}

/** The game's reticle settings. ?reticle=first: Deadlock has not run yet,
 *  old: an older DCMM's crosshair is in autoexec.cfg. */
const crosshairGame = {
  before: { ...GAME_DEFAULT, green: 180 } as Crosshair,
  now: { ...GAME_DEFAULT, green: 180 } as Crosshair,
  wanted: null as Crosshair | null,
  waiting: false,
  old: params.get("reticle") === "old",
};
function crosshairView(): CrosshairView {
  const g = crosshairGame;
  const file = params.get("reticle") !== "first";
  if (g.waiting && !gameRunning && file) {
    g.now = g.wanted ?? g.before;
    g.waiting = false;
  }
  return {
    file,
    wanted: g.wanted,
    waiting: g.waiting || (!file && !!g.wanted),
    changed: !!g.wanted && !g.waiting && file && JSON.stringify(g.now) !== JSON.stringify(g.wanted),
    game: file ? g.now : null,
    heroes: params.has("reticle") ? ["Abrams", "Haze"] : [],
    old: g.old ? { ...GAME_DEFAULT, gap: 9, themed: false } : null,
    problem: null,
  };
}
function chooseCrosshair(wanted: Crosshair | null): CrosshairView {
  crosshairGame.wanted = wanted;
  crosshairGame.waiting = true;
  crosshairGame.old = false;
  return crosshairView();
}

const SAMPLE_FILES: [string, number][] = [
  ["materials/models/heroes_staging/hero/body_color.vtex_c", 4_194_432],
  ["materials/models/heroes_staging/hero/body_normal.vtex_c", 2_796_288],
  ["materials/models/heroes_staging/hero/body.vmat_c", 3_211],
  ["models/heroes_staging/hero/hero.vmdl_c", 1_820_433],
  ["models/heroes_staging/hero/hero_lod1.vmesh_c", 611_024],
  ["panorama/images/heroes/hero_card.png", 88_211],
];

function need(id: string): InstalledMod {
  const mod = mods.find((m) => m.id === id);
  if (!mod) throw { code: "mod_not_found", message: `that mod is not in the library any more (${id})` };
  return mod;
}

const delay = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/** Comparisons: one at a time; starting another or cancelling stops the first. */
let compareGeneration = 0;
const findings = new Map<string, { verdict: Verdict; file: RemoteFile }>();

// The dispatcher is deliberately loose; each handler declares what it reads.
// biome-ignore lint/suspicious/noExplicitAny: mock dispatch table
type Args = any;

/** The preview runs as the version in package.json. */
const VERSION = __DCMM_VERSION__;
/** The next one: 0.21.0 after 0.20.0. */
const NEXT_VERSION = VERSION.replace(/^(\d+)\.(\d+).*$/, (_, major, minor) => `${major}.${Number(minor) + 1}.0`);
/** The version that came out so many before this one. */
const versionBefore = (steps: number): string => RELEASES[RELEASES.findIndex((r) => r.version === VERSION) + steps]?.version ?? VERSION;

// DCMM's own updates: the preview pretends to be an installed copy. With
// ?appupdate in the address a newer version is "found" on the first check;
// ?updated makes this start the first after an update from the version before
// (or from the one given: ?updated=0.18.0). The newest Stable version is two
// versions back, or the one given: ?stable=0.98.0; ?stable=none: nothing is.
const stableVersion = (): string | null => {
  const given = params.get("stable");
  return given === "none" ? null : given || versionBefore(2);
};
const appUpdate: AppUpdateStatus = {
  current: VERSION,
  channel: "experimental",
  canInstall: true,
  cannotInstallReason: null,
  phase: "idle",
  version: null,
  notes: null,
  error: null,
  checkedAt: null,
  updatedFrom: params.has("updated") ? params.get("updated") || versionBefore(1) : null,
  startProblem: null,
};

/** The VPKs of a mod from a site whose author offers parts; the chosen ones are on. */
function useVpks(mod: InstalledMod, vpks: [string, string][]) {
  const fileOf = new Map(mod.files.map((f) => [f.key, f.remote?.id]));
  mod.units = mod.units.map((u) => ({ ...u, enabled: vpks.some(([file, path]) => file === fileOf.get(u.part ?? "") && path === u.label) }));
}

const commonsMade = commonsMock({ params, now, delay });
const sitesMade = siteMock({
  params,
  now,
  delay,
  emit,
  art,
  queue: (request) => (request ? (commands.download_mod({ request }) as DownloadItem[]) : downloads),
  held: (key, listing) => {
    const mod = mods.find((m) => m.source.type === "site" && m.source.site === key && m.source.listing === listing);
    return mod ? { id: mod.id, files: mod.files.flatMap((f) => (f.remote ? [{ remote: f.remote.id, revision: f.remote.revision, key: f.key }] : [])) } : null;
  },
  useVpks: (id, vpks) => {
    const mod = mods.find((m) => m.id === id);
    if (!mod) return;
    useVpks(mod, vpks);
    emit("library://changed", library());
  },
});

const commands: Record<string, (args: Args) => unknown> = {
  app_update_status: (): AppUpdateStatus => ({ ...appUpdate }),
  app_update_check: async (): Promise<AppUpdateStatus> => {
    Object.assign(appUpdate, { phase: "checking", error: null }, appUpdate.channel === settings.updateChannel ? {} : { version: null, notes: null, channel: settings.updateChannel });
    emit("app-update", { ...appUpdate });
    await delay(300);
    if (appUpdate.channel === "stable") {
      Object.assign(appUpdate, { phase: "upToDate", version: stableVersion(), notes: null, checkedAt: Math.floor(Date.now() / 1000) });
    } else if (params.has("appupdate")) {
      const found = { version: NEXT_VERSION, notes: "Faster start-up and a fix for long mod names.", checkedAt: Math.floor(Date.now() / 1000) };
      if (settings.autoUpdateApp) {
        Object.assign(appUpdate, found, { phase: "downloading" });
        emit("app-update", { ...appUpdate });
        await delay(300);
        Object.assign(appUpdate, { phase: "ready" });
      } else {
        Object.assign(appUpdate, found, { phase: "available" });
      }
    } else {
      Object.assign(appUpdate, { phase: "upToDate", version: appUpdate.current, checkedAt: Math.floor(Date.now() / 1000) });
    }
    emit("app-update", { ...appUpdate });
    return { ...appUpdate };
  },
  app_update_install_now: () => {
    if (appUpdate.phase !== "ready") throw { code: "update", message: "No downloaded update is waiting." };
    emit("app://toast", { level: "info", message: "The preview cannot restart; the desktop app would close and install now." });
  },
  bootstrap: (): Bootstrap => ({ version: VERSION, platform: "browser preview", dataDir: "C:\\Users\\you\\AppData\\Roaming\\com.dcmm.modmanager", logDir: "C:\\Users\\you\\AppData\\Local\\com.dcmm.modmanager\\logs", rarSupported: true, settings, game, library: library(), heroNames: HEROES, damaged, elevated: params.has("administrator") }),
  save_settings: (a: { settings: Settings }) => {
    const steam = a.settings.steamPath?.trim() || null;
    // Like the real check: a Steam folder has a steamapps folder (here: its name says Steam).
    if (steam && !/steam/i.test(steam)) throw { code: "invalid", message: `${steam} is not a Steam folder: it has no steamapps folder. Choose the folder Steam is installed in.` };
    const channelBefore = settings.updateChannel;
    const vanillaBefore = settings.vanillaFromSteam;
    settings = { ...a.settings, steamPath: steam, launch: withSwitches(a.settings.launch), zoom: Math.min(160, Math.max(70, Math.round(a.settings.zoom))) };
    // The app zooms its web view; the preview does the same to the page.
    document.documentElement.style.setProperty("zoom", String(settings.zoom / 100));
    Object.assign(game, { steamPath: steam ?? "C:\\Program Files (x86)\\Steam", steamManual: steam !== null });
    if (settings.gamePath) Object.assign(game, { found: true, path: settings.gamePath, manual: true, problem: null });
    if (settings.vanillaFromSteam !== vanillaBefore) setPatched(vanillaBefore);
    setTimeout(() => emit("discord://status", discordStatus()), 60);
    // Another channel is looked at right away.
    if (settings.updateChannel !== channelBefore) setTimeout(() => void commands.app_update_check!({}), 50);
    return { settings, game, library: library() };
  },
  ui_ready: () => clickedLinks.splice(0),
  take_links: () => clickedLinks.splice(0),
  open_folder: () => null,
  open_external: (a: { url: string }) => {
    openedLinks.push(a.url);
    window.open(a.url, "_blank", "noopener");
  },
  read_log: () => `[2026-12-14][10:02:11][INFO][dcmm] DCMM 0.1.0 starting on windows (x86_64)\n[2026-12-14][10:02:11][INFO][dcmm_core::manager] library opened: ${mods.length} mod(s), 2 profile(s)\n[2026-12-14][10:02:12][INFO][dcmm_core::steam] Deadlock detected at D:\\SteamLibrary\\steamapps\\common\\Deadlock\n[2026-12-14][10:02:12][INFO][dcmm] startup complete\n[2026-12-14][10:03:40][INFO][dcmm_core::deploy] deployed 7 unit(s): kept 6, renamed 0, linked 1, copied 0, removed 0\n(browser preview: this is sample text)`,
  store_get: async (a: { name: string }) => {
    const name = storeNamed(a.name);
    if (params.has("slowstore")) await delay(900);
    if (unreadable.delete(name)) {
      unread.add(name);
      throw { code: "io", message: `could not read C:\\Users\\you\\AppData\\Roaming\\com.dcmm.modmanager\\store\\${name}.json: Access is denied. (os error 5)` };
    }
    unread.delete(name);
    if (params.has("damaged") && name === "favorites") emit("store://damaged", { what: "favorites", copy: now() - DAY, lost: 0, kept: "C:\\Users\\you\\AppData\\Roaming\\com.dcmm.modmanager\\store\\favorites.corrupt-1798200000" });
    return stores.get(name) ?? null;
  },
  store_set: (a: { name: string; value: unknown }) => {
    if (unread.has(storeNamed(a.name))) throw { code: "unread", message: "This was not saved: what was there before could not be read, and saving would replace it. Close DCMM, open it again and try once more." };
    stores.set(a.name, a.value);
  },

  game_status: () => game,
  detect_game: () => {
    settings = { ...settings, gamePath: null };
    return { settings, game, library: library() };
  },
  set_mods_enabled: (a: { enabled: boolean }) => {
    setPatched(a.enabled);
    // Switching off and on writes DCMM's lines anew.
    if (!a.enabled) gameinfoBroken = false;
    return structuredClone(game);
  },
  gameinfo_report: () => gameinfoReport(),
  gameinfo_back_up: (): [string, GameInfoReport] => {
    const patched = game.gameinfo?.patched ?? false;
    const newest = gameinfoBackups[0];
    if (!newest || newest.patched !== patched) {
      gameinfoBackups.unshift({ name: "gameinfo_20261219-203000.gi", created: now(), size: patched ? 2012 : 1874, patched });
    }
    return [gameinfoBackups[0].name, gameinfoReport()];
  },
  gameinfo_restore: (a: { name: string }): GameInfoRestored => {
    const backup = gameinfoBackups.find((b) => b.name === a.name);
    if (!backup) throw { code: "invalid", message: `${a.name} is not a gameinfo.gi backup` };
    const patched = game.gameinfo?.patched ?? false;
    if (gameinfoBackups[0]?.patched !== patched) gameinfoBackups.unshift({ name: "gameinfo_20261219-203100.gi", created: now(), size: patched ? 2012 : 1874, patched });
    if (game.gameinfo) Object.assign(game.gameinfo, { patched: backup.patched === true, managed: backup.patched === true });
    gameinfoBroken = false;
    return { game: structuredClone(game), report: gameinfoReport() };
  },
  gameinfo_open: () => {
    revealed.push(`gameinfo:${gameinfoPath}`);
    return null;
  },
  steam_verify: () => {
    openedLinks.push("steam://validate/1422450");
    return null;
  },
  apply_mods: (a?: { force?: boolean }) => {
    if (!a?.force && gameRunning && settings.waitWhileGameRuns) {
      throw { code: "game_running", message: "Deadlock is running and keeps its mod files open, so a change now can fail halfway. Close the game first, or apply anyway." };
    }
    pendingChanges = 0;
    waitingForGame = false;
    return library();
  },
  // Starting the game: the steps arrive one by one, then "Deadlock" opens a
  // few seconds later. With ?gamerunning the game counts as open already.
  launch_game: async (a: { modded: boolean; map: string | null }) => {
    const step = async (id: string, detail: string | null = null) => {
      emit("launch://progress", { step: id, state: "active", detail: null });
      await delay(350);
      emit("launch://progress", { step: id, state: "done", detail });
    };
    emit("launch://progress", { step: "check", state: "active", detail: null });
    await delay(300);
    if (gameRunning) {
      emit("launch://progress", { step: "check", state: "failed", detail: "Deadlock is already running" });
      throw { code: "already_running", message: "Deadlock is already running, so nothing was changed. Close the game first, then launch again." };
    }
    emit("launch://progress", { step: "check", state: "done", detail: null });
    launchCancelled = false;
    // "Cancel" is looked at between the steps, as in the real shell.
    const stopIfCancelled = (next: string) => {
      if (!launchCancelled) return;
      emit("launch://progress", { step: next, state: "failed", detail: "cancelled" });
      throw { code: "cancelled", message: "The launch was cancelled. Steam was not asked to start Deadlock." };
    };
    // ?launchpause: time to press Cancel before the next step.
    if (params.has("launchpause")) await delay(900);
    stopIfCancelled("gameinfo");
    if (params.has("launchfails")) {
      emit("launch://progress", { step: "gameinfo", state: "active", detail: null });
      await delay(300);
      const message = "gameinfo.gi could not be written: access is denied (preview)";
      emit("launch://progress", { step: "gameinfo", state: "failed", detail: message });
      throw { code: "io", message };
    }
    await step("gameinfo");
    if (game.gameinfo) Object.assign(game.gameinfo, { patched: a.modded, managed: a.modded });
    if (a.modded) {
      stopIfCancelled("apply");
      // Like the real shuffle: another skin than the one that is on.
      const picks: string[] = [];
      for (const ids of Object.values(shuffles)) {
        const entries = activeProfile().entries.filter((e) => ids.includes(e.modId));
        const own = ids.includes("own-look") && entries.some((e) => e.enabled);
        const next = own ? null : (entries.find((e) => !e.enabled) ?? entries[0]);
        if (next === undefined) continue;
        for (const e of entries) e.enabled = e === next;
        const mod = mods.find((m) => m.id === (next ?? entries[0]).modId);
        if (mod) picks.push(`${mod.hero}: ${next ? mod.name : "Deadlock's own look"}`);
      }
      const count = activeProfile().entries.filter((e) => e.enabled).length;
      await step("apply", (count === 0 ? "no mods are switched on" : `${count} mod file${count === 1 ? "" : "s"} in place`) + (picks.length > 0 ? `; shuffled ${picks.join(", ")}` : ""));
      pendingChanges = 0;
    }
    stopIfCancelled("steam");
    await step("steam");
    launchedMaps.push(a.map);
    openedMap = a.map ? { name: a.map, readyAt: Date.now() + 4000 } : null;
    // The pretend game needs a moment to open, or never does with ?launchslow.
    steam = { at: 0, since: Date.now(), asked: 0 };
    if (!params.has("launchslow") && !params.has("steamsteps")) window.setTimeout(() => (gameRunning = true), 2500);
    return { game, library: library() };
  },
  game_running: () => gameRunning,
  // With ?steamsteps Steam updates the game first and installs something then.
  // A step ends only after it was asked for a few times, so that a slow window
  // has shown each of them.
  launch_step: (): SteamStep | null => {
    if (!params.has("steamsteps")) return null;
    const [, ms] = STEAM_STEPS[steam.at];
    if (++steam.asked > 5 && Date.now() - steam.since >= ms && steam.at < STEAM_STEPS.length - 1) {
      steam = { at: steam.at + 1, since: Date.now(), asked: 0 };
      if (steam.at === STEAM_STEPS.length - 1) window.setTimeout(() => (gameRunning = true), 700);
    }
    return STEAM_STEPS[steam.at][0];
  },
  apply_after_update: () => {
    pendingChanges = 0;
    return library();
  },
  map_server: () => {
    if (!openedMap) throw { code: "invalid", message: "Deadlock was not started with a map." };
    return Date.now() >= openedMap.readyAt && !params.has("mapquiet") ? "connect [A:1:3695290372:49365]" : null;
  },
  game_update: () => gameUpdate,
  game_update_seen: () => {
    gameUpdate = { state: "none", percent: null, updated: false };
  },
  search_state: () => searchView(),
  search_start: (a: { ids: string[] }) => {
    const on = activeProfile().entries.filter((e) => e.enabled && a.ids.includes(e.modId));
    search = { mods: on.map((e) => ({ id: e.modId, name: mods.find((m) => m.id === e.modId)?.name ?? "", files: "" })), answers: [] };
    return searchRound();
  },
  search_answer: (a: { broken: boolean }) => {
    if (!search) throw { code: "invalid", message: "No search is going on." };
    const round = searchView();
    const asSetUp = search.mods.every((m) => activeProfile().entries.find((e) => e.modId === m.id)?.enabled === round?.on.includes(m.id));
    if (asSetUp) search.answers.push(a.broken);
    return { ...searchRound(), again: !asSetUp };
  },
  search_undo: () => {
    search?.answers.pop();
    return searchRound();
  },
  search_end: (a: { keepOff: boolean }) => {
    const off = a.keepOff ? (searchView()?.culprits ?? []).map((m) => m.id) : [];
    for (const m of search?.mods ?? []) switchMod(m.id, !off.includes(m.id));
    search = null;
    return { search: null, library: library(), again: false };
  },
  crash_report: () => crash,
  crash_answer: (a: { closedIt: boolean }) => {
    crash = null;
    crashAnswers.push(a.closedIt);
  },
  crash_show: () => {
    revealed.push("crash report");
  },
  open_steam_downloads: () => {
    openedLinks.push("steam://open/downloads");
  },
  cancel_launch: () => {
    launchCancelled = true;
  },
  stop_game: () => {
    if (!gameRunning) throw { code: "not_running", message: "Deadlock is not running." };
    gameRunning = false;
    window.setTimeout(releaseHeld, 600);
    window.setTimeout(lookAgain, 150);
    return 1;
  },
  set_mods_enabled_many: (a: { ids: string[]; enabled: boolean }) => {
    a.ids.forEach(need);
    for (const entry of activeProfile().entries) {
      if (a.ids.includes(entry.modId)) entry.enabled = a.enabled;
    }
    for (const mod of mods) if (a.ids.includes(mod.id)) mod.held = false;
    return changed();
  },
  remove_mods: (a: { ids: string[] }) => {
    a.ids.forEach(need);
    // ?inuse=Noir: another program has a file of this mod open. Those before it are gone.
    const held = mods.find((m) => a.ids.includes(m.id) && params.has("inuse") && m.name.includes(params.get("inuse") ?? ""));
    const gone = held ? a.ids.slice(0, a.ids.indexOf(held.id)) : a.ids;
    mods = mods.filter((m) => !gone.includes(m.id));
    for (const p of profiles.profiles) p.entries = p.entries.filter((e) => !gone.includes(e.modId));
    const after = changed();
    if (held) throw { code: "invalid", message: `Windows does not let DCMM change C:\\DCMM\\mods\\${held.id}: a program has a file in it open. Close Deadlock, and folders of DCMM you have open, then try again.` };
    return after;
  },

  player_get: () => player,
  player_accounts: () => (params.has("noaccounts") ? [] : PC_ACCOUNTS),
  player_search: async (a: { query: string }) => {
    await delay(200);
    const text = a.query.toLowerCase();
    return PLAYERS.filter((p) => p.name.includes(text) || String(p.accountId) === text);
  },
  // Steam's page is "open" for a moment; Cancel ends it, as in the real app.
  player_sign_in: () =>
    new Promise((resolve, reject) => {
      const done = window.setTimeout(() => {
        endSignIn = null;
        player = { accountId: 1234567, name: "Preview Player", avatar: art(640, "Preview Player"), connectedBy: "signIn", connectedAt: now() };
        resolve(player);
      }, 1500);
      endSignIn = () => {
        window.clearTimeout(done);
        endSignIn = null;
        reject({ code: "cancelled", message: "The sign-in was cancelled." });
      };
    }),
  player_sign_in_cancel: () => endSignIn?.(),
  player_connect: (a: { accountId: number; name: string | null; fromThisPc: boolean }) => {
    const known = PLAYERS.find((p) => p.accountId === a.accountId);
    player = { accountId: a.accountId, name: a.name ?? "Steam account", avatar: known?.avatar ?? null, connectedBy: a.fromThisPc ? "thisPc" : "search", connectedAt: now() };
    return player;
  },
  player_disconnect: () => {
    player = null;
  },
  player_wrapped: async (a: { year: number | null }) => {
    await delay(200);
    return wrapped(a.year);
  },
  save_picture: (a: { path: string; data: number[] }) => {
    pictures.push({ path: a.path, bytes: a.data.length, png: a.data.slice(1, 4).map((b) => String.fromCharCode(b)).join("") === "PNG", data: a.data });
    return a.path;
  },
  player_overview: async (a: { which: Which }) => {
    await delay(150);
    return playerOverview(a.which);
  },
  // Two made-up seasons: one that is over, and one that began 40 days ago.
  player_seasons: async (): Promise<RankedSeason[]> => {
    await delay(100);
    return [
      { id: "season_2", name: "Beta Season 2", since: now() - 40 * DAY, until: now() + 80 * DAY },
      { id: "season_1", name: "Beta Season 1", since: now() - 100 * DAY, until: now() - 40 * DAY },
    ];
  },
  // ?statsfail: the numbers of the player page's tabs cannot be loaded, until ?statsfail is switched off again.
  player_heroes: async (a: { which: Which }) => {
    await delay(150);
    lastWhich = a.which;
    if (statsFail) throw { code: "network", message: "Could not connect to api.deadlock-api.com. Check your internet connection." };
    return [...new Set(playedAs(a.which).map((m) => m.heroId))].map((heroId): HeroNumbers => {
      const matches = playedAs(a.which, heroId).length;
      const r = (n: number) => rand(heroId * 17 + n);
      return { heroId, matches, damagePerMin: 500 + r(1) * 700, objectiveDamagePerMin: 60 + r(2) * 200, accuracy: 0.4 + r(3) * 0.25, headshots: 0.05 + r(4) * 0.2, mvp: Math.floor(matches * 0.12), rated: matches };
    });
  },
  player_items: async (a: { which: Which; hero: number | null }) => {
    await delay(150);
    if (statsFail) throw { code: "network", message: "Could not connect to api.deadlock-api.com. Check your internet connection." };
    return playerItems(a.which, a.hero);
  },
  player_people: async (a: { which: Which; friends: boolean }) => {
    await delay(150);
    if (statsFail) throw { code: "network", message: "Could not connect to api.deadlock-api.com. Check your internet connection." };
    return playerPeople(a.which, a.friends);
  },
  // ?nomatch: the API has no record of any match; ?matchfail: it does not answer the first time.
  match_details: async (a: { id: number }) => {
    await delay(200);
    matchQueries.push(a.id);
    if (params.has("nomatch")) throw { code: "not_found", message: "api.deadlock-api.com could not find that item (HTTP 404)." };
    if (params.has("matchfail") && matchQueries.length === 1) throw { code: "network", message: "Could not connect to api.deadlock-api.com. Check your internet connection." };
    return matchView(a.id);
  },
  get_library: () => library(),
  set_mod_enabled: (a: { id: string; enabled: boolean }) => {
    need(a.id).held = false;
    const entry = activeProfile().entries.find((e) => e.modId === a.id);
    if (entry) entry.enabled = a.enabled;
    return changed();
  },
  mod_fonts: (a: { id: string }) => modFonts(need(a.id)),
  mod_font_bytes: async () => (await fetch(sampleFont)).arrayBuffer(),
  set_mod_fonts: (a: { id: string; on: boolean }) => {
    need(a.id).fontsOff = !a.on;
    return changed();
  },
  set_all_enabled: (a: { enabled: boolean }) => {
    for (const entry of activeProfile().entries) entry.enabled = a.enabled;
    return changed();
  },
  set_unit_enabled: (a: { id: string; unit: number; enabled: boolean }) => {
    const mod = need(a.id);
    if (!a.enabled && mod.units.every((u, i) => i === a.unit || !u.enabled)) {
      throw { code: "invalid", message: "at least one file must stay selected; disable the mod instead" };
    }
    mod.units[a.unit].enabled = a.enabled;
    return changed();
  },
  move_unit: (a: { id: string; from: number; to: number }) => {
    const mod = need(a.id);
    if (a.from >= mod.units.length || a.to >= mod.units.length) throw { code: "invalid", message: "there is no such file" };
    const [unit] = mod.units.splice(a.from, 1);
    mod.units.splice(a.to, 0, unit);
    return changed();
  },
  reorder_mods: (a: { order: string[] }) => {
    const profile = activeProfile();
    const byId = new Map(profile.entries.map((e) => [e.modId, e]));
    profile.entries = [...a.order.flatMap((id) => (byId.has(id) ? [byId.get(id)!] : [])), ...profile.entries.filter((e) => !a.order.includes(e.modId))];
    return changed();
  },
  remove_mod: (a: { id: string }) => {
    need(a.id);
    mods = mods.filter((m) => m.id !== a.id);
    for (const p of profiles.profiles) p.entries = p.entries.filter((e) => e.modId !== a.id);
    return changed();
  },
  remove_all_mods: () => {
    mods = [];
    for (const p of profiles.profiles) p.entries = [];
    return changed();
  },
  patch_mod: (a: { id: string; patch: { name?: string; hero?: string; notes?: string } }) => {
    const mod = need(a.id);
    if (a.patch.name !== undefined) mod.name = a.patch.name.trim();
    if (a.patch.hero !== undefined) mod.hero = a.patch.hero || null;
    if (a.patch.notes !== undefined) mod.notes = a.patch.notes.trim() || null;
    return library();
  },
  share_profile: (a: { id: string }) => {
    const profile = profiles.profiles.find((p) => p.id === a.id) ?? activeProfile();
    const on = profile.entries.filter((e) => e.enabled).map((e) => mods.find((m) => m.id === e.modId)).filter((m): m is InstalledMod => !!m);
    const online = on.filter((m) => m.source.type === "gameBanana");
    if (online.length === 0) throw { code: "invalid", message: "no mod is on in this profile, so there is nothing to share" };
    return { name: profile.name, code: `DCMM1.${btoa(JSON.stringify({ n: profile.name, m: online.map((m) => m.id) })).replace(/=+$/, "")}`, mods: online.length, leftOut: on.length - online.length };
  },
  share_save: (a: { id: string; folder: string }) => `${a.folder}\\${(profiles.profiles.find((p) => p.id === a.id) ?? activeProfile()).name}.dcmm-profile.json`,
  // A shared profile in the preview: one mod of the library, two to download, one of them with two files.
  share_open: (a: { text: string | null; path: string | null }) => {
    const given = (a.text ?? a.path ?? "").trim();
    if (!given.startsWith("DCMM1.") && !given.endsWith(".json")) throw { code: "invalid", message: "this is not a profile code: one starts with DCMM1." };
    const have = mods.find((m) => m.source.type === "gameBanana");
    const shared: SharedMod[] = [
      { model: "Mod", item: 5010, files: [50101], name: "Gilded Oracle Paradox", installed: false },
      { model: "Mod", item: have && have.source.type === "gameBanana" ? have.source.itemId : 1, files: [], name: have?.name ?? "Mod", installed: true },
      { model: "Mod", item: 5011, files: [1, 2], name: "Compact Kill Feed", installed: false },
    ];
    return { preview: { name: "Friday night", about: "What we play with", mods: shared }, text: JSON.stringify(shared) };
  },
  share_import: (a: { text: string; name: string }) => {
    const shared = JSON.parse(a.text) as SharedMod[];
    const profile: Profile = { id: `profile-${Date.now().toString(36)}`, name: a.name || "Friday night", createdAt: now(), description: "What we play with", entries: activeProfile().entries.map((e) => ({ ...e, enabled: false })) };
    const have = mods.find((m) => m.source.type === "gameBanana");
    for (const e of profile.entries) if (e.modId === have?.id) e.enabled = true;
    profiles.profiles.push(profile);
    profiles.active = profile.id;
    return { imported: { profileId: profile.id, profileName: profile.name, missing: shared.filter((m) => !m.installed) }, library: changed() };
  },
  shuffle_get: () => ({ heroes: shuffles }),
  shuffle_set: (a: { hero: string; mods: string[] }) => {
    const key = a.hero.toLowerCase().replace(/[^a-z0-9]/g, "");
    const { [key]: _before, ...rest } = shuffles;
    shuffles = a.mods.length >= 2 ? { ...rest, [key]: a.mods } : rest;
    return { heroes: shuffles };
  },
  shuffle_all: (a: { on: boolean; ownLook: boolean }) => {
    const byHero = new Map<string, string[]>();
    for (const m of a.on ? mods : []) {
      if (!m.hero || (m.kind !== "skin" && !m.category?.toLowerCase().includes("skin"))) continue;
      const key = m.hero.toLowerCase().replace(/[^a-z0-9]/g, "");
      byHero.set(key, [...(byHero.get(key) ?? []), m.id]);
    }
    shuffles = Object.fromEntries([...byHero].map(([key, ids]) => [key, a.ownLook ? [...ids, "own-look"] : ids]).filter(([, ids]) => ids.length >= 2));
    return { heroes: shuffles };
  },
  // Two skins of a hero clash in 27 files here; ?skinparts: the second one is a
  // weapon that changes files of its own; ?skininside: everything the first
  // one changes is in the second as well.
  skin_overlaps: async (a: { id: string }): Promise<SkinOverlap[]> => {
    await delay(60);
    const mod = need(a.id);
    const entries = activeProfile().entries;
    const others = entries.filter((e) => e.enabled && e.modId !== mod.id).map((e) => need(e.modId)).filter((m) => m.kind === "skin" && m.hero === mod.hero && !!mod.hero);
    const at = (id: string) => entries.findIndex((e) => e.modId === id);
    const code = (mod.hero ?? "").toLowerCase();
    return others.map((other) => {
      const above = at(other.id) < at(mod.id);
      if (params.has("skinparts")) return { modId: other.id, files: 0, examples: [], models: [], own: 4, theirs: 66, above };
      return { modId: other.id, files: 27, examples: [`models/heroes_staging/${code}/${code}.vmdl_c`, ...Array.from({ length: 7 }, (_, i) => `materials/models/heroes_staging/${code}/${code}_part_${i + 1}.vmat_c`)], models: [code], own: 12, theirs: params.has("skininside") ? 0 : 39, above };
    });
  },
  add_skin: (a: { id: string; onTop: boolean | null }) => {
    const mod = need(a.id);
    const entries = activeProfile().entries;
    const beside = entries.filter((e) => e.enabled && e.modId !== mod.id && need(e.modId).kind === "skin" && need(e.modId).hero === mod.hero);
    const mine = entries.find((e) => e.modId === mod.id)!;
    mine.enabled = true;
    mod.held = false;
    if (a.onTop !== null && beside.length > 0) {
      entries.splice(entries.indexOf(mine), 1);
      const places = beside.map((e) => entries.indexOf(e));
      entries.splice(a.onTop ? Math.min(...places) : Math.max(...places) + 1, 0, mine);
    }
    return changed();
  },
  select_hero_skin: (a: { hero: string; modId: string | null }) => {
    for (const entry of activeProfile().entries) {
      const mod = mods.find((m) => m.id === entry.modId);
      if (mod?.kind === "skin" && mod.hero?.toLowerCase() === a.hero.toLowerCase()) entry.enabled = mod.id === a.modId;
    }
    return changed();
  },
  // ?mapunnamed: no map file is found in the preview's map mod; ?maptwo: it has two.
  // ?nomodel: nothing to see in 3D; ?manymodels: a second, repainted model;
  // ?previewfail: a model that cannot be read; ?previewmissing: a file is missing;
  // ?onepiece: a model without parts that can be hidden; ?onlyeffects: the mod changes nothing but effects.
  preview_models: async (a: { id: string }): Promise<PreviewModel[]> => {
    await delay(80);
    const mod = need(a.id);
    // The VPKs of a skin changed with DCMM belong together and count as one.
    const units = mod.recolored ? [0] : mod.units.flatMap((u, i) => ((u.folders.models ?? 0) > 0 ? [i] : []));
    if (units.length === 0 || params.has("nomodel") || mod.name === "Empty Props") return [];
    const effectsOnly = params.has("onlyeffects");
    const model = (name: string, own: boolean, inGame: boolean, of: number[]): PreviewModel => ({ path: `models/heroes_staging/${name}/${name}.vmdl`, name, units: of, own: own && !effectsOnly, inGame, hero: true, size: 4_000_000, effectsOnly });
    const main = model((mod.hero ?? "statue").toLowerCase(), true, mod.hero !== null, units);
    return params.has("manymodels") ? [main, model("lamp", false, true, [units[0]!])] : [main];
  },
  preview_hero: async (a: { hero: string }): Promise<PreviewModel[]> => {
    await delay(80);
    const name = heroKey(a.hero);
    return [{ path: `models/heroes_staging/${name}/${name}.vmdl`, name, units: [], own: false, inGame: true, hero: true, size: 0, effectsOnly: false }];
  },
  // ?sharedtexture: the gun wears a texture whose colors cannot be changed.
  preview_scene: async (a: { from: PaintFrom; path: string; look: number; with: PreviewWith; plain: boolean }): Promise<ArrayBuffer> => {
    previews.push({ from: a.from, path: a.path, look: a.look, with: a.with, plain: a.plain });
    await delay(150);
    if (params.has("previewfail")) throw { code: "preview", message: "the model has no shape to show" };
    const { mockScene } = await import("./mockScene");
    const mod = a.from.type === "mod" ? need(a.from.id) : null;
    const colors: Record<PreviewWith, [number, number, number]> = { mod: a.from.type === "hero" || (a.from.unit === 0 || mod?.recolored) ? [215, 45, 40] : [45, 180, 70], all: [160, 60, 205], game: [45, 85, 215] };
    // A skin that was changed, as its painted textures and its model are.
    const changed = a.with === "mod" && !a.plain ? mod?.recolored : undefined;
    const body = colors[a.with === "mod" && mod?.recolored && mod.recolored.from === null ? "game" : a.with];
    return mockScene({ name: a.path, body, own: a.with !== "game", look: a.look, choices: !a.path.includes("lamp"), missing: params.has("previewmissing") ? ["materials/lost.vmat_c"] : [], shared: params.has("sharedtexture"), onePiece: params.has("onepiece"), recolor: changed?.recolor, hidden: changed?.hidden, bones: params.has("moving"), cloth: params.has("cloth") });
  },
  covers: () => [...covers].flatMap(([modId, made]) => [...made].map(([mark, picture]) => ({ modId, mark, picture }))),
  cover_save: (a: { modId: string; mark: string; picture: string }) => {
    if (!a.picture.startsWith("data:image/jpeg;base64,")) throw { code: "invalid", message: "this is not a JPEG picture" };
    covers.set(a.modId, (covers.get(a.modId) ?? new Map()).set(a.mark, a.picture));
  },
  preview_moves: async () => {
    await delay(60);
    if (params.has("movesfail")) throw { code: "preview", message: "the skeleton is not there" };
    // ?stiffskins: those of the game, which such a skin only gets by a fix.
    const list = params.has("moving") ? (await import("./mockScene")).mockMoves(params.has("effects")) : [];
    return { list, lent: list.length > 0 && params.has("stiffskins") };
  },
  preview_move: async (a: { clip: string }) => {
    await delay(60);
    return (await import("./mockScene")).mockMotion(a.clip, params.has("cloth"));
  },
  preview_effects: async (a: { clip?: string; effect?: string }) => {
    effectsAsked.push(a.effect ?? a.clip ?? "own");
    await delay(60);
    if (params.has("effectsfail")) throw { code: "preview", message: "the model has no DATA block" };
    const { mockEffects } = await import("./mockScene");
    return mockEffects(!params.has("effects") ? "none" : a.effect ? "chosen" : !a.clip ? "own" : a.clip.includes("ability_") ? "along" : "none");
  },
  preview_choices: async (a: { with: PreviewWith }): Promise<EffectChoices[]> => {
    await delay(60);
    if (params.has("effectsfail")) throw { code: "preview", message: "the game's list of heroes was not found" };
    if (!params.has("effects")) return [];
    const own = a.with === "mod" || undefined;
    return [
      { name: "Sleep Dagger", effects: [{ path: "particles/mock/shield.vpcf_c", name: "Shield", own }, { path: "particles/mock/dagger_cast.vpcf_c", name: "Cast" }] },
      { name: "Weapon", effects: [{ path: "particles/mock/muzzle.vpcf_c", name: "Muzzle flash" }] },
    ];
  },
  hero_pictures: async (a: { hero: string; id: string | null }): Promise<ArrayBuffer> => {
    await delay(80);
    const mod = a.id ? need(a.id) : null;
    const sizes: [PictureKind, number, number][] = [["card", 280, 380], ["hurt", 280, 380], ["gloat", 280, 380], ["small", 128, 128], ["minimap", 50, 50], ["topBar", 120, 200], ["weapon", 600, 300]];
    const parts = sizes.map(([kind, width, height]) => {
      const chosen = mod ? heroPixels.get(`${mod.id} ${kind}`) : undefined;
      // The game's: a head in the hero's orange on nothing, or a gray weapon.
      const pixels = chosen ?? new Uint8Array(width * height * 4);
      if (!chosen) {
        for (let y = 0; y < height; y++) {
          for (let x = 0; x < width; x++) {
            const inside = kind === "weapon" ? Math.abs(y / height - 0.5) < 0.18 : ((x / width - 0.5) / 0.36) ** 2 + ((y / height - 0.46) / 0.4) ** 2 < 1;
            if (inside) pixels.set(kind === "weapon" ? [110, 112, 118, 255] : [215, 130, 43, 255], (y * width + x) * 4);
          }
        }
      }
      return { kind, width, height, own: !!chosen, pixels };
    });
    let at = 0;
    const list = parts.map(({ pixels, ...p }) => ({ ...p, path: `panorama/images/heroes/${heroKey(a.hero)}_${p.kind}_psd.vtex_c`, at: (at += pixels.length) - pixels.length }));
    const json = new TextEncoder().encode(JSON.stringify(list));
    const head = new Uint8Array(Math.ceil(json.length / 4) * 4).fill(32);
    head.set(json);
    const out = new Uint8Array(8 + head.length + at);
    out.set(new TextEncoder().encode("DCMP"));
    new DataView(out.buffer).setUint32(4, head.length, true);
    out.set(head, 8);
    parts.forEach((p, i) => out.set(p.pixels, 8 + head.length + list[i]!.at));
    return out.buffer;
  },
  save_hero_pictures: async (a: { request: PicturesRequest }): Promise<MadeMod> => {
    const r = a.request;
    heroRequests.push(r);
    await delay(150);
    const kept = r.replace ? (need(r.replace).pictures?.kinds ?? []).filter((k) => !r.drop.includes(k)) : [];
    const kinds = [...new Set([...kept, ...r.pictures.map((p) => p.kind)])];
    if (kinds.length === 0) throw { code: "invalid", message: "no picture was chosen" };
    const mod = r.replace ? need(r.replace) : null;
    const id = mod?.id ?? `local-pictures-${mods.length}`;
    for (const p of r.pictures) heroPixels.set(`${id} ${p.kind}`, Uint8Array.from(atob(p.pixels), (c) => c.charCodeAt(0)));
    for (const kind of r.drop) heroPixels.delete(`${id} ${kind}`);
    return addMade(mod, id, r, { kind: "hud", label: "Hero pictures.vpk", count: kinds.length, folder: "panorama", about: `Pictures of ${r.hero} for the game's interface, made with DCMM.`, set: { pictures: { hero: r.hero, kinds } } });
  },
  // A hero with two abilities, a weapon and 300 voice lines; ?nosounds: none are found.
  hero_sounds: async (a: { hero: string; id: string | null }): Promise<HeroSoundList> => {
    await delay(80);
    if (params.has("nosounds")) throw { code: "sounds", message: `no sounds of ${heroKey(a.hero)} were found in the game` };
    const own = a.id ? [...heroSounds].filter(([key]) => key.startsWith(`${a.id} `)).map(([key, s]) => ({ path: key.slice(a.id!.length + 1), seconds: s ? (s.length - 44) / 88200 : 0.5, muted: !s })) : [];
    return { groups: mockSoundGroups(heroKey(a.hero)), own };
  },
  hero_sound: async (a: { hero: string; id: string | null; path: string }): Promise<ArrayBuffer> => {
    await delay(40);
    const mine = a.id ? heroSounds.get(`${a.id} ${a.path}`) : undefined;
    heardSounds.push(`${mine ? "mod" : "game"} ${a.path}`);
    // The game's: a tone, lower for later ones, that repeats when its name says so.
    const take = Number(/_(\d+)\.vsnd_c$/.exec(a.path)?.[1] ?? 1);
    const wav = mine ?? mockWav(1, (i) => Math.sin((i * (500 - take * 60) * Math.PI * 2) / 44100) * 0.25, 22050);
    const out = new Uint8Array(4 + wav.length);
    out.set([a.path.includes("_lp") ? 1 : 0, 1, 0, 0]);
    out.set(wav, 4);
    return out.buffer;
  },
  save_hero_sounds: async (packed: Uint8Array): Promise<MadeMod> => {
    const length = new DataView(packed.buffer).getUint32(4, true);
    if (new TextDecoder().decode(packed.subarray(0, 4)) !== "DCMS") throw { code: "invalid", message: "the sounds did not arrive whole" };
    const r = JSON.parse(new TextDecoder().decode(packed.subarray(8, 8 + length))) as SoundsRequest & { sounds: { files: string[]; own: { channels: number; samples: [number, number]; mp3: [number, number] | null } | null }[] };
    const data = packed.slice(8 + length);
    soundRequests.push({
      ...r,
      sounds: r.sounds.map(({ files, own }) => {
        if (!own) return { files, own };
        const samples = new Int16Array(data.slice(own.samples[0], own.samples[0] + own.samples[1]).buffer);
        return { files, own: { channels: own.channels, count: samples.length / own.channels, peak: samples.reduce((most, v) => Math.max(most, Math.abs(v)), 0), mp3: own.mp3?.[1] ?? null } };
      }),
    });
    await delay(150);
    const mod = r.replace ? need(r.replace) : null;
    const id = mod?.id ?? `local-sounds-${mods.length}`;
    for (const { files, own } of r.sounds) {
      const samples = own ? new Int16Array(data.slice(own.samples[0], own.samples[0] + own.samples[1]).buffer) : null;
      for (const f of files) heroSounds.set(`${id} ${f}`, samples && mockWav(own!.channels, (i) => samples[i]! / 32768, samples.length / own!.channels));
    }
    for (const f of r.drop) heroSounds.delete(`${id} ${f}`);
    const count = [...heroSounds.keys()].filter((k) => k.startsWith(`${id} `)).length;
    if (count === 0) throw { code: "invalid", message: "no sound was chosen" };
    return addMade(mod, id, r, { kind: "sound", label: "Hero sounds.vpk", count, folder: "sounds", about: `Sounds of ${r.hero}, made with DCMM.`, set: { sounds: { hero: r.hero, count } } });
  },
  // A hero with an orange dagger, a gun and one effect of no ability; ?noeffects: none are found.
  hero_effects: async (a: { hero: string }): Promise<EffectGroup[]> => {
    await delay(80);
    if (params.has("noeffects")) throw { code: "effects", message: "the game has no effects that belong to this hero alone" };
    const code = heroKey(a.hero);
    const effect = (name: string, kind: HeroEffect["kind"], ...colors: string[]): HeroEffect => ({
      path: `particles/abilities/${code}/${code}_${name.toLowerCase().replace(/ /g, "_")}.vpcf_c`,
      name,
      kind,
      colors: colors.map((strip) => strip.split(" ").map((c) => (c.endsWith("!") ? { color: c.slice(0, -1), stays: true } : { color: c }))),
    });
    return [
      { id: "ability1", name: "Sleep Dagger", effects: [effect("Impact flash", "effect", "#f9ae75 #c36920 #9c3f10"), effect("Trail", "effect", "#f77e3d #613216 #000000!"), effect("Smoke", "effect", "#8a8a8a")] },
      { id: "ability2", name: "Smoke Bomb", effects: [effect("Ring", "effect", "#2d6fd7", "#ffffff"), effect("Glow", "material", "#3d87ff")] },
      { id: "weapon", name: "Weapon", effects: [effect("Tracer", "effect", "#ffb23e")] },
      { id: "other", name: "Other", effects: [effect("Stalk", "effect", "#fd2100 #d74f26")] },
    ];
  },
  // ?effectsfail: none of the colors is there.
  save_hero_effects: async (a: { request: EffectsRequest }): Promise<MadeMod> => {
    const r = a.request;
    effectRequests.push(r);
    emit("preview://painting", [2, 7]);
    await delay(250);
    if (params.has("effectsfail")) throw { code: "invalid", message: "None of these colors is in the hero's effects, so nothing would change." };
    const mod = r.replace ? need(r.replace) : null;
    const count = 7;
    return addMade(mod, mod?.id ?? `local-effects-${mods.length}`, r, { kind: "other", label: "Effect colors.vpk", count, folder: "particles", about: `The abilities of ${r.hero} in other colors, made with DCMM.`, set: { effects: { hero: r.hero, count, colors: r.colors } } });
  },
  // ?paintfail: no color of the model would change.
  paint_skin: async (a: { request: PaintRequest }): Promise<MadeMod> => {
    const r = a.request;
    paints.push(r);
    for (const done of [0, 1, 2]) {
      emit("preview://painting", [done, 2]);
      await delay(120);
    }
    if (params.has("paintfail")) throw { code: "colors", message: "None of these colors is on this model, so nothing would change." };
    const source = r.from.type === "mod" ? need(r.from.id) : null;
    const held = holding() && settings.enableNewMods && !r.replace;
    const on = settings.enableNewMods && !held;
    const origin = source?.recolored ?? (source ? { from: source.id, fromName: source.name } : { from: null, fromName: r.from.type === "hero" ? r.from.hero : "" });
    const recolored = { from: origin.from, fromName: origin.fromName, model: r.model, recolor: r.recolor, pictures: r.pictures, hidden: r.hidden };
    const colors = !isUnchanged(r.recolor);
    const label = r.hidden.length === 0 ? "Changed colors.vpk" : colors ? "Changed colors and parts.vpk" : "Hidden parts.vpk";
    const labels = ["Changed colors.vpk", "Changed colors and parts.vpk", "Hidden parts.vpk"];
    if (r.replace) {
      const mod = need(r.replace);
      Object.assign(mod, { name: r.name, recolored, units: mod.units.map((u) => (labels.includes(u.label) ? { ...u, label } : u)), thumbnail: r.cover ?? mod.thumbnail, updatedAt: Math.floor(Date.now() / 1000) });
      emit("library://changed", changed());
      return { id: mod.id, name: mod.name, held: false, on: activeProfile().entries.some((e) => e.modId === mod.id && e.enabled) };
    }
    const changes = { label, file: `u00_${label.replace(/ /g, "_")}`, chunks: [], enabled: true, size: 8_000_000, entryCount: 3, folders: { models: 3 } };
    const mod = installed(70 + mods.length, r.name, "skin", source ? source.hero : r.from.type === "hero" ? r.from.hero : null, {
      id: `local-painted-${mods.length}`,
      source: { type: "local", originalPath: "" },
      author: null,
      category: "Skins",
      thumbnail: r.cover,
      images: [],
      description: `"${origin.fromName}" with other colors, made with DCMM.`,
      version: null,
      hasVariants: false,
      units: [changes, ...(source?.units ?? []).filter((u) => u.enabled && !labels.includes(u.label)).map((u) => ({ ...u }))],
      recolored,
    });
    mod.held = held;
    mods = [...mods, mod];
    for (const p of profiles.profiles) {
      const at = source ? p.entries.findIndex((e) => e.modId === source.id) : 0;
      p.entries.splice(Math.max(0, at), 0, { modId: mod.id, enabled: p.id === profiles.active && on });
      if (r.instead && source && p.id === profiles.active) for (const e of p.entries) if (e.modId === source.id) e.enabled = false;
    }
    emit("library://changed", changed());
    return { id: mod.id, name: mod.name, held, on };
  },
  mod_maps: (a: { id: string }): string[] => (need(a.id).kind !== "map" || params.has("mapunnamed") ? [] : params.has("maptwo") ? ["rooftop_arena", "rooftop_night"] : ["rooftop_arena"]),
  mod_files: (a: { id: string }): UnitFiles[] => need(a.id).units.map((u) => ({ label: u.label, enabled: u.enabled, total: SAMPLE_FILES.length, files: SAMPLE_FILES })),
  import_files: async (a: { paths: string[] }) => {
    await delay(500);
    const names = a.paths.map((p) => p.split(/[\\/]/).pop()?.replace(/\.\w+$/, "") ?? "Mod");
    const held = holding();
    for (const name of names) {
      const mod = installed(70 + mods.length, name, "other", null, { source: { type: "local", originalPath: `C:\\Downloads\\${name}.vpk` }, id: `local-${Date.now().toString(36)}-${mods.length}`, author: null, thumbnail: null, images: [], description: null, version: null });
      mod.held = held;
      mods = [...mods, mod];
      for (const p of profiles.profiles) p.entries.unshift({ modId: mod.id, enabled: p.id === profiles.active && !held });
      emit("app://toast", held ? { level: "info", message: `"${name}": ${heldNote()}` } : { level: "success", message: `Installed "${name}"` });
    }
    emit("library://changed", library());
    return { installed: names, errors: [], held };
  },
  preview_local_mod: async (a: { paths: string[] }): Promise<LocalPreview> => {
    await delay(150);
    const base = (p: string) => p.split(/[\\/]/).pop() ?? p;
    if (a.paths.length === 1 && /\.(zip|7z|rar)$/i.test(a.paths[0])) {
      return { archive: a.paths[0], parts: [], name: base(a.paths[0]).replace(/\.\w+$/, ""), kind: null, hero: null, fonts: [] };
    }
    const parts: LocalPart[] = [];
    for (const path of a.paths) {
      if (!/\.vpk$/i.test(path)) {
        // A folder: the preview's has two colors of a Haze skin.
        parts.push(
          { label: "Blue/pak01_dir.vpk", path: `${path}\\Blue\\pak01_dir.vpk`, chunks: 1, size: 31_000_000, kind: "skin", hero: "Haze", entries: 120, problem: null },
          { label: "Red/pak01_dir.vpk", path: `${path}\\Red\\pak01_dir.vpk`, chunks: 0, size: 18_000_000, kind: "skin", hero: "Haze", entries: 96, problem: null },
        );
      } else if (/broken/i.test(path)) {
        parts.push({ label: base(path), path, chunks: 0, size: 900, kind: null, hero: null, entries: null, problem: "this is not a VPK file (its first bytes are not a VPK signature)" });
      } else {
        const hud = /hud/i.test(path);
        parts.push({ label: base(path), path, chunks: 0, size: 6_200_000, kind: hud ? "hud" : "skin", hero: hud ? null : "Haze", entries: 40, problem: null });
      }
    }
    const readable = parts.filter((p) => !p.problem);
    const heroes = new Set(readable.map((p) => p.hero));
    return { archive: null, parts, name: base(a.paths[0]).replace(/(_dir)?\.vpk$/i, ""), kind: readable[0]?.kind ?? null, hero: heroes.size === 1 ? [...heroes][0] : null, fonts: a.paths.filter((p) => /font/i.test(p) && !/\.vpk$/i.test(p)).map((p) => `${p}\\fonts\\gothic-bold.ttf`) };
  },
  add_local_mod: async (a: { request: LocalModRequest }) => {
    await delay(300);
    const r = a.request;
    const held = holding() && settings.enableNewMods;
    const on = settings.enableNewMods && !held;
    const installedNames: string[] = [];
    const errors: string[] = [];
    const add = (name: string, parts: { label: string; path: string }[]) => {
      const units = parts.map((p, i) => ({ label: p.label, file: `u0${i}_${p.label.split("/").pop()}`, chunks: [], enabled: true, size: 9_000_000, entryCount: 40, folders: { models: 10, materials: 30 } }));
      const mod = installed(70 + mods.length, name, "skin", r.hero ?? "Haze", {
        id: `local-${Date.now().toString(36)}-${mods.length}`,
        source: { type: "local", originalPath: r.archive ?? parts[0]?.path ?? "" },
        author: null,
        category: r.category,
        thumbnail: r.thumbnail,
        images: [],
        description: r.description,
        version: null,
        ...(units.length > 0 ? { units, hasVariants: false } : {}),
      });
      mod.held = held;
      mods = [...mods, mod];
      for (const p of profiles.profiles) p.entries.unshift({ modId: mod.id, enabled: p.id === profiles.active && on });
      installedNames.push(name);
      emit("app://toast", held ? { level: "info", message: `"${name}": ${heldNote()}` } : on ? { level: "success", message: `Installed "${name}"` } : { level: "success", message: `Added "${name}" switched off: switch it on in the Mods Library` });
    };
    if (r.archive) add(r.name.trim(), []);
    else if (r.separate) {
      for (const part of r.parts) {
        if (/broken/i.test(part.path)) errors.push(`${part.label} was not added: this is not a VPK file`);
        else add(part.label.replace(/^.*\//, "").replace(/(_dir)?\.vpk$/i, ""), [part]);
      }
    } else add(r.name.trim(), r.parts);
    for (const error of errors) emit("app://toast", { level: "error", message: error });
    emit("library://changed", library());
    return { installed: installedNames, errors, held, release: settings.releaseHeldMods, keptOff: !settings.enableNewMods };
  },
  skip_update: (a: { id: string }) => {
    const target = mods.find((m) => m.id === a.id);
    if (!target?.update) throw { code: "invalid", message: "this mod has no update to skip" };
    for (const file of target.files) if (file.update) Object.assign(file, { skippedUpdate: file.update.fileId, update: null });
    return changed();
  },
  use_mod_file: (a: { id: string; file: string }) => {
    useFile(need(a.id), a.file);
    return changed();
  },
  rest_mod_file: (a: { id: string; file: string }) => {
    const mod = need(a.id);
    if (!mod.units.some((u) => u.enabled && u.part !== a.file)) throw { code: "invalid", message: "at least one file must stay in use; disable the mod instead" };
    for (const unit of mod.units) if (unit.part === a.file) unit.enabled = false;
    return changed();
  },
  remove_mod_file: (a: { id: string; file: string }) => {
    const mod = need(a.id);
    if (mod.files.length < 2) throw { code: "invalid", message: "this is the mod's only file; remove the mod instead" };
    mod.units = mod.units.filter((u) => u.part !== a.file);
    mod.files = mod.files.filter((f) => f.key !== a.file);
    if (!mod.units.some((u) => u.enabled)) mod.units[0].enabled = true;
    mod.size = mod.units.reduce((n, u) => n + u.size, 0);
    if (mod.files.length < 2) mod.hasVariants = mod.units.length > 1;
    return changed();
  },
  follows: () => followView(),
  follow_add: async (a: { request: { path: string; kind: FollowKind; modId: string | null; name: string } }) => {
    await delay(120);
    const { path, kind, modId, name } = a.request;
    if (path.includes("empty")) throw { code: "invalid", message: `none of the 7 files in ${path} is one that the game reads; they have to be compiled first` };
    if (followed.some((f) => f.path === path && f.modId !== modId)) throw { code: "invalid", message: "That is followed already, for another mod." };
    let id = modId;
    const first = !id;
    if (!id) {
      id = `local-made-${mods.length}`;
      const label = kind === "vpk" ? (path.split(/[\\/]/).pop() ?? "mod.vpk") : `${path.split(/[\\/]/).pop()}_dir.vpk`;
      mods = [...mods, installed(90 + mods.length, name, "skin", "Haze", { id, source: { type: "local", originalPath: path }, author: null, category: null, thumbnail: null, images: [], description: null, version: null, units: [{ label, file: `u00_${label}`, chunks: [], enabled: true, size: 9_000_000, entryCount: 40, folders: { models: 10, materials: 30 } }] })];
      for (const p of profiles.profiles) p.entries.unshift({ modId: id, enabled: p.id === profiles.active });
    }
    const state = { files: 40, bytes: 9_000_000, leftOut: kind === "folder" ? 12 : 0 };
    const start = first ? { taken: state, builds: [{ number: 1, at: now(), files: 40, bytes: state.bytes, problem: null }], stands: "taken" as const } : { taken: null, builds: [], stands: "changing" as const, next: {} };
    followed = [...followed.filter((f) => f.modId !== id), { modId: id, path, kind, on: true, why: null, ...start }];
    lookAgain();
    return { follows: followView(), library: changed() };
  },
  follow_set: (a: { modId: string; on: boolean }) => {
    const f = followed.find((f) => f.modId === a.modId);
    if (f) f.on = a.on;
    setTimeout(lookAgain, 20);
    return followView();
  },
  follow_again: (a: { modId: string }) => {
    const f = followed.find((f) => f.modId === a.modId);
    if (f) Object.assign(f, { on: true, next: {} });
    setTimeout(lookAgain, 20);
    return followView();
  },
  follow_end: (a: { modId: string }) => {
    followed = followed.filter((f) => f.modId !== a.modId);
    return followView();
  },
  follow_show: (a: { modId: string }) => void openedLinks.push(followed.find((f) => f.modId === a.modId)?.path ?? ""),
  replace_local_mod: (a: { request: ReplaceRequest }) => {
    if (gameRunning) throw { code: "invalid", message: "Deadlock is running: close it, then replace the files" };
    const r = a.request;
    const target = mods.find((m) => m.id === r.id);
    if (!target) throw { code: "not_found", message: "this mod is not installed" };
    if (target.source.type !== "local") throw { code: "invalid", message: `"${target.name}" comes from GameBanana, so its files change with its updates` };
    const labels = r.archive ? [`${(r.archive.split(/[\\/]/).pop() ?? "mod").replace(/\.\w+$/, "")}/pak01_dir.vpk`] : r.parts.map((p) => p.label);
    const units = labels.map((label, i) => ({ label, file: `u0${i}_${label.split("/").pop()}`, chunks: [], enabled: target.units.find((u) => u.label === label)?.enabled ?? true, size: 8_000_000, entryCount: 30, folders: { models: 10, materials: 20 } }));
    mods = mods.map((m) => (m.id === r.id ? { ...m, units, size: units.length * 8_000_000, updatedAt: now(), source: { type: "local", originalPath: r.archive ?? r.parts[0]?.path ?? "" } } : m));
    missingNames.delete(target.name);
    return changed();
  },
  look_at_mods: async (): Promise<LibraryState> => {
    if (looking) await delay((Number(params.get("looking")) || 3) * 1000);
    looking = false;
    return library();
  },
  import_unmanaged: async (a: { files: string[] }): Promise<TakenOver> => {
    // Like the real backend: each stray VPK becomes a local mod and stays where the game has it. ?slowtake: big ones on a slow drive.
    const sizeOf = (name: string) => UNMANAGED_DETAILS[name]?.size ?? 1_000_000;
    const chosen = unmanaged.filter((f) => a.files.includes(f));
    const total = chosen.reduce((sum, name) => sum + sizeOf(name), 0);
    const failed = chosen.flatMap((name): [string, string][] => (UNMANAGED_DETAILS[name]?.problem ? [[name, UNMANAGED_DETAILS[name].problem ?? ""]] : []));
    const taken = chosen.filter((name) => !failed.some(([other]) => other === name));
    let bytes = 0;
    for (const [done, name] of chosen.entries()) {
      for (const part of [0, 0.5]) {
        emit("library://taking", { step: "files", done, of: chosen.length, bytes: bytes + sizeOf(name) * part, total });
        if (params.has("slowtake")) await delay(500);
      }
      bytes += sizeOf(name);
    }
    if (taken.length === 0 && failed.length > 0) throw { code: "vpk", message: failed[0][1] };
    for (const done of taken.keys()) {
      emit("library://taking", { step: "look", done, of: taken.length, bytes: total, total });
      if (params.has("slowtake")) await delay(500);
    }
    unmanaged.splice(0, unmanaged.length, ...unmanaged.filter((f) => !taken.includes(f)));
    for (const file of taken) {
      const name = file.replace(/_dir\.vpk$/i, "");
      const mod = installed(70 + mods.length, name, "other", null, { source: { type: "local", originalPath: `D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\citadel\\addons\\${file}` }, id: `local-${Date.now().toString(36)}-${mods.length}`, thumbnail: null, images: [] });
      mods = [...mods, mod];
      for (const p of profiles.profiles) p.entries.push({ modId: mod.id, enabled: p.id === profiles.active });
    }
    return { library: changed(), taken: taken.length, failed };
  },
  list_unmanaged: (): UnmanagedFile[] =>
    unmanaged.map((name) => ({
      name,
      path: `D:\\SteamLibrary\\steamapps\\common\\Deadlock\\game\\citadel\\addons\\${name}`,
      ...(UNMANAGED_DETAILS[name] ?? { chunks: [], size: 1_000_000, modified: now(), kind: "other", hero: null, entries: 1, problem: null }),
    })),
  delete_unmanaged: (a: { files: string[] }) => {
    const missing = a.files.find((f) => !unmanaged.includes(f));
    if (missing) throw { code: "invalid", message: `${missing} is not an unmanaged VPK in the addons folder` };
    unmanaged.splice(0, unmanaged.length, ...unmanaged.filter((f) => !a.files.includes(f)));
    return changed();
  },
  export_interchange: async (a: { destination: string; profiles: boolean; crosshairs: boolean }): Promise<ExportSummary> => {
    await delay(300);
    const missing = new Set(library().missing);
    const exported = mods.filter((m) => !missing.has(m.id));
    const presets = Array.isArray(stores.get("crosshairs")) ? (stores.get("crosshairs") as unknown[]).length : 0;
    exports.push(a);
    return {
      folder: `${a.destination}\\deadlock-mods-export-20261219-120000`,
      mods: exported.length,
      profiles: a.profiles ? profiles.profiles.length : 0,
      crosshairs: a.crosshairs ? presets : 0,
      skipped: mods.filter((m) => missing.has(m.id)).map((m) => `${m.name}: its files are missing`),
    };
  },
  preview_interchange: async (a: { path: string }): Promise<ImportPreview> => {
    await delay(200);
    if (/broken/i.test(a.path)) throw { code: "invalid", message: "this is not a Mod Interchange document (its format is not given)" };
    const folder = a.path.replace(/[\\/]mod-interchange\.json$/i, "");
    return {
      path: folder,
      source: "deadlock-mod-manager 2.4.0, profile Default",
      mods: bundleMods(),
      profiles: SAMPLE_BUNDLE_PROFILES.map((p) => ({ ...p, into: profiles.profiles.find((x) => x.name.toLowerCase() === p.name.toLowerCase())?.name ?? null })),
      crosshairs: 2,
      notes: ["From the exporting manager: 1 mod had no file on disk and was left out"],
    };
  },
  import_interchange: async (a: { path: string; options: ImportOptions }): Promise<ImportDone> => {
    if (gameRunning) throw { code: "invalid", message: "Deadlock is running: close it, then import" };
    // ?slowtake: big ones on a slow drive.
    const chosen = bundleMods().filter((m) => a.options.keys.includes(m.key));
    const total = chosen.reduce((sum, m) => sum + m.size, 0);
    let bytes = 0;
    for (const [done, m] of chosen.entries()) {
      emit("library://taking", { step: "files", done, of: chosen.length, bytes, total });
      bytes += m.size;
      if (params.has("slowtake")) await delay(500);
    }
    await delay(400);
    imports.push(a);
    const result: ImportDone["result"] = { imported: [], skipped: [], failed: [], profilesCreated: [], profilesUpdated: [], crosshairs: [], local: 0, strays: [] };
    const placed = new Map<string, string>();
    const fresh = new Set<string>();
    for (const m of bundleMods()) {
      const existing = mods.find((x) => x.name === m.name);
      if (existing) placed.set(m.key, existing.id);
      if (!a.options.keys.includes(m.key)) continue;
      if (m.status !== "new") {
        result.skipped.push(`${m.name}: ${m.status === "inLibrary" ? "already in your library" : "its files are not all in the bundle"}`);
        continue;
      }
      const local = m.origin !== "GameBanana";
      const mod = installed(80 + mods.length, m.name, "skin", m.hero, {
        id: `imported-${mods.length}`,
        ...(local ? { source: { type: "local" as const, originalPath: a.path }, author: null } : {}),
      });
      mods = [...mods, mod];
      for (const p of profiles.profiles) p.entries.push({ modId: mod.id, enabled: p.id === profiles.active && m.enabled });
      placed.set(m.key, mod.id);
      fresh.add(mod.id);
      result.imported.push(m.name);
      if (local) result.local += 1;
    }
    if (a.options.profiles) {
      for (const p of SAMPLE_BUNDLE_PROFILES) {
        const target = profiles.profiles.find((x) => x.name.toLowerCase() === p.name.toLowerCase());
        const wanted = p.keys.filter((k) => placed.has(k)).map((k) => ({ modId: placed.get(k) as string, enabled: true }));
        if (target) {
          // Only mods of this import move in a profile that exists.
          const moving = wanted.filter((w) => fresh.has(w.modId));
          target.entries = [...target.entries.filter((e) => !moving.some((w) => w.modId === e.modId)), ...moving];
          result.profilesUpdated.push(p.name);
        } else {
          profiles.profiles.push({ id: `profile-${p.key}`, name: p.name, createdAt: now(), entries: [...mods.filter((x) => !wanted.some((w) => w.modId === x.id)).map((x) => ({ modId: x.id, enabled: false })), ...wanted] });
          result.profilesCreated.push(p.name);
        }
      }
    }
    if (a.options.crosshairs) {
      result.crosshairs = [{ name: "Small dot" }, { name: "Classic green" }];
      const saved = Array.isArray(stores.get("crosshairs")) ? (stores.get("crosshairs") as unknown[]) : [];
      stores.set("crosshairs", [...saved, ...result.crosshairs.map((c, i) => ({ id: `crosshair-imported-${i}`, name: c.name, crosshair: { ...GAME_DEFAULT, gap: 2, height: 6, red: 80, blue: 120, themed: false } }))]);
    }
    if (result.imported.length > 0 && !unmanaged.includes("pak21_dir.vpk")) {
      unmanaged.push("pak21_dir.vpk");
      result.strays = ["pak21_dir.vpk"];
    }
    return { result, library: result.imported.length > 0 ? changed() : library() };
  },
  open_export_folder: (a: { path: string }) => {
    revealed.push(`export:${a.path}`);
    return null;
  },
  // ?vpkfail: the disk is full.
  save_vpk: async (a: { id: string; path: string }) => {
    await delay(120);
    if (params.has("vpkfail")) throw { code: "io", message: "could not write the file: there is not enough space on the disk" };
    const on = need(a.id).units.filter((u) => u.enabled);
    revealed.push(`vpk:${need(a.id).name}:${a.path}`);
    return { files: on.reduce((n, u) => n + u.entryCount, 0), size: on.reduce((n, u) => n + u.size, 0), covered: 0 };
  },
  reveal_deployed: (a: { id: string }) => {
    const mod = mods.find((m) => m.id === a.id);
    const on = activeProfile().entries.find((e) => e.modId === a.id)?.enabled;
    if (!mod || !on) throw { code: "invalid", message: "this mod is not in the game folder now: switch it on (and apply the change) first" };
    revealed.push(`deployed:${mod.name}`);
    return null;
  },
  reveal_unmanaged: (a: { file: string }) => {
    revealed.push(a.file);
    return null;
  },
  inspect_vpk: (a: { path: string }): VpkReport => ({ fileName: a.path.split(/[\\/]/).pop() ?? "file.vpk", version: 2, entries: SAMPLE_FILES.length, totalSize: SAMPLE_FILES.reduce((n, f) => n + f[1], 0), chunked: false, kind: "skin", hero: "Haze", folders: [["materials", 3], ["models", 2], ["panorama", 1]], files: SAMPLE_FILES }),

  create_profile: (a: { name: string; copyFrom: string | null; activate: boolean; description: string | null }) => {
    const source = profiles.profiles.find((p) => p.id === a.copyFrom);
    const profile: Profile = { id: `profile-${Date.now().toString(36)}`, name: a.name, createdAt: now(), description: (a.description ?? "").trim(), entries: (source ?? activeProfile()).entries.map((e) => ({ ...e, enabled: source ? e.enabled : false })), groups: structuredClone(source?.groups) };
    profiles.profiles.push(profile);
    if (a.activate) profiles.active = profile.id;
    return changed();
  },
  edit_profile: (a: { id: string; name: string; description: string }) => {
    const profile = profiles.profiles.find((p) => p.id === a.id);
    if (profile) Object.assign(profile, { name: a.name, description: a.description.replace(/\s+/g, " ").trim().slice(0, 200) });
    return library();
  },
  delete_profile: (a: { id: string }) => {
    if (profiles.profiles.length === 1) throw { code: "invalid", message: "the last profile cannot be deleted" };
    profiles.profiles = profiles.profiles.filter((p) => p.id !== a.id);
    if (profiles.active === a.id) profiles.active = profiles.profiles[0].id;
    return changed();
  },
  set_active_profile: (a: { id: string }) => {
    profiles.active = a.id;
    return changed();
  },
  groups_set: (a: { groups: ModGroup[] }) => {
    if (a.groups.some((g) => !g.name.trim())) throw { code: "invalid", message: "a group needs a name" };
    const placed = new Set<string>();
    activeProfile().groups = a.groups.map((g, i) => ({ ...g, id: g.id || `group-${Date.now().toString(36)}-${i}`, name: g.name.trim().slice(0, 48), mods: g.mods.filter((id) => !placed.has(id) && placed.add(id)) }));
    return library();
  },
  groups_copy: (a: { to: string }) => {
    const to = profiles.profiles.find((p) => p.id === a.to);
    if (!to) throw { code: "profile_not_found", message: "this profile is gone" };
    to.groups = (activeProfile().groups ?? []).map((g) => ({ ...g, id: `${g.id}-c`, mods: [...g.mods] }));
    return library();
  },

  gb_list: async (a: { query: GbQuery }) => {
    listQueries.push({ ...a.query });
    await delay(250);
    return gbList(a.query);
  },
  gb_details: async (a: { id: number }) => {
    await delay(200);
    return gbDetails(a.id);
  },
  gb_facts: async (a: { model: string; ids: number[] }): Promise<Record<string, GbFacts>> => {
    await delay(120);
    factQueries.push({ model: a.model, ids: [...a.ids] });
    // Preview data: a number made from the id; one mod has none, as if GameBanana had removed it.
    return Object.fromEntries(a.ids.filter((id) => id !== 5003).map((id) => [String(id), { downloads: (id * 37) % 5000, scan: scanOf(id) }]));
  },
  gb_top: async (): Promise<GbTopSub[]> => {
    await delay(150);
    // Three per period, the most liked first; dates are not part of these records.
    const best = [...CATALOGUE].filter((m) => !m.nsfw).sort((a, b) => b.likes - a.likes);
    const periods = ["today", "week", "month", "3month", "6month", "year", "alltime"] as const;
    return periods.flatMap((period, p) =>
      best.slice(p, p + 3).map((m) => ({ period, description: `A favourite of the ${period}.`, mod: { ...m, views: 0, dateAdded: 0, dateModified: 0, dateUpdated: 0 } })),
    );
  },
  gb_collections: async (a: { query: { page: number; perPage?: number; sort: GbSort; search: string | null } }) => {
    await delay(150);
    collectionQueries.push(a.query);
    return gbCollections(a.query);
  },
  gb_collection: async (a: { id: number }) => {
    await delay(100);
    const collection = COLLECTIONS.find((c) => c.id === a.id);
    if (!collection) throw { code: "gamebanana", message: "GameBanana: this collection does not exist (preview data)." };
    return { ...collection, descriptionHtml: `<p>Everything for a <b>${collection.name}</b> evening.</p>` };
  },
  gb_collection_items: async (a: { id: number; page: number }) => {
    await delay(100);
    return gbCollectionItems(a.id, a.page);
  },
  gb_author: async (a: { id: number }): Promise<GbAuthor> => {
    await delay(150);
    const name = ["nightowl", "brassworks", "velvetfox", "kiln", "ashgrove"][a.id - 900];
    if (!name) throw { code: "gamebanana", message: "GameBanana: this member does not exist (preview data)." };
    return {
      id: a.id,
      name,
      profileUrl: `https://gamebanana.com/members/${a.id}`,
      avatar: art(a.id, name),
      picture: null,
      title: "Modder",
      joined: now() - 400 * DAY,
      subscribers: 40 + a.id - 900,
      submissions: 33,
      featured: 2,
      support: a.id === 900 ? [{ url: "https://ko-fi.com/preview", description: "Ko-fi Profile" }] : [],
      contacts: [
        { name: "Discord", value: name, url: null },
        { name: "Twitter/X", value: name, url: `https://twitter.com/${name}` },
        { name: "Shop", value: "https://www.shop.example/maker", url: "https://www.shop.example/maker" },
      ],
      banned: false,
    };
  },
  gb_updates: async (a: { id: number }) => {
    await delay(150);
    return gbUpdates(a.id);
  },
  gb_posts: async (a: { id: number; page: number }) => {
    await delay(150);
    return gbPosts(a.id, a.page);
  },
  gb_categories: (a: { model: string }) => (a.model === "Mod" ? CATEGORIES : a.model === "Wip" ? WIP_CATEGORIES : []),

  // -- giving a local mod its GameBanana page (made-up results) ---------------
  link_suggest: (a: { id: string }): LinkSuggestion => {
    const mod = need(a.id);
    const origin = mod.localOrigin ?? (mod.source.type === "local" ? mod.source.originalPath : "");
    const words = (text: string) =>
      text
        .split(/[\\/]/)
        .pop()!
        .replace(/\.(vpk|zip|7z|rar)$/i, "")
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter((w) => w && !/^(pak\d*|dir|v?\d+)$/.test(w))
        .join(" ");
    const terms = [...new Set([words(mod.name), words(origin), ...(mod.hero ? [mod.hero.toLowerCase()] : [])])].filter((t) => t.length >= 3);
    // The made-up catalogue keeps everything in one section.
    return { terms, model: "Mod" };
  },
  gb_parse_url: (a: { text: string }): ItemRef | null => {
    const match = /^(?:https?:\/\/)?(?:www\.)?gamebanana\.com\/(mods|sounds)\/(\d{1,12})(?:[/?#].*)?$/i.exec(a.text.trim());
    if (!match || Number(match[2]) === 0) return null;
    return { model: match[1].toLowerCase() === "sounds" ? "Sound" : "Mod", id: Number(match[2]) };
  },
  link_compare: async (a: { id: string; model: string; itemId: number }): Promise<CompareReport> => {
    const mod = need(a.id);
    const mine = ++compareGeneration;
    findings.delete(`${a.id}|${a.itemId}`);
    const stopped = () => {
      if (mine !== compareGeneration) throw { code: "cancelled", message: "The comparison was cancelled." };
    };
    const send = (step: string, file: RemoteFile | null, index: number, count: number, received = 0, total = 0) =>
      emit("link://progress", { modId: a.id, step, fileName: file?.name ?? null, index, count, received, total });
    send("details", null, 0, 0);
    await delay(250);
    stopped();
    const page = gbDetails(a.itemId);
    const local = mod.units.reduce((n, u) => n + u.entryCount, 0);
    // Made-up verdicts: pages whose name shares words with the local file
    // cover every outcome in turn (the first one is the match); all other
    // pages are different.
    const origin = (mod.localOrigin ?? (mod.source.type === "local" ? mod.source.originalPath : "")).toLowerCase();
    const sharesWords = page.name
      .toLowerCase()
      .split(/\W+/)
      .filter((w) => w.length > 2)
      .filter((w) => origin.includes(w)).length >= 2;
    const outcomes: Verdict[] = ["identical", "mostlySame", "samePaths", "different"];
    const outcome = sharesWords ? outcomes[(Math.floor(a.itemId / 20) + 2) % 4] : "different";
    const verdictFor = (n: number): Verdict => (n === 0 ? outcome : "different");
    const candidates = page.files.filter((f) => f.size < 700_000_000).slice(0, 3);
    const files: CompareReport["files"] = [];
    let best: number | null = null;
    for (const [n, file] of candidates.entries()) {
      for (let step = 0; step <= 4; step++) {
        send("download", file, n + 1, candidates.length, Math.floor((file.size * step) / 4), file.size);
        await delay(140);
        stopped();
      }
      send("read", file, n + 1, candidates.length);
      await delay(200);
      stopped();
      const verdict = verdictFor(n);
      const same = verdict === "identical" ? local : verdict === "mostlySame" ? Math.ceil(local * 0.8) : 0;
      const shared = verdict === "different" ? 0 : verdict === "samePaths" ? Math.ceil(local * 0.9) : local;
      files.push({ file, comparison: { verdict, localFiles: local, sameFiles: same, sharedPaths: shared, matchedUnit: verdict === "different" ? null : "pak01_dir.vpk" }, skipped: null, error: null });
      const order: Verdict[] = ["different", "samePaths", "mostlySame", "identical"];
      if (best === null || order.indexOf(verdict) > order.indexOf(files[best].comparison!.verdict)) best = files.length - 1;
      if (verdict === "identical") break;
    }
    const verdict = best === null ? null : files[best].comparison!.verdict;
    if (best !== null && verdict !== null) findings.set(`${a.id}|${a.itemId}`, { verdict, file: files[best].file });
    return { model: a.model, itemId: a.itemId, name: page.name, files, best, verdict };
  },
  link_compare_cancel: () => {
    compareGeneration += 1;
  },
  link_mod: async (a: { id: string; model: string; itemId: number }) => {
    const mod = need(a.id);
    if (mod.source.type !== "local" && !mod.linkKind) throw { code: "invalid", message: `"${mod.name}" was installed from GameBanana by DCMM and already has its page` };
    await delay(150);
    const page = gbDetails(a.itemId);
    const finding = findings.get(`${a.id}|${a.itemId}`) ?? null;
    const origin = mod.localOrigin ?? (mod.source.type === "local" ? mod.source.originalPath : "");
    const newest = page.files.filter((f) => !f.archived).sort((x, y) => y.dateAdded - x.dateAdded)[0];
    const identical = finding?.verdict === "identical";
    mod.files = [];
    mod.localOrigin = origin;
    mod.linkKind = identical ? "identical" : finding?.verdict === "mostlySame" ? "otherVersion" : "unverified";
    mod.source = {
      type: "gameBanana",
      model: a.model,
      itemId: a.itemId,
      fileId: identical ? finding.file.id : 0,
      fileName: identical || finding?.verdict === "mostlySame" ? finding.file.name : (origin.split(/[\\/]/).pop() ?? ""),
      fileAdded: identical ? finding.file.dateAdded : 0,
      profileUrl: page.profileUrl,
    };
    if (!mod.nameEdited) mod.name = page.name;
    Object.assign(mod, { author: page.author, category: page.rootCategory ?? page.category, thumbnail: page.thumbnail, images: page.images, description: page.shortDescription, version: page.version });
    const upToDate = identical && newest?.id === finding.file.id;
    mod.update = newest && !upToDate ? { fileId: newest.id, fileName: newest.name, fileAdded: newest.dateAdded, fileSize: newest.size, downloadUrl: "", version: page.version, checkedAt: now() } : null;
    for (const key of [...findings.keys()]) if (key.startsWith(`${a.id}|`)) findings.delete(key);
    return library();
  },
  unlink_mod: (a: { id: string }) => {
    const mod = need(a.id);
    if (!mod.linkKind || !mod.localOrigin) throw { code: "invalid", message: `"${mod.name}" was not linked to GameBanana by hand` };
    const stem = (mod.localOrigin.split(/[\\/]/).pop() ?? "").replace(/\.\w+$/, "");
    Object.assign(mod, { source: { type: "local", originalPath: mod.localOrigin }, name: mod.nameEdited || !stem ? mod.name : stem, linkKind: null, localOrigin: null, update: null, author: null, category: null, thumbnail: null, images: [], description: null, version: null });
    return library();
  },

  ...sitesMade.commands,
  ...commonsMade.commands,
  ...pluginMock({ params, now, add: (name) => commands.import_files({ paths: [`${name}.vpk`] }) as Promise<ImportOutcome> }),

  list_downloads: () => downloads,
  download_mod: (a: { request: SiteRequest }) => {
    const r = a.request;
    // The same file paused: it is resumed instead of being queued twice.
    const paused = downloads.find((d) => d.fileId === r.fileId && d.status === "paused");
    if (paused) {
      Object.assign(paused, { status: "queued", note: null, error: null });
      tick();
      return downloads;
    }
    // Several files of a mod can be asked for within one millisecond.
    const id = `dl-${Date.now().toString(36)}-${r.fileId}`;
    if (r.replaceModId) replaceTargets.set(id, r.replaceModId);
    requests.set(id, r);
    const scan = scanOf(r.itemId);
    const refused = scan.state !== "clean" && !(r.unscanned && scan.state !== "found");
    downloads = [{ id, name: r.name, fileId: r.fileId, fileName: r.fileName, thumbnail: r.thumbnail, status: refused ? "failed" : "queued", received: 0, total: r.fileSize || 20_000_000, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: refused ? scanWords(scan).text : null, scan: refused ? scan : null, note: null, modId: null, config: null, nsfw: r.nsfw, nsfwLikely: false, isUpdate: !!r.replaceModId, site: r.from?.siteName ?? null, chosen: !!r.from?.parts, startedAt: now(), finishedAt: refused ? now() : null }, ...downloads];
    tick();
    return downloads;
  },
  cancel_download: (a: { id: string }) => {
    const item = downloads.find((d) => d.id === a.id);
    if (item && ["queued", "downloading", "paused", "waiting"].includes(item.status)) Object.assign(item, { status: "cancelled", finishedAt: now(), speed: 0, note: null });
    return downloads;
  },
  set_fix_choice: (a: { ids: string[]; choice: FixChoice }) => {
    for (const id of a.ids) if (!mods.some((m) => m.id === id)) throw { code: "not_found", message: `mod ${id} is not installed` };
    for (const id of a.ids) {
      if (a.choice === "ask") fixChoices.delete(id);
      else fixChoices.set(id, a.choice);
    }
    return changed();
  },
  set_unit_selection: (a: { id: string; enabled: boolean[] }) => {
    const mod = mods.find((m) => m.id === a.id);
    if (!mod) throw { code: "not_found", message: "that mod is not installed" };
    if (a.enabled.length !== mod.units.length) throw { code: "invalid", message: `the mod has ${mod.units.length} file(s), the choice names ${a.enabled.length}` };
    if (!a.enabled.some(Boolean)) throw { code: "invalid", message: "at least one file must stay selected; disable the mod instead" };
    mod.units = mod.units.map((u, i) => ({ ...u, enabled: a.enabled[i] }));
    return library();
  },
  pause_download: (a: { id: string }) => {
    const item = downloads.find((d) => d.id === a.id);
    if (!item) throw { code: "invalid", message: "that download is no longer listed" };
    if (item.status === "queued" || item.status === "downloading") Object.assign(item, { status: "paused", speed: 0, note: null });
    else if (item.status !== "paused") throw { code: "invalid", message: "only a download that has not arrived yet can be paused" };
    emit("downloads://changed", downloads);
    return downloads;
  },
  resume_download: (a: { id: string }) => {
    const item = downloads.find((d) => d.id === a.id);
    if (item?.status !== "paused") throw { code: "invalid", message: "that download is not paused" };
    // Like the real queue: it continues from the bytes it has.
    Object.assign(item, { status: "queued", note: null, error: null });
    tick();
    return downloads;
  },
  retry_download: (a: { id: string; unscanned: boolean }) => {
    const item = downloads.find((d) => d.id === a.id);
    // Without a scan result it fails again.
    if (item?.scan && !a.unscanned) return downloads;
    // A download that was cut off keeps its bytes (the real queue keeps its part).
    if (item) Object.assign(item, { status: "queued", received: item.status === "failed" ? item.received : 0, error: null, scan: null, finishedAt: null });
    tick();
    return downloads;
  },
  clear_downloads: () => {
    downloads = downloads.filter((d) => ["queued", "downloading", "paused", "waiting", "installing"].includes(d.status));
    return downloads;
  },
  check_updates: async () => {
    await delay(900);
    for (const mod of mods.filter((m) => m.source.type === "site")) {
      for (const file of mod.files) file.update = sitesMade.update(mod, file);
      syncFiles(mod);
    }
    return { library: library(), checked: mods.filter((m) => m.source.type !== "local").length, updates: mods.filter((m) => m.update).length, failed: 0 };
  },
  update_mods: (a: { id: string | null; ids?: string[]; file?: string | null }) => {
    const wanted = (id: string) => (a.id ? id === a.id : a.ids ? a.ids.includes(id) : true);
    const pending = mods.filter((m) => wanted(m.id)).flatMap((mod) => mod.files.filter((f) => f.update && (!a.file || f.key === a.file)).map((file) => ({ mod, file })));
    const names = [...new Set(pending.map((p) => p.mod.name))];
    if (settings.autoSnapshot === "always" ? names.length > 0 : settings.autoSnapshot === "several" && names.length > 1) {
      const label = names.length === 1 ? `Before updating ${names[0]}` : `Before updating ${names.length} mods`;
      backups = { ...backups, snapshots: [{ id: `auto-${Date.now()}`, label, createdAt: now(), profile: activeProfile().name, files: ["pak01_dir.vpk", ".dcmm-deploy.json"], size: 40_000_000, auto: true }, ...backups.snapshots] };
    }
    for (const { mod, file } of pending) {
      const update = file.update;
      if (update?.remote && mod.source.type === "site") sitesMade.commands.site_install({ key: mod.source.site, id: mod.source.listing, files: [update.remote.id], parts: null });
      if (!update || mod.source.type !== "gameBanana") continue;
      // Like the real backend: an update that is already on its way is not queued twice,
      // and the mod stays marked until the new version is installed.
      const onItsWay = downloads.some((d) => d.fileId === update.fileId && ["queued", "downloading", "waiting", "installing"].includes(d.status));
      if (onItsWay) continue;
      const id = `dl-${Date.now().toString(36)}-${mod.id}-${file.key}`;
      replaceTargets.set(id, mod.id);
      requests.set(id, { model: mod.source.model, itemId: mod.source.itemId, fileId: update.fileId, fileName: update.fileName, fileSize: update.fileSize, fileAdded: update.fileAdded, name: mod.name, author: mod.author, category: mod.category, hero: mod.hero, thumbnail: mod.thumbnail, images: [], description: null, version: update.version, nsfw: mod.nsfw, replaceModId: mod.id, replacesFile: file.key, fileLabel: file.label, useAfter: false, md5: null });
      downloads = [{ id, name: mod.name, fileId: update.fileId, fileName: update.fileName, thumbnail: mod.thumbnail, status: "queued", received: 0, total: update.fileSize, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: null, scan: null, note: null, modId: null, config: null, nsfw: false, nsfwLikely: false, isUpdate: true, site: null, chosen: false, startedAt: now(), finishedAt: null }, ...downloads];
    }
    tick();
    return downloads;
  },

  // ?dumps: Deadlock has written two crash reports.
  crash_dumps: () => (params.has("dumps") ? { count: 2, newest: { name: "deadlock_2026_1221_140512_0_accessviolation.mdmp", modified: now() - 2 * DAY, size: 48_000_000 }, maxBytes: 400 * 1024 * 1024 } : { count: 0, newest: null, maxBytes: 400 * 1024 * 1024 }),
  show_crash_dump: () => {
    revealed.push("newest crash report");
    return null;
  },
  support_bundle: (a: { folder: string; withDump: boolean }) => {
    if (/nowhere/i.test(a.folder)) throw { code: "invalid", message: `${a.folder} is not a folder` };
    const entries = [
      { name: "summary.txt", bytes: 2_300 },
      { name: "library.json", bytes: 18_400 },
      { name: "profiles.json", bytes: 900 },
      { name: "addons.txt", bytes: 1_200 },
      { name: "gameinfo.gi", bytes: 5_100 },
      { name: "logs/dcmm.log", bytes: 410_000 },
      { name: "state/sessions.json", bytes: 700 },
    ];
    const dump = a.withDump && params.has("dumps");
    if (dump) entries.push({ name: "crash/deadlock_2026_1221_140512_0_accessviolation.mdmp", bytes: 48_000_000 });
    return { path: `${a.folder}\\dcmm-troubleshooting-2026-12-23_14-00-00.zip`, bytes: dump ? 9_800_000 : 61_000, entries, dumpNote: a.withDump && !dump ? "Deadlock has written no crash report" : null, short: null };
  },
  // ?noreport: the file cannot be written. What was asked for can be looked at.
  report_problem: async (a: { problem: Problem; folder: string | null; withDump: boolean }): Promise<SupportBundle> => {
    await delay(60);
    if (params.has("noreport")) throw { code: "io", message: "could not write C:\\Users\\you\\Downloads\\dcmm-report.zip: the disk is full" };
    reports.push(a);
    const name = "dcmm-report-2026-12-23_14-00-00.zip";
    const said = `**What I was doing**\n${a.problem.wrote || "(nothing written)"}\n${a.problem.error ? `\n**What went wrong**\n\`\`\`\n${a.problem.error.message}\n\`\`\`\n` : ""}`;
    return {
      path: `${a.folder ?? "C:\\Users\\you\\Downloads"}\\${name}`,
      bytes: a.withDump ? 31_000_000 : 64_000,
      entries: [{ name: "problem.txt", bytes: 3_100 }, { name: "logs/dcmm.log", bytes: 410_000 }],
      dumpNote: null,
      short: { text: `${said}\n\`${name}\` goes with this.`, link: `https://github.com/ZHUM-REPO/dcmm/issues/new?title=${encodeURIComponent(a.problem.error?.message ?? "A problem with DCMM")}&body=${encodeURIComponent(said)}` },
    };
  },
  // ?ended: DCMM did not close as it should. ?ended=crash: and it is known why. ?ended=on: it goes on. ?ended=page: only its window crashed.
  own_ending: (): Ending | null => {
    if (endingAnswered || !params.has("ended")) return null;
    const how = params.get("ended");
    if (how === "page") return { at: now() - 5, version: "1.0.0", message: "The page in DCMM's window crashed: its process found no more memory (code 0xe0000008)", detail: "", wentOn: true, page: true };
    return { at: now() - 3600, version: "1.0.0", message: how ? "panicked at crates/dcmm-core/src/vpk.rs:77:5: the tree has no end" : null, detail: how ? "0: dcmm::main" : "", wentOn: how === "on", page: false };
  },
  own_ending_answered: () => {
    endingAnswered = true;
    return null;
  },
  show_bundle: (a: { path: string }) => {
    revealed.push(`bundle:${a.path}`);
    return null;
  },
  discord_status: () => discordStatus(),
  notify: async ({ title, body }: { title: string; body: string }) => {
    if (params.get("notices") === "off") throw { code: "notifications", message: "Windows has notifications of DCMM switched off (Windows Settings > System > Notifications)" };
    notified.push({ title, body });
    return params.get("notices") === "quiet";
  },
  live_view: async (): Promise<LiveView> => {
    await delay(20);
    return liveView();
  },
  relay_places: async (a: { refresh: boolean }): Promise<RelayPlaces> => {
    await delay(60);
    if (params.has("norelays")) throw { code: "network", message: "api.steampowered.com could not be reached." };
    // ?brokenpage: an answer the page cannot draw.
    if (params.has("brokenpage")) return { places: [{}] } as unknown as RelayPlaces;
    if (a.refresh) relayFetched = Math.floor(Date.now() / 1000);
    return relayPlaces(params.has("oldrelays") ? "api.steampowered.com could not be reached." : null);
  },
  relay_ping: async () => {
    for (const place of relayList) {
      await delay(4);
      emit("relays://ping", { code: place.code, ms: RELAY_MS[place.code] ?? null });
    }
  },
  relay_played: () => (params.has("noplayer") ? {} : { fra: 23, ams: 4, dxb: 41, sto: 2 }),
  relay_apply: async (a: { blocked: string[]; takeOver: boolean }): Promise<RelayPlaces> => {
    await delay(120);
    revealed.push(`relays:${[...a.blocked].sort().join(" ")}${a.takeOver ? ":takeover" : ""}`);
    if (params.has("relayno")) throw { code: "said_no", message: "Nothing was changed: Windows was told No." };
    for (const place of relayList) {
      const mine: RelayBlock = place.block === "blocker" && !a.takeOver ? "blocker" : "dcmm";
      place.block = a.blocked.includes(place.code) ? mine : "open";
    }
    relayLeftOver = 0;
    return relayPlaces(null);
  },
  discord_texts: async (a: { settings: DiscordSettings; hero: string }): Promise<DiscordTexts> => {
    await delay(40);
    const phases = Object.keys(DISCORD_USUAL) as DiscordPhase[];
    return { usual: DISCORD_USUAL, examples: Object.fromEntries(phases.map((phase) => [phase, discordShown(a.settings, phase, a.hero)])) as DiscordTexts["examples"], gamePicture: art(200, "Deadlock") };
  },
  match_data_state: () => matchData,
  match_data_look: async () => {
    await delay(250);
    if (params.has("sharefail")) throw { code: "network", message: "Could not connect to deadlock-api.com. Check your internet connection." };
    const now = Math.floor(Date.now() / 1000);
    matchData = params.has("nocache") ? { ...matchData, looked: now } : { cache: true, total: matchData.total + (matchData.looked ? 0 : 12), sent: matchData.sent ?? now, looked: now };
    return matchData;
  },
  steam_account_state: () => steamAccount,
  steam_account_sign_in: async () => {
    steamStopped = false;
    tellSteamAccount({ signingIn: true, problem: null });
    await delay(150);
    const step = async (code: SteamAccountState["code"], wait: number) => {
      if (steamStopped) throw { code: "cancelled", message: "Signing in was cancelled." };
      tellSteamAccount({ code });
      await delay(wait);
    };
    try {
      await step({ rows: fakeCode(3), scanned: false }, 600);
      await step({ rows: fakeCode(4), scanned: false }, 400);
      if (params.has("nophone")) throw { code: "steam_refused", message: "Nobody scanned the code. Try again when you have your phone at hand." };
      await step({ rows: fakeCode(4), scanned: true }, 600);
      await step(null, 0);
      steamAccount = { ...steamAccount, account: "velvetfox", until: 1_815_000_000 };
      return steamAccount;
    } finally {
      tellSteamAccount({ signingIn: false, code: null });
    }
  },
  steam_account_cancel: () => {
    steamStopped = true;
  },
  steam_account_sign_out: async (): Promise<SteamSignedOut> => {
    await delay(200);
    steamAccount = { ...steamAccount, account: null, until: null, problem: null };
    return { state: steamAccount, ended: !params.has("steambusy") };
  },
  discord_preset_code: (a: { preset: DiscordPreset }) => `DCMMD1.${btoa(encodeURIComponent(JSON.stringify(a.preset)))}`,
  discord_preset_read: async (a: { code: string }): Promise<DiscordPreset> => {
    await delay(60);
    const code = a.code.trim();
    if (!code.startsWith("DCMMD1.")) throw { code: "invalid", message: "this is not a preset code: one starts with DCMMD1." };
    try {
      return JSON.parse(decodeURIComponent(atob(code.slice(7)))) as DiscordPreset;
    } catch {
      throw { code: "invalid", message: "this preset code is not complete: copy all of it" };
    }
  },
  network_state: () => ({ hasPassword: proxyPassword !== null, servers: ["filecache20", "filecache39", "filecache41"] }),
  network_save: (a: { proxy: ProxySettings; password: string | null }) => {
    if (a.proxy.mode === "own" && !/^[a-z0-9.-]+$/i.test(a.proxy.host)) throw { code: "invalid", message: `"${a.proxy.host}" is not a host name or address` };
    settings = { ...settings, proxy: a.proxy };
    if (a.password !== null) proxyPassword = a.password || null;
    if (!a.proxy.user) proxyPassword = null;
    return settings;
  },
  network_test: async (a: { proxy: ProxySettings; password: string | null }) => {
    await new Promise((r) => window.setTimeout(r, 200));
    if (a.proxy.mode === "own" && a.proxy.port === 9) throw { code: "network", message: "Could not connect to gamebanana.com. Check your internet connection." };
    return 143;
  },
  // ?blocked: GameBanana refuses this connection and Windows limits downloads.
  network_check: async () => {
    const bad = params.has("blocked");
    // ?offline: no name can be looked up; ?walled: names are found, and nothing answers;
    // ?proxylogin: the proxy refuses the password.
    if (params.has("offline") || params.has("walled") || params.has("proxylogin")) {
      const result: Finding["result"] = params.has("offline") ? "names" : params.has("walled") ? "connect" : "login";
      const hosts = { gamebanana: "gamebanana.com", pictures: "images.gamebanana.com", files: "files.gamebanana.com", stats: "api.deadlock-api.com", servers: "api.deadworks.net", updates: "raw.githubusercontent.com" };
      return [
        { id: "names", result: params.has("offline") ? "names" : "ok", ms: null, about: "gamebanana.com", status: null, detail: null },
        ...Object.entries(hosts).map(([id, about]) => ({ id, result, ms: null, about, status: null, detail: null })),
      ];
    }
    const all: Finding[] = [
      { id: "names", result: "ok", ms: 12, about: "gamebanana.com", status: null, detail: null },
      { id: "gamebanana", result: bad ? "blocked" : "ok", ms: 210, about: "gamebanana.com", status: bad ? 403 : null, detail: null },
      { id: "pictures", result: "ok", ms: 95, about: "images.gamebanana.com", status: null, detail: null },
      { id: "files", result: bad ? "timeout" : "ok", ms: bad ? null : 180, about: "files.gamebanana.com", status: null, detail: bad ? "operation timed out" : null },
      { id: "stats", result: "slow", ms: 3400, about: "api.deadlock-api.com", status: null, detail: null },
      { id: "servers", result: "ok", ms: 180, about: "api.deadworks.net", status: null, detail: null },
      { id: "updates", result: "ok", ms: 60, about: "raw.githubusercontent.com", status: null, detail: null },
      { id: "windows", result: bad ? "restricted" : "ok", ms: null, about: bad ? "disabled" : "normal", status: null, detail: null },
    ];
    for (const finding of settings.proxy.mode === "own" ? all.slice(1) : all) {
      await new Promise((r) => window.setTimeout(r, 60));
      emit("network://check", finding);
    }
    return settings.proxy.mode === "own" ? all.slice(1) : all;
  },
  network_servers: async (): Promise<ServerTime[]> => {
    await new Promise((r) => window.setTimeout(r, 200));
    return [
      { name: "filecache41", ms: 48 },
      { name: "filecache39", ms: 131 },
      { name: "filecache20", ms: null },
    ];
  },
  storage_state: () => storageState(),
  storage_check: (a: { folder: string }) => {
    if (/deadlock/i.test(a.folder)) throw { code: "invalid", message: "choose a folder outside Deadlock's own: Steam can clean that one up, for example when the game is removed" };
    const drive = a.folder.slice(0, 2);
    return { folder: `${a.folder}\\DCMM files`, bytes: movable(), sameDrive: place.folder.startsWith(drive), withGame: drive === "D:", free: drive === "F:" ? 900_000_000 : 410_000_000_000 };
  },
  storage_move: async (a: { folder: string | null }) => {
    const copied = a.folder !== null && !place.folder.startsWith(a.folder.slice(0, 2));
    moveStopped = false;
    if (copied) {
      const total = movable();
      for (let step = 1; step <= 10; step += 1) {
        await new Promise((r) => window.setTimeout(r, 120));
        if (moveStopped) return { moved: null, library: library() };
        emit("storage://progress", { done: (total * step) / 10, total, file: "mods\\gb-61001\\pak01_dir.vpk" });
      }
    }
    place = a.folder === null ? { folder: DATA_FOLDER, standard: true, ready: true } : { folder: `${a.folder}\\DCMM files`, standard: false, ready: true };
    return { moved: { folder: place.folder, bytes: copied ? movable() : 0, copied, leftBehind: false }, library: library() };
  },
  storage_move_cancel: () => {
    moveStopped = true;
    return null;
  },
  storage_find: (a: { folder: string | null }) => {
    if (a.folder !== null) {
      if (!a.folder.includes("DCMM files")) throw { code: "invalid", message: `there are no mod files of DCMM in ${a.folder} (it would hold a folder named "DCMM files")` };
      place = { folder: a.folder, standard: false, ready: true };
    }
    return library();
  },
  storage_forget: () => {
    place = { folder: DATA_FOLDER, standard: true, ready: true };
    for (const m of mods) missingNames.add(m.name);
    return library();
  },
  storage_clear: (a: { kind: string }) => {
    usage = usage.map((u) => (u.kind === a.kind ? { ...u, bytes: a.kind === "cache" ? 140_000_000 : 0, files: a.kind === "cache" ? 890 : 0 } : u));
    if (a.kind === "cache") cacheWaits = true;
    if (a.kind === "versions") backups = { ...backups, modBackups: [] };
    if (a.kind === "snapshots") backups = { ...backups, snapshots: [] };
    return storageState();
  },
  redeploy: () => library(),
  // ?gone: GameBanana no longer has the first mod's file, nor the second mod.
  reinstall_plan: (): ReinstallRow[] =>
    mods
      .filter((m) => m.source.type === "gameBanana")
      .map((m, i) => {
        const gone = params.has("gone");
        if (gone && i === 1) return { modId: m.id, available: "gone", files: [], bytes: 0 };
        if (gone && i === 0) return { modId: m.id, available: "newest", files: ["newest_upload.zip"], bytes: 30_000_000 };
        return { modId: m.id, available: "again", files: m.files.map((f) => f.fileName), bytes: m.size };
      }),
  reinstall_mods: (a: { ids: string[] }) => {
    const again = mods.filter((m) => a.ids.includes(m.id));
    backups = { ...backups, snapshots: [{ id: `auto-${Date.now()}`, label: `Before reinstalling ${again.length} mods`, createdAt: now(), profile: activeProfile().name, files: ["pak01_dir.vpk"], size: 40_000_000, auto: true }, ...backups.snapshots] };
    again.forEach((m, i) => {
      downloads = [{ id: `re-${Date.now().toString(36)}-${m.id}`, name: m.name, fileId: 900_000 + i, fileName: m.files[0]?.fileName ?? "file.zip", thumbnail: m.thumbnail, status: "queued", received: 0, total: m.size, speed: 0, server: null, pieces: 1, switched: null, quiet: 0, slow: false, error: null, scan: null, note: null, modId: null, config: null, nsfw: false, nsfwLikely: false, isUpdate: true, site: null, chosen: false, startedAt: now(), finishedAt: null }, ...downloads];
    });
    return downloads;
  },

  list_backups: () => backups,
  create_snapshot: (a: { label: string }) => {
    backups = { ...backups, snapshots: [{ id: `snap-${Date.now()}`, label: a.label, createdAt: now(), profile: activeProfile().name, files: ["pak01_dir.vpk", ".dcmm-deploy.json"], size: 40_000_000, auto: false }, ...backups.snapshots] };
    return backups;
  },
  restore_snapshot: (a: { id: string }) => {
    const label = `Before restoring "${backups.snapshots.find((s) => s.id === a.id)?.label}"`;
    backups = { ...backups, snapshots: [{ id: `auto-${Date.now()}`, label, createdAt: now(), profile: activeProfile().name, files: ["pak01_dir.vpk", "pak40_dir.vpk"], size: 60_000_000, auto: true, takenOut: ["pak40_dir.vpk"] }, ...backups.snapshots] };
    return library();
  },
  delete_snapshot: (a: { id: string }) => {
    backups = { ...backups, snapshots: backups.snapshots.filter((s) => s.id !== a.id) };
    return backups;
  },
  restore_mod_backup: () => library(),
  delete_mod_backup: (a: { id: string }) => {
    backups = { ...backups, modBackups: backups.modBackups.filter((b) => b.id !== a.id) };
    return backups;
  },

  // The picture behind the app. ?backdrop: one is saved already.
  background_get: () => {
    if (backdropPicture === undefined) backdropPicture = params.has("backdrop") ? samplePicture(640, 360, "image/jpeg") : null;
    return backdropPicture;
  },
  background_set: (a: { picture: string }) => {
    if (!a.picture.startsWith("data:image/jpeg;base64,")) throw { code: "invalid", message: "the background has to be a JPEG picture" };
    backdropPicture = a.picture;
  },
  background_clear: () => {
    backdropPicture = null;
  },
  background_fetch: async (a: { url: string }) => {
    await delay(150);
    let link: URL;
    try {
      link = new URL(a.url.trim());
    } catch {
      throw { code: "invalid", message: "That is not a link." };
    }
    if (link.protocol !== "https:") throw { code: "invalid", message: "The link has to start with https://" };
    if (link.hostname === "down.example.org") throw { code: "network", message: "The picture could not be fetched from down.example.org: the site did not answer." };
    if (!/\.(png|jpe?g|webp|gif|avif|bmp)$/i.test(link.pathname)) {
      throw { code: "invalid", message: "That link does not lead to a picture (JPEG, PNG, WebP, GIF, AVIF or BMP). A page that shows a picture is not the picture itself." };
    }
    // Wider than DCMM keeps, so the interface has to make it smaller.
    return samplePicture(3200, 40, "image/png");
  },
  read_autoexec: () => autoexec,
  // ?oldgame: an installed game that lacks two of the library's commands; ?nodlls: files that cannot be read.
  console_known: async (a: { names: string[] }): Promise<ConsoleKnown> => {
    await delay(120);
    consoleQueries.push([...a.names]);
    const rules = { refused: a.names.filter((n) => ["r_shadows", "r_drawskybox"].includes(n)), saved: a.names.filter((n) => ["fps_max", "cl_ragdoll_limit"].includes(n)) };
    if (params.has("nodlls")) return { checked: false, build: null, buildDate: null, missing: [], ...rules };
    const gone = params.has("oldgame") ? ["zoom_sensitivity_ratio", "citadel_shop_hide_empty_tiers"] : [];
    return { checked: true, build: params.has("oldgame") ? "6916" : "6942", buildDate: params.has("oldgame") ? "Dec 20 2026" : "Dec 22 2026", missing: a.names.filter((n) => gone.includes(n) || n.startsWith("r_gone") || n === "-windowed"), ...rules };
  },
  autoexec_maps: () => [...autoexec.userContent.matchAll(/^map (\S+)/gm)].map((m) => m[1]),
  autoexec_maps_off: () => {
    autoexec = { ...autoexec, userContent: autoexec.userContent.replace(/^(map \S+)/gm, "// $1 (switched off by DCMM)") };
    return autoexec;
  },
  save_autoexec: (a: { content: string }) => {
    autoexec = { ...autoexec, exists: true, userContent: a.content.trim() };
    return autoexec;
  },
  crosshair_view: () => crosshairView(),
  apply_crosshair: (a: { crosshair: Crosshair }) => chooseCrosshair(a.crosshair),
  remove_crosshair: () => chooseCrosshair(null),
  crosshair_code: (a: { crosshair: Crosshair }) => crosshairCode(a.crosshair),
  parse_crosshair: (a: { code: string }) => parseCrosshair(a.code),

  community_servers: async (): Promise<CommunityServer[]> => {
    await delay(300);
    if (params.has("nocommunity")) throw { code: "network", message: "api.deadworks.net answered with HTTP 503." };
    return communityServers;
  },
  server_address: (a: { text: string }) => {
    const address = bareAddress(a.text);
    if (/^(https:\/\/)?gist\.github\.com\//.test(address)) return address.replace(/^(https:\/\/)?/, "https://").replace(/#.*$/, "");
    if (isCard(address) && !address.startsWith("https://")) throw { code: "invalid", message: `"${address}" cannot be the address of a server card: it has to begin with https://.` };
    if (isCard(address) || isRelay(address)) return address;
    if (/^\[[AG]:\d/.test(address)) throw { code: "invalid", message: `"${address}" is not a server's Steam address. One looks like [A:1:3481551874:53236], with nothing before or after it.` };
    if (address.startsWith("[U:")) throw { code: "invalid", message: `"${address}" is the Steam ID of a player, not the address of a server. A server's looks like [A:1:3481551874:53236].` };
    if (/^(\[[0-9a-f.]*:[0-9a-f:.]*\]|[\w.-]+)(:\d+)?$/i.test(address)) return address;
    throw { code: "invalid", message: `"${address}" is not the address of a server. One looks like 203.0.113.10:27015 or play.example.com.` };
  },
  server_card: async (a: { address: string }): Promise<ServerCard> => {
    await delay(150);
    cardsRead.push(a.address);
    return readCard(a.address);
  },
  close_for_server: async () => {
    await delay(300);
    gameRunning = false;
    return null;
  },
  query_servers: async (a: { addresses: string[]; fresh: boolean }): Promise<ServerStatus[]> => {
    await delay(500);
    askedServers.push(...a.addresses);
    return a.addresses.map((address, i): ServerStatus => {
      if (isCard(address)) {
        try {
          return { address, online: false, pingMs: null, info: null, card: readCard(address), error: null };
        } catch (e) {
          return { address, online: false, pingMs: null, info: null, card: null, error: (e as { message: string }).message };
        }
      }
      const listed = communityServers.findIndex((s) => s.askedAt === address);
      if (listed >= 0) {
        const s = communityServers[listed];
        // One of them does not answer, and one asks for a password.
        if (listed === 5 || s.atHome) return { address, online: false, pingMs: null, info: null, card: null, error: "no reply (offline, or queries are blocked)" };
        return { address, online: true, pingMs: [48, 131, 22, 210, 96, 0, 65, 174][listed] ?? 80, info: { name: s.name, map: s.map, folder: "citadel", game: "Deadlock", players: s.players, maxPlayers: s.maxPlayers, bots: s.bots, password: listed === 3, vac: false, version: "6.7.1", keywords: null }, card: null, error: null };
      }
      if (address.startsWith("198.")) return { address, online: false, pingMs: null, info: null, card: null, error: "no reply (offline, or queries are blocked)" };
      // The address says the map: "jump.example.com" plays one nobody has, "arena..." the one of ?mapmod.
      const map = address.startsWith("jump.") ? "maps/dl_jump_school" : address.startsWith("arena.") ? "rooftop_arena" : i === 0 ? "dl_midtown" : "dl_practice";
      return { address, online: true, pingMs: 24 + i * 31, info: { name: i === 0 ? "Friday Night Customs | 6v6 | no rules" : "Practice Range EU", map, folder: "citadel", game: "Deadlock", players: i === 0 ? 9 : 2, maxPlayers: 12, bots: i === 0 ? 0 : 4, password: i === 1, vac: false, version: "6.7.1", keywords: null }, card: null, error: null };
    });
  },
  perf_outside: async (a: { keep: boolean }) => {
    await delay(120);
    if (a.keep && perfOutside) {
      const kept = (await commands.perf_add!({ config: { name: "My changes of 26 December 2026", settings: perfOutside.settings, engine: perfOutside.engine } })) as PerfConfig;
      if (!perfActive) perfActive = kept.id;
    }
    perfOutside = null;
    return gameRunning ? perfView() : perfSync();
  },
  perf_state: async () => {
    await delay(100);
    // Closing the pretend game writes what waited, as the real watch does.
    return perfWaits && !gameRunning ? perfSync() : perfView();
  },
  perf_read: (a: { text: string }) => perfReview(a.text),
  perf_read_file: (a: { path: string }): PerfChoice[] => {
    if (/\.(zip|7z|rar)$/i.test(a.path)) return perfArchive();
    const one = (review: PerfReview): PerfChoice[] => [{ file: a.path.split("\\").pop() ?? a.path, videoFile: null, sameAs: null, ...review }];
    if (/video\.txt$/i.test(a.path)) return one(perfReview('"video.cfg"\n{\n"setting.defaultres" "800"\n"setting.r_citadel_shadow_quality" "0"\n"setting.mat_viewportscale" "0.6"\n"setting.r_shadows" "0"\n"setting.r_post_bloom" "0"\n}\n'));
    if (!/\.(gi|cfg|txt|vcfg)$/i.test(a.path)) throw { code: "invalid", message: "Choose a gameinfo.gi, a .cfg or a .txt file." };
    return one(perfReview('ConVars\n{\n"r_shadows" "0"\n"fps_max" "165"\n}\n'));
  },
  perf_read_gb: async (a: { fileId: number; fileName: string }) => {
    await delay(150);
    // The second file of a page has no config in it.
    if (a.fileId >= 30_000) throw { code: "invalid", message: "There is no performance config in it: no gameinfo.gi, .cfg or video.txt." };
    return perfArchive();
  },
  perf_add: (a: { config: Partial<PerfConfig> }) => {
    const config: PerfConfig = { name: "", author: null, page: null, settings: [], engine: [], engineOn: false, video: [], videoOn: false, off: [], came: {}, ...a.config, id: `perf-${perfConfigs.length}-${Date.now().toString(36)}`, addedAt: now() };
    perfNote("added", config);
    perfConfigs = [config, ...perfConfigs];
    return config;
  },
  perf_change: (a: { id: string; change: PerfChange }) => {
    const before = perfNeed(a.id);
    const after: PerfConfig = { ...before, ...a.change, author: a.change.author === undefined ? before.author : a.change.author || null };
    const old = new Map(before.settings.map((s) => [s.name, s.value]));
    after.came = Object.fromEntries(after.settings.flatMap((s) => {
      const first = before.came[s.name] ?? old.get(s.name);
      return first !== undefined && first !== s.value ? [[s.name, first]] : [];
    }));
    perfNote("changed", before, perfDiffs(before, after));
    perfConfigs = perfConfigs.map((c) => (c.id === a.id ? after : c));
    return perfSync();
  },
  perf_remove: (a: { id: string }) => {
    perfNote("removed", perfNeed(a.id));
    perfConfigs = perfConfigs.filter((c) => c.id !== a.id);
    if (perfActive === a.id) perfActive = null;
    return perfSync();
  },
  perf_use: async (a: { id: string | null }) => {
    const was = perfActive;
    if (a.id !== was) perfNote(a.id ? "used" : "turnedOff", perfNeed(a.id ?? was ?? ""));
    perfActive = a.id;
    await delay(150);
    return perfSync();
  },
  perf_history: (): PerfStep[] =>
    perfPast
      .map(({ step, config }) => {
        const kept = perfConfigs.find((c) => c.id === config.id);
        return { ...step, kept: !!kept, same: !!kept && perfDiffs(kept, config).length === 0 };
      })
      .reverse(),
  perf_undo: () => {
    const last = perfPast.pop();
    if (!last) throw { code: "invalid", message: "There is nothing to undo." };
    const { step, config, place, active } = last;
    if (step.done === "added") perfConfigs = perfConfigs.filter((c) => c.id !== config.id);
    if (step.done === "changed") perfConfigs = perfConfigs.map((c) => (c.id === config.id ? config : c));
    if (step.done === "removed") perfConfigs = [...perfConfigs.slice(0, place), config, ...perfConfigs.slice(place)];
    if (step.done !== "changed") perfActive = active;
    return perfSync();
  },
  perf_back: (a: { step: string }) => {
    const past = perfPast.find((p) => p.step.id === a.step);
    if (!past) throw { code: "invalid", message: "This step is no longer in the history." };
    const now = perfConfigs.find((c) => c.id === past.config.id);
    if (now) {
      const after = { ...past.config, name: now.name, author: now.author };
      perfNote("changed", now, perfDiffs(now, after));
      perfConfigs = perfConfigs.map((c) => (c.id === now.id ? after : c));
    } else {
      perfNote("added", past.config);
      perfConfigs = [...perfConfigs.slice(0, past.place), past.config, ...perfConfigs.slice(past.place)];
    }
    return perfSync();
  },
  perf_video_own: () => [...gameVideo].map(([name, value]) => ({ name, value })),
  perf_video_answer: (a: { names: string[]; keep: boolean }) => {
    for (const name of a.names) {
      const o = videoOurs.get(name);
      if (o) videoOurs.set(name, a.keep ? { ...o, kept: true } : { ...o, value: gameVideo.get(name) ?? "" });
    }
    return perfSync();
  },
  perf_video_restore: () => {
    if (!videoSaved) throw { code: "invalid", message: "There is no copy of your video settings to put back." };
    const chosen = perfConfigs.find((c) => c.id === perfActive);
    if (chosen) perfConfigs = perfConfigs.map((c) => (c.id === chosen.id ? { ...c, videoOn: false } : c));
    gameVideo.clear();
    for (const [name, value] of videoSaved.copy) gameVideo.set(name, value);
    videoOurs = new Map();
    videoSaved = null;
    return perfSync();
  },
  perf_again: () => perfSync(),
  perf_rows: (a: { id: string }) => perfRowsOf(perfNeed(a.id)),
  perf_text: (a: { id: string }) => `// ${perfNeed(a.id).name}\nConVars\n{\n${perfOn(perfNeed(a.id)).map((s) => `\t"${s.name}"\t"${s.value}"\n`).join("")}}\n`,
  connect_server: (a: { address: string; password: string | null; withMods: boolean; files: boolean; askedAt: string }) => {
    if (isRelay(a.address) && a.password && /[\s"';]|^[+-]/.test(a.password)) throw { code: "invalid", message: "DCMM cannot hand this password to Deadlock: no spaces, quotes or semicolons may be in it, and no + or - at its beginning. Type it into the game's console instead (F7), or ask the host for another one." };
    joinPasswords.push(a.password);
    joined.push(`${a.address}${a.withMods ? " with mods" : ""}${a.files ? " with files" : ""}`);
    return null;
  },
  servers_of_other_versions: async (a: { addresses: string[] }) => {
    await delay(150);
    return a.addresses.filter((s) => serverNeeds[s]?.files.some((f) => f.state === "otherGame"));
  },
  forget_server: (a: { address: string }) => {
    forgotten.push(a.address);
    return null;
  },
  server_needs: async (a: { address: string }): Promise<ServerNeeds | null> => {
    askedServers.push(a.address);
    await delay(200);
    return structuredClone(serverNeeds[a.address] ?? null);
  },
  fetch_server_files: async (a: { address: string; anyway: string[] }) => {
    serverFetchStopped = false;
    const wanted = serverNeeds[a.address].files.filter((f) => f.offered && (f.state === "missing" || f.state === "older"));
    for (const [index, file] of wanted.entries()) {
      const total = Math.round((file.size ?? 300_000) / 3);
      for (const part of [0, 0.4, 0.8, 1]) {
        emit("servers://progress", { address: a.address, name: file.name, index, count: wanted.length, received: Math.round(total * part), total, step: part === 1 ? "unpack" : "download" });
        await delay(params.has("slowfiles") ? 900 : 120);
        if (serverFetchStopped) throw { code: "cancelled", message: "Cancelled." };
      }
      if (file.name === "jump_signs" && !a.anyway.includes(file.name)) throw { code: "mismatch", message: "jump_signs is another build than the one the server runs" };
      file.state = "here";
    }
    return null;
  },
  cancel_server_files: () => {
    serverFetchStopped = true;
    return null;
  },
  server_files_kept: () => {
    const kept = Object.values(serverNeeds).flatMap((n) => n.files.filter((f) => f.state === "here" && f.size !== null));
    return { files: kept.length, bytes: kept.reduce((sum, f) => sum + (f.size ?? 0), 0) };
  },
  clear_server_files: () => {
    const kept = Object.values(serverNeeds).flatMap((n) => n.files.filter((f) => f.state === "here"));
    for (const f of kept) f.state = "missing";
    return kept.length;
  },
  playable_maps: () => ({ stock: ["dl_hideout", "dl_midtown", "dl_practice", "start"], mods: mods.filter((m) => m.kind === "map").map((m) => ({ map: "rooftop_arena", modId: m.id })) }),
  server_players: async (a: { address: string }) => {
    await delay(200);
    if (a.address.startsWith("arena.")) throw { code: "network", message: "The players could not be asked for: no reply (offline, or queries are blocked)." };
    return [
      { name: "nightowl", score: 14, seconds: 4210 },
      { name: "Émile", score: 9, seconds: 812 },
      { name: "", score: 0, seconds: 4 },
    ];
  },
  get_heroes: () => heroList,
  get_hero_stats: async (a: { days: number; minBadge: number | null }) => {
    await delay(350);
    return heroStats(a.days, a.minBadge);
  },
  // Every hero wins half of the time here, a little more or less by its id,
  // and two of them a little more or less together.
  party_rate: async (a: { offers: number[][] }): Promise<PartyRating> => {
    await delay(200);
    const share = (l: number[]) => 0.5 + l.reduce((n, h, i) => n + (rand(h * 7) - 0.5) * 0.06 + l.slice(i + 1).reduce((m, o) => m + (rand(h * o) - 0.5) * 0.08, 0), 0);
    const lineups = (offers: number[][]) => offers.filter((o) => o.length > 0).reduce<number[][]>((out, o) => out.flatMap((l) => o.filter((h) => !l.includes(h)).map((h) => [...l, h])), [[]]);
    const usual = (offers: number[][]) => {
      const all = lineups(offers);
      return all.length === 0 ? null : all.reduce((n, l) => n + share(l), 0) / all.length;
    };
    const now = usual(a.offers);
    const found = lineups(a.offers).map((heroes) => ({ heroes, share: share(heroes), matches: heroes.length === 2 ? 1000 + Math.floor(rand(heroes[0] * heroes[1]) * 9000) : null }));
    const advice = a.offers.flatMap((o, player) => {
      if (o.length === 0 || now === null) return [];
      const swap = (next: number[]) => a.offers.map((x, i) => (i === player ? next : x));
      const gone: (number | null)[] = o.length < 3 ? [null] : o;
      const free = heroList.filter((h) => !o.includes(h.id));
      const changes = free.flatMap((h) => gone.map((insteadOf) => ({ player, insteadOf, hero: h.id, adds: (usual(swap(insteadOf === null ? [...o, h.id] : o.map((x) => (x === insteadOf ? h.id : x)))) ?? 0) - now })));
      return changes.sort((x, y) => y.adds - x.adds).slice(0, 1).filter((c) => c.adds >= 0.005);
    });
    return { lineups: found.sort((x, y) => y.share - x.share), usual: now, advice };
  },
  get_patches: () => patches,
};

/** ?latency=400: answers take up to so many ms, and come in another order than
 *  they were asked for. ?flaky=15: so many of a hundred fail. ?seed=2 rolls
 *  other dice. For finding out what a slow or broken PC does to the pages. */
const latency = Number(params.get("latency") ?? 0);
const flaky = Number(params.get("flaky") ?? 0);
let dice = Number(params.get("seed") ?? 1) * 48_271;
const roll = () => {
  dice = (dice * 16_807) % 2_147_483_647;
  return dice / 2_147_483_647;
};
/** Without these there is no page at all. */
const SURE = /^bootstrap$/;

export async function mockInvoke<T>(command: string, args: Record<string, unknown> | Uint8Array = {}): Promise<T> {
  const handler = commands[command];
  if (!handler) throw { code: "internal", message: `preview backend has no command "${command}"` };
  await delay(latency > 0 ? 5 + roll() * latency : 30);
  // ?slowsave: a busy disk; with a number: how many milliseconds it takes.
  if (params.has("slowsave") && /^(save_|network_save|patch_mod)/.test(command)) await delay(Number(params.get("slowsave")) || 700);
  // ?stuck=<command>: one that never answers.
  if (params.get("stuck") === command) await new Promise(() => {});
  if (flaky > 0 && !SURE.test(command) && roll() * 100 < flaky) throw { code: "network", message: `Preview: ${command} failed on purpose` };
  const result = await handler(args as Args);
  return (result === undefined ? null : structuredClone(result)) as T;
}
