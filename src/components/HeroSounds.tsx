// Sounds of your own for a hero: what is heard with each ability, the
// weapon, the steps and the voice. Any of them can be another sound or
// silent, and all of them become one mod that can be changed later.

import { AudioLines, FolderOpen, Play, RotateCcw, Save, Search, Square, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { coverOf } from "../lib/heroPictures";
import { decode, gainOf, loudness, louder, outline, packSounds, Player, secondsOf, withChannels, type Clip } from "../lib/heroSounds";
import { logger } from "../lib/log";
import { readPref, writePref } from "../lib/prefs";
import type { HeroSoundList, InstalledMod, SoundChoice, SoundEvent } from "../lib/types";
import { useApp } from "../store/app";
import type { SoundsTarget } from "../store/state";
import { Badge, Button, Modal, Notice, Spinner } from "./ui";

/** Larger files are refused before they fill the memory. */
const MAX_FILE = 100 * 1024 * 1024;
/** Rows drawn at once; a hero has about a thousand voice lines. */
const ROWS = 120;
/** Decoded sounds of the game that are kept. */
const KEPT = 40;

type Own = Extract<SoundChoice, { kind: "own" }>;
/** What is heard for one of the game's sounds: the game's own, another one, nothing. */
type State = "stock" | "own" | "silent";

interface Heard {
  clip: Clip;
  looped: boolean;
  /** How many channels the game's sound has. */
  places: number;
}

export function HeroSounds() {
  const target = useApp((s) => s.sounding);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === s.sounding?.modId)) ?? null;
  if (!target || (target.modId && !mod)) return null;
  return <SoundsWindow key={target.modId ?? target.hero} target={target} mod={mod} />;
}

const time = (seconds: number) => (seconds >= 60 ? `${Math.floor(seconds / 60)}:${String(Math.round(seconds % 60)).padStart(2, "0")} min` : `${seconds.toFixed(1)} s`);
const signed = (v: number) => `${v > 0 ? "+" : v < 0 ? "−" : ""}${Math.abs(v)} dB`;

/** How loud a sound is from its beginning to its end. `longest`: how many seconds the whole width stands for. */
function Wave({ clip, gain, longest, own }: { clip: Clip; gain: number; longest: number; own: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current;
    const pen = c?.getContext("2d");
    if (!c || !pen) return;
    const [w, h] = [288, 36];
    c.width = w;
    c.height = h;
    pen.fillStyle = getComputedStyle(c).color;
    const bars = Math.max(1, Math.round(((w / 3) * secondsOf(clip)) / Math.max(longest, 0.01)));
    outline(clip, bars).forEach((v, i) => {
      const tall = Math.max(1, Math.min(1, v * gain) * h);
      pen.fillRect(i * 3, (h - tall) / 2, 2, tall);
    });
  }, [clip, gain, longest]);
  return <canvas ref={canvas} className={`snd-wave${own ? " own" : ""}`} aria-hidden />;
}

/** A picture for the library: the hero's card with a note beside it. */
async function soundCover(hero: string): Promise<string | null> {
  try {
    const card = (await api.heroPictures(hero, null)).find((p) => p.kind === "card");
    if (!card) return null;
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [Math.round(card.width * 1.7), card.height];
    const pen = canvas.getContext("2d")!;
    pen.putImageData(new ImageData(card.pixels, card.width, card.height), 0, 0);
    pen.fillStyle = "#e8e3d5";
    const [left, middle] = [card.width * 1.05, card.height / 2];
    [0.22, 0.5, 0.9, 0.62, 1, 0.4, 0.7, 0.28, 0.14].forEach((v, i) => pen.fillRect(left + i * 19, middle - (v * card.height) / 4, 10, (v * card.height) / 2));
    return coverOf(canvas);
  } catch (e) {
    logger.debug(`sounds: no cover could be made for ${hero}: ${e instanceof Error ? e.message : String(e)}`);
    return null;
  }
}

