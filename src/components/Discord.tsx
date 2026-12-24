// Settings > Discord: whether friends see what you play, which lines they
// see, and how it looks.

import { Gamepad2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, EVENTS, on } from "../lib/api";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { DiscordPhase, DiscordSettings, DiscordStatus } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Field, Notice, Toggle } from "./ui";

const PHASES: { id: DiscordPhase; label: string }[] = [
  { id: "match", label: "In a match" },
  { id: "queue", label: "Looking for a match" },
  { id: "hideout", label: "In the hideout" },
  { id: "practice", label: "Practicing" },
  { id: "ownMap", label: "On a map of your own" },
  { id: "watching", label: "Watching a match" },
  { id: "menu", label: "In the main menu" },
  { id: "playing", label: "In the game, without a console log" },
  { id: "manager", label: "Only DCMM is open" },
];

/** What can stand in a line, and in which phases it has a value. */
const PLACEHOLDERS: { mark: string; about: string; phases: DiscordPhase[] | null }[] = [
  { mark: "{hero}", about: "The hero you play", phases: ["match", "practice", "ownMap"] },
  { mark: "{map}", about: "The map", phases: ["match", "ownMap"] },
  { mark: "{mods}", about: "How many mods are on", phases: null },
];

export function DiscordPart() {
  const settings = useApp((s) => s.settings.discord);
  const launch = useApp((s) => s.settings.launch);
  const saveSettings = useApp((s) => s.saveSettings);
  const [status, setStatus] = useState<DiscordStatus | null>(null);
  useEffect(() => {
    let left = false;
    void api.discordStatus().then((now) => !left && setStatus(now), () => null);
    const off = on<DiscordStatus>(EVENTS.discord, setStatus);
    return () => {
      left = true;
      void off.then((stop) => stop());
    };
  }, []);
  const save = (change: Partial<DiscordSettings>) => saveSettings((now) => ({ discord: { ...now.discord, ...change } }));

  return (
    <>
      <Field
        inline
        label="Show what you play in Discord"
        hint={'Your friends see it under your name: where you are in Deadlock, your hero, and how many mods are on. It goes to the Discord app on this PC only. In Discord, "Share your detected activities with others" has to be on.'}
      >
        <Toggle checked={settings.enabled} label="Show what you play in Discord" onChange={(enabled) => void save({ enabled })} />
      </Field>
      {settings.enabled && (
        <p className="muted small discord-state" role="status">
          {status?.state === "connected" ? (
            <>
              <span className="dot-ok" aria-hidden /> Connected{status.user ? ` as ${status.user}` : ""}.{" "}
              {status.shown?.top ? `Right now it says "${status.shown.top}".` : "Nothing is shown right now."}
            </>
          ) : (
            "Waiting for the Discord app. It has to run on this PC; the one in the browser cannot show this."
          )}
        </p>
      )}
      {settings.enabled && !launch.consoleLog && (
        <Notice
          tone="info"
          actions={
            <Button size="sm" onClick={() => void saveSettings((now) => ({ launch: { ...now.launch, consoleLog: true } }))}>
              Switch it on
            </Button>
          }
        >
          Where you are in the game, and your hero, are read from Deadlock's console log. The launch option for it is off, so only "Playing Deadlock" can be shown.
        </Notice>
      )}
      <Field inline label="Say which hero you play">
        <Toggle checked={settings.hero} label="Say which hero you play" onChange={(hero) => void save({ hero })} />
      </Field>
      <Field inline label="Say how many mods are on">
        <Toggle checked={settings.mods} label="Say how many mods are on" onChange={(mods) => void save({ mods })} />
      </Field>
      <Field inline label="Also while only DCMM is open" hint="Off: nothing is shown until Deadlock runs.">
        <Toggle checked={settings.manager} label="Also while only DCMM is open" onChange={(manager) => void save({ manager })} />
      </Field>
      <Texts settings={settings} onSave={(texts) => save({ texts })} />
    </>
  );
}

