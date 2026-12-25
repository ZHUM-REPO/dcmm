// The player's own status: texts and pictures for every part of the game, for
// one of them or for one hero, two buttons, and the list of members.

import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { EVERYWHERE, heroOfScope, isUsual, MAX_LABEL, MAX_TEXT, ownOf, PHASES, phaseOfScope, placeholdersOf, problemOf, sameSetup, scopeName, scopeOfHero, setupOf, withButton, withOwn } from "../lib/discord";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { DiscordPicture, DiscordSettings, DiscordSetup } from "../lib/types";
import { useApp } from "../store/app";
import { DiscordCard } from "./DiscordCard";
import { DiscordPresets } from "./DiscordPresets";
import { Button, Segmented } from "./ui";

/** Played in the preview, unless the setup looked at is that of a hero. */
const EXAMPLE_HERO = "Haze";

const PICTURES: { kind: DiscordPicture["kind"]; label: string }[] = [
  { kind: "hero", label: "Your hero" },
  { kind: "logo", label: "DCMM's logo" },
  { kind: "game", label: "Deadlock" },
  { kind: "link", label: "Your own" },
];

type Line = "top" | "bottom" | "largeText" | "smallText";

export function DiscordSetupEditor({ settings, onSave }: { settings: DiscordSettings; onSave: (change: Partial<DiscordSettings>) => Promise<boolean> }) {
  const heroNames = useApp((s) => s.boot?.heroNames);
  const [scope, setScope] = useState<string>(EVERYWHERE);
  const [draft, setDraft] = useState<DiscordSetup>(() => setupOf(settings));
  const [line, setLine] = useState<Line>("top");
  const inputs = { top: useRef<HTMLInputElement>(null), bottom: useRef<HTMLInputElement>(null), largeText: useRef<HTMLInputElement>(null), smallText: useRef<HTMLInputElement>(null) };
  // Saved from somewhere else, or tidied up while saving. The same setup once
  // more, as after any other switch, leaves alone what is being typed.
  const saved = JSON.stringify(setupOf(settings));
  useEffect(() => setDraft(JSON.parse(saved) as DiscordSetup), [saved]);

  const heroName = heroOfScope(scope) ?? EXAMPLE_HERO;
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");
  const hero = heroes.data?.find((h) => h.name === heroName);
  const wanted: DiscordSettings = { ...settings, ...draft, presets: [] };
  const texts = useAsync(() => api.discordTexts(wanted, heroName), [JSON.stringify(wanted), heroName], "texts for Discord");
  const phase = phaseOfScope(scope);
  const example = texts.data?.examples[phase];
  const own = ownOf(draft, scope);
  const wider = ownOf(draft, EVERYWHERE);
  const changed = !sameSetup(draft, settings);
  const problem = useMemo(() => problemOf(draft), [draft]);
  const isPhase = PHASES.some((p) => p.id === scope);
  /** In gray: what stands there when the line is left empty. */
  const usual = (which: Line) => {
    if (scope !== EVERYWHERE && wider[which]) return wider[which];
    if (which === "largeText" || which === "smallText") return "What the picture shows";
    return isPhase ? (texts.data?.usual[phase][which] ?? "") : "As for each part of the game";
  };
  const change = (part: Parameters<typeof withOwn>[2]) => setDraft((now) => withOwn(now, scope, part));
  const add = (mark: string) => {
    const now = own[line] || (isPhase && (line === "top" || line === "bottom") ? (texts.data?.usual[phase][line] ?? "") : "");
    change({ [line]: `${now}${now && !now.endsWith(" ") ? " " : ""}${mark}`.slice(0, MAX_TEXT) });
    inputs[line].current?.focus();
  };

  const textInput = (which: Line, label: string) => (
    <input
      ref={inputs[which]}
      className="input"
      maxLength={MAX_TEXT}
      value={own[which]}
      placeholder={usual(which)}
      aria-label={label}
      onFocus={() => setLine(which)}
      onChange={(e) => change({ [which]: e.target.value })}
    />
  );
  const lineRow = (which: Line, label: string) => (
    <label className="discord-line">
      <span className="small muted">{label}</span>
      {textInput(which, label)}
    </label>
  );
  const pictureRow = (which: "large" | "small", label: string) => {
    const picture = own[which];
    return (
      <div className="discord-line">
        <span className="small muted">{label}</span>
        <div className="discord-choice">
          <select className="input" aria-label={label} value={picture.kind} onChange={(e) => change({ [which]: e.target.value === "link" ? { kind: "link", link: "" } : { kind: e.target.value } })}>
            <option value="usual">{scope !== EVERYWHERE && wider[which].kind !== "usual" ? "As everywhere" : "The usual"}</option>
            {which === "small" && <option value="none">None</option>}
            {PICTURES.map((p) => (
              <option key={p.kind} value={p.kind}>
                {p.label}
              </option>
            ))}
          </select>
          {textInput(which === "large" ? "largeText" : "smallText", `Text on the ${which} picture`)}
          {picture.kind === "link" && (
            <input
              className="input discord-link"
              type="url"
              spellCheck={false}
              value={picture.link}
              placeholder="https://… (the address of the picture)"
              aria-label={`Address of the ${which} picture`}
              onChange={(e) => change({ [which]: { kind: "link", link: e.target.value } })}
            />
          )}
        </div>
      </div>
    );
  };

  // Heroes with a setup of their own are there without the list, too.
  const names = [...new Set([...(heroNames ?? []), ...Object.keys(draft.texts).flatMap((s) => heroOfScope(s) ?? [])])].sort((a, b) => a.localeCompare(b));
  const option = (id: string, label: string) => (
    <option key={id} value={id}>
      {label}
      {draft.texts[id] ? " (yours)" : ""}
    </option>
  );
  const store = (setup: DiscordSetup) => {
    logger.info(`discord: own setup for ${Object.keys(setup.texts).join(", ") || "nothing"}, ${setup.buttons.length} button(s), list of members: ${setup.inList}`);
    return onSave(setup);
  };

  return (
    <>
      <div className="field discord-texts">
        <span className="field-text">
          <span className="field-label">What it shows</span>
          <span className="field-hint">
            What you leave empty is taken from "Everywhere", and then from the text in gray. A hero of your choice goes before the rest. What is not known is left out together with the word before it.
          </span>
        </span>
        <div className="discord-edit">
          <div className="discord-lines">
            <label className="discord-line">
              <span className="small muted">When</span>
              <select className="input" aria-label="When" value={scope} onChange={(e) => setScope(e.target.value)}>
                {option(EVERYWHERE, "Everywhere")}
                <optgroup label="Only in one part of the game">{PHASES.map((p) => option(p.id, p.label))}</optgroup>
                <optgroup label="Only with one hero">{names.map((name) => option(scopeOfHero(name), scopeName(scopeOfHero(name))))}</optgroup>
              </select>
            </label>
            {lineRow("top", "Upper line")}
            {lineRow("bottom", "Lower line")}
            {pictureRow("large", "Large picture")}
            {pictureRow("small", "Small picture")}
            <div className="row wrap">
              {placeholdersOf(scope).map((p) => (
                <button key={p.mark} type="button" className="chip mono" title={p.about} onClick={() => add(p.mark)}>
                  {p.mark}
                </button>
              ))}
            </div>
            <span className="discord-always small muted">Always the same, wherever you are:</span>
            {[0, 1].map((index) => {
              const button = draft.buttons[index] ?? { label: "", link: "" };
              return (
                <div key={index} className="discord-line">
                  <span className="small muted">Button {index + 1}</span>
                  <div className="discord-choice">
                    <input className="input" maxLength={MAX_LABEL} value={button.label} placeholder="Text" aria-label={`Text of button ${index + 1}`} onChange={(e) => setDraft((now) => withButton(now, index, { label: e.target.value }))} />
                    <input
                      className="input"
                      type="url"
                      spellCheck={false}
                      value={button.link}
                      placeholder="https://… (what it opens)"
                      aria-label={`Address of button ${index + 1}`}
                      onChange={(e) => setDraft((now) => withButton(now, index, { link: e.target.value }))}
                    />
                  </div>
                </div>
              );
            })}
            <div className="discord-line">
              <span className="small muted">In the list</span>
              <Segmented
                label="Beside your name in the list of members"
                value={draft.inList}
                options={[
                  { value: "name", label: "DCMM's name" },
                  { value: "top", label: "Upper line" },
                  { value: "bottom", label: "Lower line" },
                ]}
                onChange={(inList) => setDraft((now) => ({ ...now, inList }))}
              />
            </div>
          </div>
          {example && <DiscordCard shown={example} hero={hero} gamePicture={texts.data?.gamePicture ?? ""} />}
        </div>
        {draft.buttons.length > 0 && <p className="small muted">Discord shows the buttons to others only. In your own profile you may not see them.</p>}
        {problem && (
          <p className="small warning-text" role="alert">
            {problem}
          </p>
        )}
        {changed && (
          <div className="row">
            <Button size="sm" variant="primary" disabled={problem !== null} onClick={() => void store(draft)}>
              Save
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setDraft(setupOf(settings))}>
              Discard
            </Button>
          </div>
        )}
        {!changed && !isUsual(settings) && (
          <div className="row">
            <Button size="sm" variant="ghost" onClick={() => void store({ texts: {}, buttons: [], inList: "name" })}>
              Back to the usual
            </Button>
          </div>
        )}
      </div>
      <DiscordPresets settings={settings} draft={draft} usable={problem === null} unsaved={changed} onSave={onSave} />
    </>
  );
}
