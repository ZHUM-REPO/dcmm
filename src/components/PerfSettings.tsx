// The settings of a performance config in groups: a tick box, the game's own
// value and a control for the config's value. Used when a config is brought
// in and when a kept one is opened.

import { FileUp, MonitorDown, Plus, RotateCcw, Search, X } from "lucide-react";
import { type FormEvent, type ReactNode, useMemo, useState } from "react";
import { api, pickConfigFile } from "../lib/api";
import { COMMANDS } from "../lib/commandLibrary";
import { plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { aboutSetting, engineName, isSettingName, isSettingValue, lower, menuLabel, type PerfDraft, valueKind, valueWords, videoName, without, withValue, withVideo } from "../lib/perfDraft";
import { grouped } from "../lib/perfGroups";
import type { PerfRow, PerfRows, PerfSetting } from "../lib/types";
import { byMenu } from "../lib/videoSettings";
import { useApp } from "../store/app";
import { Badge, Button, Segmented, Toggle } from "./ui";

const bare = (name: string) => name.replace(/^video\//, "");
/** How a setting is called where only words can tell the two kinds apart. */
const called = (name: string) => (name === bare(name) ? name : `${menuLabel(name) ?? bare(name)} (video setting)`);

interface PerfSettingsProps {
  draft: PerfDraft;
  onDraft: (draft: PerfDraft) => void;
  /** The game's own values, read together with the config. */
  rows: PerfRows;
  /** What a setting came with, by name; the start of the "changed" mark. */
  came: Record<string, string>;
  /** Names of those that are the game's own values of before an update. */
  former?: string[];
}

type Show = "all" | "changed" | "differs" | "missing";

export function PerfSettings({ draft, onDraft, rows, came, former }: PerfSettingsProps) {
  const [filter, setFilter] = useState("");
  const [show, setShow] = useState<Show>("all");
  const names = useMemo(() => draft.settings.map((s) => s.name), [draft.settings]);
  const known = useAsync(() => api.consoleKnown(names), [names.join("\n")], "names the game knows");
  const missing = useMemo(() => new Set(known.data?.checked ? known.data.missing : []), [known.data]);
  // Known to the game, and still not changed by a line in gameinfo.gi.
  const refused = useMemo(() => new Set((known.data?.refused ?? []).filter((n) => !missing.has(n))), [known.data, missing]);
  const saved = useMemo(() => new Set((known.data?.saved ?? []).filter((n) => !missing.has(n))), [known.data, missing]);
  // What the game says to video settings that were added right here.
  const [asked, setAsked] = useState<PerfSetting[]>([]);
  const game = useMemo(
    () => new Map([...[...rows.settings, ...rows.engine].map((r) => [lower(r.name), r.game] as const), ...rows.video.map((r) => [lower(videoName(r)), r.game] as const), ...asked.map((s) => [lower(videoName(s)), s.value] as const)]),
    [rows, asked],
  );
  const first = useMemo(() => new Map(Object.entries(came).map(([name, value]) => [lower(name), value])), [came]);
  const old = useMemo(() => new Set(former?.map(lower)), [former]);

  const row = (name: string, value: string): PerfRow => ({ name, value, game: game.get(lower(name)) ?? null, on: !draft.off.has(lower(name)) });
  const settings = draft.settings.map((s) => row(s.name, s.value));
  const engine = draft.engine.map((s) => row(engineName(s), s.value));
  const video = byMenu(draft.video).map((s) => row(videoName(s), s.value));
  const all = [...settings, ...engine, ...video];
  const isOther = (r: PerfRow) => first.has(lower(r.name)) && first.get(lower(r.name)) !== r.value;
  const tests: Record<Show, (r: PerfRow) => boolean> = { all: () => true, changed: isOther, differs: (r) => r.game !== r.value, missing: (r) => missing.has(r.name) || refused.has(r.name) || saved.has(r.name) };
  const count = (s: Show) => all.filter(tests[s]).length;
  const needle = filter.trim().toLowerCase();
  // A name is looked for everywhere, whatever is chosen above.
  const matches = (r: PerfRow) => (needle ? lower(`${bare(r.name)} ${menuLabel(r.name) ?? ""}`).includes(needle) : tests[show](r));
  const groups = grouped(settings.filter(matches));
  const engineShown = engine.filter(matches);
  const videoShown = video.filter(matches);

  const flip = (list: PerfRow[], on: boolean) => {
    const off = new Set(draft.off);
    for (const r of list) {
      if (on) off.delete(lower(r.name));
      else off.add(lower(r.name));
    }
    onDraft({ ...draft, off });
  };
  const line = (r: PerfRow, disabled = false) => (
    <li key={r.name} className={r.on && !disabled ? "" : "off"}>
      <label title={aboutSetting(r.name)}>
        <input type="checkbox" checked={r.on} disabled={disabled} onChange={(e) => flip([r], e.target.checked)} />
        {menuLabel(r.name) && <span className="truncate">{menuLabel(r.name)}</span>}
        <span className={`mono truncate${menuLabel(r.name) ? " faint" : ""}`} title={aboutSetting(r.name) ?? r.name}>
          {bare(r.name)}
        </span>
      </label>
      {old.has(lower(r.name)) && !isOther(r) && (
        <Badge tone="muted" title="The game had this value itself before an update. The author did not choose it">
          game's old value
        </Badge>
      )}
      {missing.has(r.name) && (
        <Badge tone="warning" title="Your version of Deadlock has no setting of this name and ignores it">
          not in your game
        </Badge>
      )}
      {refused.has(r.name) && (
        <Badge tone="warning" title="Deadlock no longer takes this setting from gameinfo.gi and keeps its own value">
          not taken
        </Badge>
      )}
      {saved.has(r.name) && (
        <Badge tone="warning" title="Deadlock saves this setting with your own ones, and the saved value counts. Change it in the game's settings">
          your own counts
        </Badge>
      )}
      <span className="perf-values">
        {r.game !== null && r.game !== r.value && <span className="faint">{valueWords(r.name, r.game)} → </span>}
        {r.game === r.value && <span className="faint">as in the game </span>}
      </span>
      <ValueField name={r.name} value={r.value} disabled={disabled || !r.on} onValue={(value) => onDraft(withValue(draft, r.name, value))} />
      <span className="perf-row-tools">
        {isOther(r) ? (
          <button type="button" className="mini accent" aria-label={`Give ${called(r.name)} its first value back`} title={`You changed this. It came with ${valueWords(r.name, first.get(lower(r.name)) ?? "")}: click to go back to that`} onClick={() => onDraft(withValue(draft, r.name, first.get(lower(r.name)) ?? ""))}>
            <RotateCcw size={13} aria-hidden />
          </button>
        ) : (
          <button type="button" className="mini danger quiet" aria-label={`Take ${called(r.name)} out of the config`} title="Take it out of the config" onClick={() => onDraft(without(draft, r.name))}>
            <X size={13} aria-hidden />
          </button>
        )}
      </span>
    </li>
  );
  const options: { value: Show; label: string }[] = [
    { value: "all", label: `All ${all.length}` },
    { value: "differs", label: `Not as in the game ${count("differs")}` },
    ...(count("changed") > 0 || show === "changed" ? [{ value: "changed" as const, label: `Changed by you ${count("changed")}` }] : []),
    ...(missing.size + refused.size + saved.size > 0 ? [{ value: "missing" as const, label: `Without effect ${count("missing")}` }] : []),
  ];

  return (
    <div className="perf-rows">
      <div className="row perf-filter">
        <div className="search-box grow">
          <Search size={14} aria-hidden />
          <input className="input" type="search" placeholder="Filter settings" aria-label="Filter settings" value={filter} onChange={(e) => setFilter(e.target.value)} />
        </div>
        <Segmented value={show} options={options} onChange={setShow} label="Which settings to show" />
      </div>
      {missing.size > 0 && (
        <p className="muted small">
          {plural(missing.size, "setting is", "settings are")} not known to your version of the game{known.data?.build ? ` (${known.data.build})` : ""}: Deadlock ignores {missing.size === 1 ? "it" : "them"}.
        </p>
      )}
      {refused.size > 0 && (
        <p className="muted small">
          Deadlock no longer takes {refused.size === 1 ? <span className="mono">{[...refused][0]}</span> : plural(refused.size, "setting", "of these settings")} from gameinfo.gi and keeps its own {refused.size === 1 ? "value" : "values"}.
        </p>
      )}
      {saved.size > 0 && (
        <p className="muted small">
          {saved.size === 1 ? <span className="mono">{[...saved][0]}</span> : plural(saved.size, "setting", "of these settings")} {saved.size === 1 ? "is" : "are"} saved with your own settings, and what is saved counts. Change {saved.size === 1 ? "it" : "them"} in the game.
        </p>
      )}
      {groups.map(({ group, rows: list }) => {
        const on = list.filter((r) => r.on).length;
        return (
          <section key={group.id} data-group={group.id}>
            <header>
              <h3>{group.label}</h3>
              <span className="faint small">
                {on} of {list.length}
              </span>
              <Button size="sm" variant="ghost" onClick={() => flip(list, on < list.length)}>
                {on < list.length ? "Tick all" : "Untick all"}
              </Button>
            </header>
            {group.care && <p className="muted small">{group.care}</p>}
            <ul>{list.map((r) => line(r))}</ul>
          </section>
        );
      })}
      {engineShown.length > 0 && (
        <section data-group="engine-sections">
          <header>
            <h3>Engine sections</h3>
            <span className="faint small">{engineShown.length}</span>
            <Toggle checked={draft.engineOn} label="Change engine sections as well" onChange={(engineOn) => onDraft({ ...draft, engineOn })} />
          </header>
          <p className="muted small">Parts of gameinfo.gi outside its settings block. Valve's matchmaking can refuse to let you play with some of them changed.</p>
          <ul>{engineShown.map((r) => line(r, !draft.engineOn))}</ul>
        </section>
      )}
      {(videoShown.length > 0 || (!needle && show === "all")) && (
        <section data-group="video">
          <header>
            <h3>Video settings</h3>
            {videoShown.length > 0 && (
              <>
                <span className="faint small">
                  {videoShown.filter((r) => r.on).length} of {videoShown.length}
                </span>
                <Toggle checked={draft.videoOn} label="Change video settings as well" onChange={(videoOn) => onDraft({ ...draft, videoOn })} />
              </>
            )}
          </header>
          <p className="muted small">
            {video.length > 0
              ? "What the game's Settings screen changes, and some it does not show. They go into video.txt; your own values come back when the config is turned off."
              : "This config leaves the game's video settings alone. Add yours to have them come and go with it."}
          </p>
          {videoShown.length > 0 && <ul>{videoShown.map((r) => line(r, !draft.videoOn))}</ul>}
          {!needle && (
            <AddVideo
              onFound={(found, inGame) => {
                setAsked((old) => [...old, ...inGame]);
                onDraft(withVideo(draft, found));
              }}
            />
          )}
        </section>
      )}
      {groups.length === 0 && engineShown.length === 0 && videoShown.length === 0 && (
        <p className="muted">{needle ? "No setting has that in its name." : all.length === 0 ? "This config has no settings yet. Add the first one below." : "None of the settings."}</p>
      )}
      <AddSetting
        taken={draft.settings.map((s) => lower(s.name))}
        onAdd={(name, value) => {
          setFilter("");
          setShow("all");
          onDraft({ ...draft, settings: [...draft.settings, { name, value }] });
        }}
      />
    </div>
  );
}

interface ValueFieldProps {
  name: string;
  value: string;
  disabled: boolean;
  onValue: (value: string) => void;
}

/** A switch, the choices of the game's own menu, or a field for the value. */
function ValueField({ name, value, disabled, onValue }: ValueFieldProps) {
  // The control stays the one the setting was opened with, so a field does
  // not turn into a switch under the player's fingers.
  const [kind] = useState(() => valueKind(name, value).kind);
  const now = valueKind(name, value);
  if (kind === "switch" && now.kind === "switch") {
    return (
      <span className="perf-value">
        <Toggle checked={now.on} disabled={disabled} label={`${called(name)}: ${now.on ? "on" : "off"} (${value})`} onChange={(on) => onValue(now.values[on ? 1 : 0])} />
      </span>
    );
  }
  if (kind === "choice" && now.kind === "choice") {
    return (
      <select className="input perf-value" aria-label={`Value of ${called(name)}`} value={value} disabled={disabled} onChange={(e) => onValue(e.target.value)}>
        {now.choices.map((c) => (
          <option key={c.value} value={c.value}>
            {c.label}
          </option>
        ))}
      </select>
    );
  }
  const bad = !isSettingValue(value);
  return (
    <input
      className={`input mono perf-value${bad ? " invalid" : ""}`}
      aria-label={`Value of ${called(name)}`}
      aria-invalid={bad}
      title={bad ? "Quotes and backslashes cannot stand in the game's file" : value}
      value={value}
      maxLength={256}
      spellCheck={false}
      disabled={disabled}
      onChange={(e) => onValue(e.target.value)}
    />
  );
}

/** Video settings for a config: the player's own of today, or those of a file. */
function AddVideo({ onFound }: { onFound: (video: PerfSetting[], inGame: PerfSetting[]) => void }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const [problem, setProblem] = useState<ReactNode>(null);
  const own = async () => {
    const found = await run("perf:video", api.perfVideoOwn);
    if (!found) return;
    setProblem(found.length === 0 ? "Deadlock has not written its video settings yet. Start the game once, then try again." : null);
    if (found.length > 0) onFound(found, found);
  };
  const file = async () => {
    const path = await pickConfigFile();
    if (!path) return;
    const inFile = await run("perf:video", () => api.perfReadFile(path));
    if (!inFile) return;
    const review = inFile.find((c) => c.found.video.length > 0) ?? inFile[0];
    const { video } = review.found;
    setProblem(video.length === 0 ? "This file has no video settings: its lines do not start with \"setting.\"." : null);
    if (video.length > 0) onFound(video, review.rows.video.flatMap((r) => (r.game === null ? [] : [{ name: r.name, value: r.game }])));
  };
  return (
    <div className="perf-add-video">
      <Button size="sm" icon={<MonitorDown size={14} aria-hidden />} busy={busy["perf:video"]} onClick={() => void own()}>
        Add those my game has now
      </Button>
      <Button size="sm" variant="ghost" icon={<FileUp size={14} aria-hidden />} disabled={busy["perf:video"]} onClick={() => void file()}>
        From a video.txt…
      </Button>
      {problem && (
        <span className="small warning-text" role="alert">
          {problem}
        </span>
      )}
    </div>
  );
}

/** A line for a setting of one's own. */
function AddSetting({ taken, onAdd }: { taken: string[]; onAdd: (name: string, value: string) => void }) {
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const add = (e: FormEvent) => {
    e.preventDefault();
    // "fps_max 240" pasted into the first field is both.
    const words = name.trim().replaceAll('"', " ").split(/\s+/);
    const [n, v] = words.length === 2 && value.trim() === "" ? words : [name.trim(), value.trim()];
    const wrong = !isSettingName(n)
      ? "That is no name of a setting: letters, digits and underscores, such as fps_max."
      : v === ""
        ? "Give it a value."
        : !isSettingValue(v)
          ? "Quotes and backslashes cannot stand in the game's file."
          : taken.includes(lower(n))
            ? `${n} is in this config already.`
            : null;
    setProblem(wrong);
    if (wrong) return;
    onAdd(n, v);
    setName("");
    setValue("");
  };
  return (
    <form className="perf-add" onSubmit={add}>
      <h3>Add a setting</h3>
      <div className="row">
        <input className="input mono grow" list="perf-names" aria-label="Name of the new setting" placeholder="fps_max" spellCheck={false} value={name} onChange={(e) => setName(e.target.value)} />
        <datalist id="perf-names">
          {COMMANDS.filter((c) => !taken.includes(lower(c.name))).map((c) => (
            <option key={c.name} value={c.name}>
              {c.what}
            </option>
          ))}
        </datalist>
        <input className="input mono perf-value" aria-label="Value of the new setting" placeholder="240" spellCheck={false} value={value} onChange={(e) => setValue(e.target.value)} />
        <Button type="submit" icon={<Plus size={14} aria-hidden />}>
          Add
        </Button>
      </div>
      {problem && (
        <p className="small warning-text" role="alert">
          {problem}
        </p>
      )}
    </form>
  );
}
