// How DCMM dresses up for a time of the year: what is behind the pages, the
// things hidden on them, the question when a season begins, and its window.

import { PartyPopper, Undo2 } from "lucide-react";
import { type CSSProperties, lazy, Suspense, useEffect, useState } from "react";
import { inMenu } from "../../lib/extras";
import { formatDate, plural } from "../../lib/format";
import { isCalm } from "../../lib/motion";
import { daysTo, decide, endTrying, find, isAsking, isDressed, openSeason, SEASONS, seasonAfter, type SeasonId, type SeasonMode, setSeasonColors, setSeasonMode, today, trySeason, useSeason } from "../../lib/seasons";
import { findTheme } from "../../lib/themes";
import { useApp } from "../../store/app";
import type { PageId } from "../../store/state";
import { Button, Field, Modal, Notice, Segmented, Spinner, Toggle } from "../ui";
import { Sky } from "./Sky";
import { Thing } from "./Thing";

const Games = lazy(() => import("./Games"));

/** Behind the pages, and over them for a moment when something was found. */
export function SeasonLook() {
  const season = useSeason((s) => s.season);
  const dressed = useSeason(isDressed);
  const cheers = useSeason((s) => s.cheers);
  const dark = useApp((s) => findTheme(s.settings.theme, s.customThemes).mode === "dark");
  const id = dressed ? season?.id : undefined;
  // DCMM's own pattern of moons and stars makes way for it.
  useEffect(() => {
    if (id) document.documentElement.dataset.season = id;
    return () => {
      delete document.documentElement.dataset.season;
    };
  }, [id]);
  if (!season || !dressed) return null;
  return (
    <>
      <Sky id={season.id} dark={dark} />
      {cheers > 0 && <Confetti key={cheers} />}
      <SeasonWindow />
    </>
  );
}

const PAPER = ["#ff6f61", "#f4cf6d", "#7ad0a0", "#7db8ff", "#cdbdff", "#ffffff"];

/** Thrown once. */
function Confetti() {
  const [on, setOn] = useState(() => !isCalm());
  useEffect(() => {
    const timer = window.setTimeout(() => setOn(false), 2600);
    return () => window.clearTimeout(timer);
  }, []);
  if (!on) return null;
  return (
    <div className="confetti" aria-hidden>
      {Array.from({ length: 44 }, (_, i) => (
        <span
          // They are all alike and go together.
          // biome-ignore lint/suspicious/noArrayIndexKey: never sorted or removed one by one
          key={i}
          style={{ "--x": `${(Math.random() - 0.5) * 70}vw`, "--y": `${-20 - Math.random() * 45}vh`, "--turn": `${Math.random() * 900 - 450}deg`, "--late": `${Math.random() * 0.18}s`, background: PAPER[i % PAPER.length] } as CSSProperties}
        />
      ))}
    </div>
  );
}

/** The pages things are hidden on, and where: at an edge, half behind it. */
const PLACES: { page: PageId; style: CSSProperties }[] = [
  { page: "dashboard", style: { right: -9, top: "34%", rotate: "-24deg" } },
  { page: "library", style: { left: "46%", bottom: -10, rotate: "8deg" } },
  { page: "browse", style: { left: -9, top: "68%", rotate: "28deg" } },
  { page: "downloads", style: { right: "12%", bottom: -9, rotate: "-12deg" } },
  { page: "settings", style: { right: -8, top: "76%", rotate: "-32deg" } },
  { page: "skins", style: { right: "34%", bottom: -11, rotate: "14deg" } },
  { page: "crosshair", style: { left: -10, top: "42%", rotate: "20deg" } },
  { page: "stats", style: { right: -10, top: "58%", rotate: "-16deg" } },
];

/** The places on pages that have not been put away, by their number, and how
 *  many of the things there were found. */
function usePlaces(): { all: number[]; found: number[] } {
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const extrasOff = useApp((s) => s.settings.extrasOff);
  const kept = useSeason((s) => s.kept.found);
  const all = PLACES.flatMap((p, i) => (inMenu({ onlyMods, extrasOff }, p.page) ? [i] : []));
  return { all, found: kept.filter((i) => all.includes(i)) };
}

/** What is hidden on this page, as long as it was not found. */
export function SeasonFind({ page }: { page: PageId }) {
  const season = useSeason((s) => s.season);
  const dressed = useSeason(isDressed);
  const { all, found } = usePlaces();
  const toast = useApp((s) => s.toast);
  // Themes and the like are parts of Settings.
  const here = PLACES.findIndex((p) => p.page === (page === "themes" || page === "autoexec" ? "settings" : page));
  if (!season || !dressed || !all.includes(here) || found.includes(here)) return null;
  const { thing, things } = SEASONS[season.id];
  const take = () => {
    const last = find(here, all);
    const count = found.length + 1;
    const show = { label: "Show", run: () => openSeason(true) };
    // One message at a time: the newest says it all.
    const { toasts, dismissToast } = useApp.getState();
    for (const t of toasts) if (t.message.endsWith(`of ${all.length} found.`)) dismissToast(t.id);
    if (last) toast("success", `That was the last one: you found all ${all.length} ${things}!`, show);
    else toast("success", `${thing === "egg" ? "An" : "A"} ${thing}! ${count} of ${all.length} found.`, show);
  };
  return (
    <button type="button" className="season-find" aria-label={`Hidden here: ${thing}`} style={PLACES[here].style} onClick={take}>
      <Thing season={season.id} index={here} />
    </button>
  );
}

