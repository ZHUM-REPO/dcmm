// The command library of the autoexec editor: pick a console variable, set
// its value, and it becomes a line of the text above. A command that is in
// the text shows the value the file gives it and changes that line.

import { Check, Plus, Search, Trash2, X } from "lucide-react";
import { useLayoutEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { lastSetting, removeCommand, setCommand } from "../lib/autoexecText";
import { COMMANDS, COMMAND_CATEGORIES, fits, type CommandCategory, type ConsoleCommand } from "../lib/commandLibrary";
import { plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { Badge, Button, Toggle } from "./ui";

const MENU_NOTE =
  "The game's own Settings screen has this too. A line in autoexec.cfg sets it again at every start of the game, so a change made in the game lasts only until the next start.";
const CONSOLE_NOTE = "The game's Settings screen has no option for this: the console and autoexec.cfg are the only places to set it.";

interface RowProps {
  command: ConsoleCommand;
  /** The value the text gives it, or null when the text does not set it. */
  inFile: string | null;
  /** The installed game's files do not contain the name. */
  unknown: boolean;
  build: string | null;
  onSet: (value: string) => void;
  onRemove: () => void;
}

function CommandRow({ command, inFile, unknown, build, onSet, onRemove }: RowProps) {
  const shown = inFile === null ? null : fits(command, inFile);
  // What the control shows: the file's value when it has a usable one.
  const [draft, setDraft] = useState(shown ?? command.value);
  useLayoutEffect(() => {
    if (shown !== null) setDraft(shown);
  }, [shown]);

  const change = (value: string) => {
    setDraft(value);
    if (inFile !== null) onSet(value);
  };
  const changeNumber = (text: string) => {
    setDraft(text);
    // Half-typed numbers ("-", "0.") wait until they are one.
    if (inFile !== null && text.trim() !== "" && Number.isFinite(Number(text))) onSet(text.trim());
  };
  const usable = command.kind !== "number" || (draft.trim() !== "" && Number.isFinite(Number(draft)));
  const outside = command.kind === "number" && usable && ((command.min !== undefined && Number(draft) < command.min) || (command.max !== undefined && Number(draft) > command.max));

  return (
    <li className={`command-row${inFile !== null ? " in-file" : ""}`} data-command={command.name}>
      <div className="command-text">
        <div className="command-name">
          <span className="mono">{command.name}</span>
          {!command.menu && (
            <Badge tone="accent" title={CONSOLE_NOTE}>
              console only
            </Badge>
          )}
          {unknown && (
            <Badge tone="warning" title={`The files of the installed game${build ? ` (version ${build})` : ""} do not contain this command, so the game would ignore the line.`}>
              not in your game
            </Badge>
          )}
        </div>
        <p className="muted small">
          {command.what}
          {command.menu && (
            <span className="faint" title={MENU_NOTE}>
              {" "}
              Also in the game's settings.
            </span>
          )}
        </p>
        {inFile !== null && shown === null && (
          <p className="small warning-text">
            Your file sets it to <span className="mono">{inFile}</span>, which is not a value DCMM knows for it. Choosing one here replaces it.
          </p>
        )}
        {outside && (
          <p className="small warning-text">
            The game's range is {command.min} to {command.max}.
          </p>
        )}
      </div>
      <div className="command-control">
        {command.kind === "toggle" ? (
          <Toggle checked={draft === "1"} onChange={(on) => change(on ? "1" : "0")} label={`${command.name}: ${draft === "1" ? "on" : "off"}`} />
        ) : command.kind === "choice" ? (
          <select className="input" aria-label={`Value of ${command.name}`} value={draft} onChange={(e) => change(e.target.value)}>
            {command.choices?.map((c) => (
              <option key={c.value} value={c.value}>
                {c.value} · {c.label}
              </option>
            ))}
          </select>
        ) : (
          <span className="command-number">
            <input
              className="input"
              type="number"
              aria-label={`Value of ${command.name}`}
              value={draft}
              min={command.min}
              max={command.max}
              step={command.step}
              onChange={(e) => changeNumber(e.target.value)}
            />
            {command.unit && <span className="faint small">{command.unit}</span>}
          </span>
        )}
        {inFile === null ? (
          <Button size="sm" icon={<Plus size={14} aria-hidden />} disabled={!usable} onClick={() => onSet(draft.trim())}>
            Add
          </Button>
        ) : (
          <>
            <span className="command-there small" title="This command is in your text above">
              <Check size={14} aria-hidden /> in your file
            </span>
            <Button variant="ghost" size="sm" icon={<Trash2 size={15} aria-hidden />} aria-label={`Remove ${command.name} from your file`} title="Take it out of your text" onClick={onRemove} />
          </>
        )}
      </div>
    </li>
  );
}

interface Props {
  /** The text of the editor (the player's own part of autoexec.cfg). */
  text: string;
  onChange: (text: string) => void;
}

export function CommandLibrary({ text, onChange }: Props) {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<CommandCategory | "all" | "mine" | "console">("all");
  // Which of the library's commands the installed game knows; asked once.
  const known = useAsync(() => api.consoleKnown(COMMANDS.map((c) => c.name)), [], "console-names");
  const missing = useMemo(() => new Set(known.data?.checked ? known.data.missing : []), [known.data]);

  const values = useMemo(() => {
    const map = new Map<string, string>();
    for (const command of COMMANDS) {
      const setting = lastSetting(text, command.name);
      if (setting) map.set(command.name, setting.value);
    }
    return map;
  }, [text]);

  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const shown = COMMANDS.filter((c) => {
    if (category === "mine" ? !values.has(c.name) : category === "console" ? c.menu : category !== "all" && c.category !== category) return false;
    if (words.length === 0) return true;
    const hay = `${c.name} ${c.what} ${COMMAND_CATEGORIES.find((k) => k.id === c.category)?.label ?? ""} ${c.choices?.map((x) => x.label).join(" ") ?? ""}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });

  return (
    <section className="command-library" aria-label="Command library">
      <div className="command-head">
        <h2>Command library</h2>
        <span className="faint small">
          {plural(COMMANDS.length, "command")}
          {known.data?.checked && (
            <>
              {" · "}checked against your game{known.data.build ? `, version ${known.data.build}` : ""}
              {missing.size > 0 && `: ${missing.size} not in it`}
            </>
          )}
        </span>
      </div>
      <p className="muted small">
        Set a value and press Add: the command becomes a line of your text above, and Save writes it to the file. A command that is in your text shows the value your file gives it; changing it here changes that line.
      </p>
      <div className="search-box">
        <Search size={15} aria-hidden />
        <input className="input" type="search" aria-label="Search the command library" placeholder="Search commands, for example fps or ping" value={query} onChange={(e) => setQuery(e.target.value)} />
        {query && (
          <button type="button" className="search-clear" aria-label="Clear the search" onClick={() => setQuery("")}>
            <X size={14} aria-hidden />
          </button>
        )}
      </div>
      <div className="chip-list command-cats" role="group" aria-label="Kinds of commands">
        <button type="button" className={`chip${category === "all" ? " active" : ""}`} aria-pressed={category === "all"} onClick={() => setCategory("all")}>
          All
        </button>
        {COMMAND_CATEGORIES.map((c) => (
          <button key={c.id} type="button" className={`chip${category === c.id ? " active" : ""}`} aria-pressed={category === c.id} onClick={() => setCategory(c.id)}>
            {c.label}
          </button>
        ))}
        <button type="button" className={`chip${category === "console" ? " active" : ""}`} aria-pressed={category === "console"} title={CONSOLE_NOTE} onClick={() => setCategory("console")}>
          Console only ({COMMANDS.filter((c) => !c.menu).length})
        </button>
        <button type="button" className={`chip${category === "mine" ? " active" : ""}`} aria-pressed={category === "mine"} onClick={() => setCategory("mine")}>
          In your file ({values.size})
        </button>
      </div>
      {shown.length === 0 ? (
        <p className="muted command-none">{category === "mine" && words.length === 0 ? "None of the library's commands is in your text yet." : "No command matches."}</p>
      ) : (
        <ul className="command-list">
          {shown.map((command) => (
            <CommandRow
              key={command.name}
              command={command}
              inFile={values.get(command.name) ?? null}
              unknown={missing.has(command.name)}
              build={known.data?.build ?? null}
              onSet={(value) => onChange(setCommand(text, command.name, value))}
              onRemove={() => onChange(removeCommand(text, command.name))}
            />
          ))}
        </ul>
      )}
    </section>
  );
}