function SoundsWindow({ target, mod }: { target: SoundsTarget; mod: InstalledMod | null }) {
  const { hero } = target;
  const show = useApp((s) => s.showSounds);
  const showInstalled = useApp((s) => s.showInstalled);
  const ask = useApp((s) => s.ask);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const saving = useApp((s) => s.busy.sounds);
  const id = mod?.id ?? null;
  const [listed, setListed] = useState<HeroSoundList | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [group, setGroup] = useState("");
  const [open, setOpen] = useState<SoundEvent | null>(null);
  const [query, setQuery] = useState("");
  const [rows, setRows] = useState(ROWS);
  const [choices, setChoices] = useState<Map<string, SoundChoice>>(new Map());
  const [name, setName] = useState(mod?.name ?? `${hero}: my sounds`);
  const [volume, setVolume] = useState(() => Number(readPref("soundVolume") ?? 0.6));
  const [playing, setPlaying] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const file = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let current = true;
    api
      .heroSounds(hero, id)
      .then((found) => {
        if (!current) return;
        logger.info(`sounds: ${found.groups.reduce((n, g) => n + g.events.length, 0)} of ${hero} in ${found.groups.length} groups, ${found.own.length} from the mod`);
        setListed(found);
        // A mod opens where its first sound is.
        const mine = new Set(found.own.map((o) => o.path));
        const first = found.groups.find((g) => g.events.some((e) => e.files.some((f) => mine.has(f)))) ?? found.groups[0];
        setGroup(first?.id ?? "");
        setOpen(first?.events.find((e) => e.files.some((f) => mine.has(f))) ?? first?.events[0] ?? null);
      })
      .catch((e: Error) => {
        logger.warn(`sounds: those of ${hero} could not be listed`, e);
        if (current) setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [hero, id]);

  // -- hearing --------------------------------------------------------------

  const player = useRef<Player | null>(null);
  useEffect(() => {
    const p = (player.current = new Player());
    return () => p.close();
  }, []);
  const kept = useRef(new Map<string, Promise<Heard>>());
  /** A sound of the game, or (`mine`) the one the mod has in its place. */
  const hear = useCallback(
    (path: string, mine: boolean) => {
      const key = `${mine ? "mod" : "game"} ${path}`;
      const known = kept.current.get(key);
      if (known) return known;
      const read = api.heroSound(hero, mine ? id : null, path).then(async (s) => ({ clip: await decode(s.audio, path), looped: s.looped, places: Math.min(2, s.channels) }));
      kept.current.set(key, read);
      read.catch(() => kept.current.delete(key));
      const oldest = kept.current.keys().next().value;
      if (kept.current.size > KEPT && oldest) kept.current.delete(oldest);
      return read;
    },
    [hero, id],
  );
  const asked = useRef<string | null>(null);
  const stop = () => {
    asked.current = null;
    player.current?.stop();
    setPlaying(null);
  };
  const play = async (key: string, get: () => Promise<{ channels: Float32Array<ArrayBuffer>[]; looped: boolean }>) => {
    if (playing === key) return stop();
    asked.current = key;
    setPlaying(key);
    try {
      const sound = await get();
      if (asked.current !== key) return;
      await player.current?.play(sound.channels, sound.looped, volume, () => setPlaying((now) => (now === key ? null : now)));
    } catch (e) {
      logger.warn("sounds: one could not be played", e);
      if (asked.current === key) setPlaying(null);
      toast("error", "This sound could not be played.");
    }
  };
  const playStock = (path: string) => void play(`game ${path}`, async () => {
    const s = await hear(path, false);
    return { channels: s.clip.channels, looped: s.looped };
  });
  const playOwn = (path: string, choice: Own) => void play(`own ${path}`, async () => {
    // quiet: `play` says why a sound cannot be heard; this one only asks whether it repeats.
    const looped = await hear(path, false).then((s) => s.looped, () => false);
    return { channels: louder(withChannels(choice.clip.channels, choice.places), gainOf(choice)), looped };
  });

  // -- what is chosen -------------------------------------------------------

  const own = useMemo(() => new Map((listed?.own ?? []).map((o) => [o.path, o])), [listed]);
  const stateOf = useCallback(
    (path: string): State => {
      const choice = choices.get(path);
      if (choice) return choice.kind;
      const mine = own.get(path);
      return !mine ? "stock" : mine.muted ? "silent" : "own";
    },
    [choices, own],
  );
  /** The same for something with several sounds; "some" when they differ. */
  const rowState = (e: SoundEvent): State | "some" => {
    const first = stateOf(e.files[0]!);
    return e.files.every((f) => stateOf(f) === first) ? first : "some";
  };
  const change = (files: string[], to: (path: string, i: number) => SoundChoice | null) =>
    setChoices((all) => {
      const next = new Map(all);
      files.forEach((path, i) => {
        const choice = to(path, i);
        if (choice) next.set(path, choice);
        else next.delete(path);
      });
      return next;
    });
  const silence = (files: string[]) => change(files, (path) => (own.get(path)?.muted ? null : { kind: "silent" }));
  const back = (files: string[]) => change(files, (path) => (own.has(path) ? { kind: "stock" } : null));
  const choose = async (files: File[], event: SoundEvent) => {
    setReading(true);
    try {
      const clips: Clip[] = [];
      for (const f of files) {
        if (f.size > MAX_FILE) throw new Error("The file is larger than 100 MB.");
        clips.push(await decode(await f.arrayBuffer(), f.name).catch((e: Error) => Promise.reject(/^(There|This)/.test(e.message) ? e : new Error(`${f.name} could not be read as a sound.`))));
      }
      const stock = await hear(event.files[0]!, false).catch(() => null);
      const heard = stock ? loudness(stock.clip.channels) : -Infinity;
      logger.info(`sounds: ${clips.map((c) => `${secondsOf(c).toFixed(1)} s, ${plural(c.channels.length, "channel")}`).join("; ")} chosen for ${event.files[0]} (${event.files.length})`);
      change(event.files, (_, i) => ({ kind: "own", clip: clips[i % clips.length]!, volume: 0, match: Number.isFinite(heard), reference: Number.isFinite(heard) ? heard : null, places: stock?.places ?? 2 }));
      stop();
    } catch (e) {
      logger.warn("sounds: a file could not be used", e);
      toast("error", e instanceof Error ? e.message : "This file could not be read as a sound.");
    } finally {
      setReading(false);
    }
  };

  const changes = choices.size;
  const all = useMemo(() => new Set([...own.keys(), ...choices.keys()]), [own, choices]);
  const count = (state: State) => [...all].filter((p) => stateOf(p) === state).length;
  const [mine, silent] = [count("own"), count("silent")];

  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const wanted = (e: SoundEvent) => {
    const text = `${e.name} ${e.text ?? ""} ${e.files[0]}`.toLowerCase();
    return words.every((w) => text.includes(w));
  };
  const found = (listed?.groups ?? []).map((g) => ({ ...g, hits: words.length > 0 ? g.events.filter(wanted) : g.events }));
  const at = found.find((g) => g.id === group && g.hits.length > 0) ?? found.find((g) => g.hits.length > 0);
  // What a button for the whole list is about: it leaves the player's own sounds alone.
  const files = [...new Set(at?.hits.flatMap((e) => e.files) ?? [])];
  const audible = files.filter((f) => stateOf(f) === "stock");
  const quiet = files.filter((f) => stateOf(f) === "silent");

  const close = async () => {
    if (changes > 0 && !(await ask({ title: "Close without saving?", message: "The sounds you chose are not saved and will be lost.", confirmLabel: "Close", danger: true }))) return;
    show(null);
  };
  const save = async () => {
    stop();
    const made = await run("sounds", async () => {
      const cover = mod?.thumbnail ? null : await soundCover(hero);
      // Long sounds take a moment to work out: the button shows it first.
      await new Promise((done) => setTimeout(done, 40));
      const drop = [...choices].filter(([, c]) => c.kind === "stock").map(([path]) => path);
      return api.saveHeroSounds(packSounds({ hero, name: name.trim(), cover, replace: id, drop }, choices));
    });
    if (!made) return;
    logger.info(`sounds: "${made.name}" (${made.id}) ${id ? "was changed" : "was made"}: ${mine} of the player's, ${silent} silent`);
    const action = { label: "Open", run: () => showInstalled(made.id) };
    if (id) toast("success", `"${made.name}" has its new sounds`, action);
    else if (made.held) toast("info", `"${made.name}" was made and is switched on when Deadlock closes`, action);
    else toast("success", `"${made.name}" was made and is switched ${made.on ? "on" : "off"}`, action);
    show(null);
  };

  const badge = (state: State | "some") => (state === "own" ? <Badge tone="accent">Yours</Badge> : state === "silent" ? <Badge>Silent</Badge> : state === "some" ? <Badge tone="accent">Some yours</Badge> : null);
  /** Which of several sounds a row plays next, as the game does. */
  const turn = useRef(new Map<string, number>());
  const playRow = (e: SoundEvent) => {
    const key = `row ${e.files.join()}`;
    if (playing === key) return stop();
    const next = turn.current.get(key) ?? 0;
    turn.current.set(key, next + 1);
    const path = e.files[next % e.files.length]!;
    const choice = choices.get(path);
    void play(key, async () => {
      if (choice?.kind === "own") return { channels: louder(withChannels(choice.clip.channels, choice.places), gainOf(choice)), looped: false };
      const s = await hear(path, stateOf(path) === "own");
      return { channels: s.clip.channels, looped: s.looped };
    });
  };

  return (
    <Modal
      size="xl"
      title={`Sounds of ${hero}`}
      onClose={() => void close()}
      footer={
        <form
          className="row grow pics-save"
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
        >
          <input className="input grow" aria-label="Name of the mod" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
          <span className="faint small">
            {mine + silent > 0 ? [mine > 0 && `${mine} of your own`, silent > 0 && `${silent} silent`].filter(Boolean).join(", ") : changes > 0 ? "None would be left: remove the mod instead." : "Nothing is chosen yet."}
          </span>
          <Button type="submit" variant="primary" icon={<Save size={15} aria-hidden />} busy={saving} disabled={!name.trim() || mine + silent === 0 || (changes === 0 && name.trim() === mod?.name) || (changes === 0 && !mod)}>
            {mod ? "Save the sounds" : "Save as a mod"}
          </Button>
        </form>
      }
    >
      {problem ? (
        <Notice tone="danger">The sounds of {hero} could not be found: {problem}</Notice>
      ) : !listed ? (
        <div className="preview-wait">
          <Spinner label="Looking for the hero's sounds…" />
        </div>
      ) : (
        <div className="snd">
          <nav className="snd-groups" aria-label="Kinds of sounds">
            {found.map((g) => {
              const changed = g.events.filter((e) => rowState(e) !== "stock").length;
              return (
                <button
                  key={g.id}
                  type="button"
                  className={g.id === at?.id ? "active" : ""}
                  aria-current={g.id === at?.id}
                  disabled={g.hits.length === 0}
                  onClick={() => {
                    setGroup(g.id);
                    setRows(ROWS);
                    setOpen(g.hits[0] ?? null);
                  }}
                >
                  <span className="grow">{g.name}</span>
                  {changed > 0 && <span className="snd-changed" title={`${changed} changed`} />}
                  <span className="faint small">{g.hits.length}</span>
                </button>
              );
            })}
          </nav>
          <div className="snd-middle">
            <div className="row">
              <div className="search-box grow">
                <Search size={14} aria-hidden />
                <input
                  className="input"
                  type="search"
                  placeholder="Name, or what is said"
                  aria-label="Search the sounds"
                  value={query}
                  onChange={(e) => {
                    setQuery(e.target.value);
                    setRows(ROWS);
                  }}
                />
              </div>
              {audible.length > 0 ? (
                <Button size="sm" icon={<VolumeX size={14} aria-hidden />} title="Everything in this list, except what is yours" onClick={() => silence(audible)}>
                  Silence {audible.length < files.length ? "the others" : "all"}
                </Button>
              ) : (
                quiet.length > 0 && (
                  <Button size="sm" icon={<RotateCcw size={14} aria-hidden />} onClick={() => back(quiet)}>
                    Let them be heard
                  </Button>
                )
              )}
            </div>
            {at ? (
              <ul className="snd-list" aria-label={at.name}>
                {at.hits.slice(0, rows).map((e) => {
                  const state = rowState(e);
                  const now = playing === `row ${e.files.join()}`;
                  return (
                    <li key={`${e.name} ${e.files[0]}`} className={open === e ? "active" : ""}>
                      <button type="button" className={`mini${now ? " accent" : ""}`} aria-label={`${now ? "Stop" : "Play"} ${e.name}`} disabled={state === "silent"} onClick={() => playRow(e)}>
                        {now ? <Square size={13} aria-hidden /> : <Play size={14} aria-hidden />}
                      </button>
                      <button type="button" className="snd-row" aria-pressed={open === e} onClick={() => setOpen(e)}>
                        <span className="grow">
                          <strong>{e.name}</strong>
                          {e.text && <span className="muted small">“{e.text}”</span>}
                        </span>
                        {badge(state)}
                        <span className="faint small">
                          {e.files.length > 1 && `${e.files.length} × `}
                          {e.seconds > 0 && time(e.seconds)}
                        </span>
                      </button>
                    </li>
                  );
                })}
                {at.hits.length > rows && (
                  <li className="snd-more">
                    <Button size="sm" onClick={() => setRows((n) => n + 400)}>
                      Show more ({at.hits.length - rows} left)
                    </Button>
                  </li>
                )}
              </ul>
            ) : (
              <p className="faint">Nothing of {hero} is called that.</p>
            )}
          </div>
          {open && (
            <Details
              key={open.files.join()}
              event={open}
              state={rowState(open)}
              choices={choices}
              hear={hear}
              playing={playing}
              onStock={playStock}
              onOwn={playOwn}
              onMine={(path) => void play(`own ${path}`, async () => hear(path, true).then((s) => ({ channels: s.clip.channels, looped: s.looped })))}
              hasMine={open.files.some((f) => own.has(f))}
              reading={reading}
              onChoose={() => file.current?.click()}
              onSilence={() => {
                stop();
                silence(open.files);
              }}
              onBack={() => {
                stop();
                back(open.files);
              }}
              onUndo={() => {
                stop();
                change(open.files, () => null);
              }}
              onSet={(set) =>
                change(open.files, (path) => {
                  const now = choices.get(path);
                  return now?.kind === "own" ? { ...now, ...set } : (now ?? null);
                })
              }
            >
              <label className="snd-volume small">
                <Volume2 size={14} aria-hidden />
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  aria-label="How loud DCMM plays them"
                  title="How loud DCMM plays them"
                  value={volume}
                  onChange={(e) => {
                    const next = Number(e.target.value);
                    setVolume(next);
                    player.current?.setVolume(next);
                    writePref("soundVolume", String(next));
                  }}
                />
              </label>
            </Details>
          )}
          <input
            ref={file}
            type="file"
            accept="audio/*,.mp3,.wav,.ogg,.opus,.flac,.m4a"
            multiple
            hidden
            aria-label="Sound files"
            onChange={(e) => {
              const picked = [...(e.target.files ?? [])];
              e.target.value = "";
              if (picked.length > 0 && open) void choose(picked, open);
            }}
          />
        </div>
      )}
    </Modal>
  );
}

interface DetailsProps {
  event: SoundEvent;
  state: State | "some";
  choices: Map<string, SoundChoice>;
  hear: (path: string, mine: boolean) => Promise<Heard>;
  playing: string | null;
  onStock: (path: string) => void;
  onOwn: (path: string, choice: Own) => void;
  /** Plays the one the mod has. */
  onMine: (path: string) => void;
  hasMine: boolean;
  reading: boolean;
  onChoose: () => void;
  onSilence: () => void;
  onBack: () => void;
  onUndo: () => void;
  onSet: (set: Partial<Pick<Own, "volume" | "match">>) => void;
  children: React.ReactNode;
}

/** What is known about one of them, and what can be done with it. */
function Details({ event, state, choices, hear, playing, onStock, onOwn, onMine, hasMine, reading, onChoose, onSilence, onBack, onUndo, onSet, children }: DetailsProps) {
  const [stock, setStock] = useState<Heard | null>(null);
  const [failed, setFailed] = useState(false);
  const first = event.files[0]!;
  useEffect(() => {
    let current = true;
    hear(first, false)
      .then((s) => current && setStock(s))
      .catch((e) => {
        logger.warn(`sounds: ${first} could not be read`, e);
        if (current) setFailed(true);
      });
    return () => {
      current = false;
    };
  }, [first, hear]);

  const chosen = event.files.flatMap((path) => {
    const c = choices.get(path);
    return c?.kind === "own" ? [{ path, choice: c }] : [];
  });
  // Several places can have the same sound: it is listed once.
  const clips = chosen.filter((c, i) => chosen.findIndex((o) => o.choice.clip === c.choice.clip) === i);
  const now = chosen[0]?.choice;
  const changed = event.files.some((f) => choices.has(f));
  const longest = Math.max(stock ? secondsOf(stock.clip) : 0, ...clips.map((c) => secondsOf(c.choice.clip)), 0.2);
  const button = (key: string, run: () => void) => (
    <Button key={key} size="sm" icon={playing === key ? <Square size={13} aria-hidden /> : <Play size={13} aria-hidden />} onClick={run}>
      {playing === key ? "Stop" : "Play"}
    </Button>
  );
  /** One button for each of its sounds. */
  const takes = (whose: string, name: (path: string) => string, run: (path: string) => void) =>
    event.files.length === 1
      ? button(name(first), () => run(first))
      : event.files.map((path, i) => {
          const now = playing === name(path);
          return (
            <button key={path} type="button" className={`snd-take${now ? " active" : ""}`} aria-pressed={now} aria-label={`Play ${whose} ${i + 1}`} onClick={() => run(path)}>
              {i + 1}
            </button>
          );
        });
  return (
    <section className="snd-details" aria-label={event.name}>
      <h3>{event.name}</h3>
      {event.text && <p className="small">“{event.text}”</p>}
      <p className="faint small">
        {[
          stock ? time(secondsOf(stock.clip)) : event.seconds > 0 ? time(event.seconds) : "",
          stock?.looped ? "repeats while it lasts" : "",
          event.files.length > 1 ? `one of ${event.files.length} sounds each time` : "",
        ]
          .filter(Boolean)
          .join(" · ")}
      </p>
      {event.also && (
        <Notice tone="warning">
          Also heard with {event.also.length > 4 ? `${event.also.slice(0, 3).join(", ")} and ${event.also.length - 3} others` : event.also.join(", ").replace(/, ([^,]*)$/, " and $1")}: it changes there, too.
        </Notice>
      )}

      <div className="snd-head">
        <h4>The game's own</h4>
        {takes("the game's", (path) => `game ${path}`, onStock)}
      </div>
      {failed ? <p className="faint small">It could not be read.</p> : stock ? <Wave clip={stock.clip} gain={1} longest={longest} own={false} /> : <Spinner />}

      <h4>Yours</h4>
      {state === "silent" ? (
        <p className="small snd-none">
          <VolumeX size={14} aria-hidden /> Nothing is heard.
        </p>
      ) : clips.length > 0 ? (
        clips.map(({ path, choice }) => (
          <div key={path} className="snd-clip">
            <div className="snd-head">
              <span className="small" title={choice.clip.name}>
                {choice.clip.name} <span className="faint">({time(secondsOf(choice.clip))})</span>
              </span>
              {button(`own ${path}`, () => onOwn(path, choice))}
            </div>
            <Wave clip={choice.clip} gain={gainOf(choice)} longest={longest} own />
          </div>
        ))
      ) : state === "own" || state === "some" ? (
        <div className="snd-head">
          <span className="small">As the mod has it</span>
          {takes("the mod's", (path) => `own ${path}`, onMine)}
        </div>
      ) : (
        <p className="faint small">MP3, WAV, OGG, FLAC or M4A.{event.files.length > 1 ? " Choose several and the game takes turns with them." : ""}</p>
      )}
      {now && (
        <div className="snd-tools small">
          <label className="color-only">
            <input type="checkbox" checked={now.match} disabled={now.reference === null} onChange={(e) => onSet({ match: e.target.checked })} />
            As loud as the game&apos;s own
          </label>
          <label className="snd-gain">
            Volume
            <input type="range" min={-24} max={12} step={1} aria-label="Volume of this sound" value={now.volume} onChange={(e) => onSet({ volume: Number(e.target.value) })} />
            <output>{signed(now.volume)}</output>
          </label>
        </div>
      )}
      <div className="row wrap">
        <Button variant={now || state === "own" ? "default" : "primary"} size="sm" busy={reading} icon={<FolderOpen size={14} aria-hidden />} onClick={onChoose}>
          {now || state === "own" ? "Another sound" : "Choose a sound"}
        </Button>
        {state !== "silent" && (
          <Button size="sm" icon={<VolumeX size={14} aria-hidden />} onClick={onSilence}>
            Silence
          </Button>
        )}
        {state !== "stock" && (
          <Button size="sm" variant="ghost" icon={<AudioLines size={14} aria-hidden />} onClick={onBack}>
            The game&apos;s own
          </Button>
        )}
        {changed && hasMine && (
          <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} onClick={onUndo}>
            As it was
          </Button>
        )}
      </div>
      {children}
    </section>
  );
}