/** In the status bar: which season it is, and its window. */
export function SeasonStatus() {
  const season = useSeason((s) => s.season);
  const dressed = useSeason(isDressed);
  const { all, found } = usePlaces();
  if (!season || !dressed) return null;
  const { name, things } = SEASONS[season.id];
  return (
    <button type="button" className="status-item season-status" title={`${name}: ${found.length} of ${all.length} ${things} found. Click for its game.`} onClick={() => openSeason(true)}>
      <Thing season={season.id} index={0} size={15} />
      <span>{name}</span>
    </button>
  );
}

/** On the dashboard, when a season begins. */
export function SeasonNotice() {
  const season = useSeason((s) => s.season);
  const asking = useSeason(isAsking);
  if (!season || !asking) return null;
  const { name, brings } = SEASONS[season.id];
  return (
    <Notice
      tone="info"
      actions={
        <>
          <Button size="sm" variant="primary" icon={<PartyPopper size={14} aria-hidden />} onClick={() => decide(true)}>
            Dress up
          </Button>
          <Button size="sm" variant="ghost" onClick={() => decide(false)}>
            Not this time
          </Button>
        </>
      }
    >
      <strong>{name}:</strong> DCMM can dress up until {formatDate(season.to.getTime() / 1000)}, with {brings}.
    </Notice>
  );
}

/** "3 days until Christmas", "Merry Christmas!" */
export function greeting(id: SeasonId, day: Date, now: Date): string {
  const days = daysTo(day, now);
  const { name } = SEASONS[id];
  // New Year has a clock of its own that counts down.
  if (days > 0) return id === "newYear" ? `The last days of ${day.getFullYear() - 1}` : `${plural(days, "day")} until ${name}`;
  if (days < 0) return { halloween: "The ghosts are packing up", christmas: "Have a cozy day", newYear: `Welcome to ${day.getFullYear()}`, lunarNewYear: "The lanterns are still up", easter: "Spring is here" }[id];
  return id === "christmas" ? "Merry Christmas!" : id === "newYear" ? `Happy New Year ${day.getFullYear()}!` : `Happy ${name}!`;
}

function SeasonWindow() {
  const open = useSeason((s) => s.open);
  const season = useSeason((s) => s.season);
  const trying = useSeason((s) => s.trying);
  const colors = useSeason((s) => s.colors);
  const { all, found } = usePlaces();
  if (!open || !season) return null;
  const { name, things } = SEASONS[season.id];
  return (
    <Modal
      size="lg"
      title={
        <span className="row">
          <Thing season={season.id} index={0} size={26} /> {name}
        </span>
      }
      onClose={() => openSeason(false)}
      footer={
        <>
          <label className="season-colors">
            <Toggle checked={colors} label="Its colors" onChange={setSeasonColors} />
            <span>Its colors</span>
          </label>
          <span className="grow" />
          <Button variant="ghost" onClick={() => decide(false)}>
            {trying ? "Take it off again" : "Put it away until next time"}
          </Button>
          <Button variant="primary" onClick={() => openSeason(false)}>
            Close
          </Button>
        </>
      }
    >
      <p className="season-greeting">{greeting(season.id, season.day, today())}</p>
      <Suspense fallback={<Spinner label="Unpacking…" />}>
        <Games season={season} />
      </Suspense>
      <div className="season-found">
        <span className="season-things">
          {all.map((i) => (
            <span key={i} className={found.includes(i) ? "" : "missing"}>
              <Thing season={season.id} index={i} size={24} />
            </span>
          ))}
        </span>
        <span className="muted small">
          {found.length === all.length
            ? `You found all ${all.length} ${things}.`
            : `${found.length} of ${all.length} ${things} found. The others are at the edges of DCMM's pages.`}
        </span>
      </div>
    </Modal>
  );
}

/** Settings > Application: whether DCMM dresses up, and a look at each season. */
export function SeasonSettings() {
  const mode = useSeason((s) => s.mode);
  const trying = useSeason((s) => s.trying);
  const season = useSeason((s) => s.season);
  const dressed = useSeason(isDressed);
  const next = seasonAfter(today());
  const kinds = Object.keys(SEASONS) as SeasonId[];
  return (
    <Field
      label="Seasons"
      hint={
        <>
          DCMM can dress up for Halloween, Christmas, New Year, Lunar New Year and Easter: colors, something in the air, things hidden on its
          pages, and a small game. {season && !trying ? `It is time for ${SEASONS[season.id].name} until ${formatDate(season.to.getTime() / 1000)}.` : `Next is ${SEASONS[next.id].name}, from ${formatDate(next.from.getTime() / 1000)}.`}
        </>
      }
    >
      <div className="season-settings">
        <Segmented<SeasonMode>
          label="Dress up for the seasons"
          value={mode}
          options={[
            { value: "ask", label: "Ask me" },
            { value: "always", label: "Always" },
            { value: "never", label: "Never" },
          ]}
          onChange={setSeasonMode}
        />
        <div className="row wrap" role="group" aria-label="Try one on">
          <span className="muted small">Try one on:</span>
          {kinds.map((id) => (
            <Button key={id} size="sm" variant={dressed && season?.id === id ? "default" : "ghost"} aria-pressed={dressed && season?.id === id} onClick={() => trySeason(id)}>
              {SEASONS[id].name}
            </Button>
          ))}
          {trying && (
            <Button size="sm" icon={<Undo2 size={13} aria-hidden />} onClick={endTrying}>
              Take it off again
            </Button>
          )}
        </div>
      </div>
    </Field>
  );
}