/** The two lines of each phase, with a look at the result. */
function Texts({ settings, onSave }: { settings: DiscordSettings; onSave: (texts: DiscordSettings["texts"]) => Promise<boolean> }) {
  const [phase, setPhase] = useState<DiscordPhase>("match");
  const [draft, setDraft] = useState(settings.texts);
  const [field, setField] = useState<"top" | "bottom">("top");
  const inputs = { top: useRef<HTMLInputElement>(null), bottom: useRef<HTMLInputElement>(null) };
  // Saved from somewhere else, or tidied up while saving. The same texts once
  // more, as after any other switch, leave alone what is being typed.
  const saved = JSON.stringify(settings.texts);
  useEffect(() => setDraft(JSON.parse(saved) as typeof settings.texts), [saved]);
  const texts = useAsync(() => api.discordTexts({ ...settings, texts: draft }), [JSON.stringify([settings, draft])], "texts for Discord");
  const lines = draft[phase] ?? { top: "", bottom: "" };
  const usual = texts.data?.usual[phase];
  const example = texts.data?.examples[phase];
  const changed = JSON.stringify(draft) !== saved;
  const change = (which: "top" | "bottom", text: string) => {
    const next = { ...lines, [which]: text };
    const { [phase]: _before, ...rest } = draft;
    setDraft(next.top || next.bottom ? { ...rest, [phase]: next } : rest);
  };
  const add = (mark: string) => {
    const now = lines[field] || usual?.[field] || "";
    change(field, `${now}${now && !now.endsWith(" ") ? " " : ""}${mark}`);
    inputs[field].current?.focus();
  };
  const row = (which: "top" | "bottom", label: string) => (
    <label className="discord-line">
      <span className="small muted">{label}</span>
      <input
        ref={inputs[which]}
        className="input"
        maxLength={128}
        value={lines[which]}
        placeholder={usual?.[which] ?? ""}
        aria-label={`${label}, ${PHASES.find((p) => p.id === phase)?.label}`}
        onFocus={() => setField(which)}
        onChange={(e) => change(which, e.target.value)}
      />
    </label>
  );
  return (
    <div className="field discord-texts">
      <span className="field-text">
        <span className="field-label">What it says</span>
        <span className="field-hint">An empty line uses the text in gray. What is not known is left out together with the word before it.</span>
      </span>
      <div className="discord-edit">
        <div className="discord-lines">
          <select className="input" aria-label="When" value={phase} onChange={(e) => setPhase(e.target.value as DiscordPhase)}>
            {PHASES.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
                {draft[p.id] ? " (your text)" : ""}
              </option>
            ))}
          </select>
          {row("top", "Upper line")}
          {row("bottom", "Lower line")}
          <div className="row wrap">
            {PLACEHOLDERS.filter((p) => !p.phases || p.phases.includes(phase)).map((p) => (
              <button key={p.mark} type="button" className="chip mono" title={p.about} onClick={() => add(p.mark)}>
                {p.mark}
              </button>
            ))}
          </div>
        </div>
        <div className="discord-card" aria-label="How it looks in Discord">
          <span className="discord-picture">
            <Gamepad2 size={26} aria-hidden />
          </span>
          <span className="discord-said">
            <strong>Deadlock Custom Mod Manager</strong>
            <span className="truncate">{example?.top ?? ""}</span>
            <span className="truncate">{example?.bottom ?? ""}</span>
            <span className="discord-time">12:34</span>
          </span>
        </div>
      </div>
      {changed && (
        <div className="row">
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              logger.info(`discord: own texts for ${Object.keys(draft).join(", ") || "nothing"}`);
              void onSave(draft);
            }}
          >
            Save the texts
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setDraft(settings.texts)}>
            Discard
          </Button>
        </div>
      )}
      {!changed && Object.keys(settings.texts).length > 0 && (
        <div className="row">
          <Button size="sm" variant="ghost" onClick={() => void onSave({})}>
            Back to the usual texts
          </Button>
        </div>
      )}
    </div>
  );
}
