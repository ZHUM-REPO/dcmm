// What the installed game does not know: lines of autoexec.cfg and launch
// options that game updates have made into words without a meaning.

import { useMemo } from "react";
import { api } from "../lib/api";
import { commentOut, usedNames } from "../lib/autoexecText";
import { listed, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { useApp } from "../store/app";
import { Button, Notice } from "./ui";

/** Those of these names that the installed game does not know, in small
 *  letters. Empty while that is not known. */
function useUnknown(names: string[]): { unknown: Set<string>; build: string | null } {
  const found = useApp((s) => s.game.found);
  const asked = [...new Set(names.map((n) => n.toLowerCase()))].sort().join("\n");
  const known = useAsync(() => (found && asked ? api.consoleKnown(asked.split("\n")) : Promise.resolve(null)), [asked, found], "names the game does not know").data;
  return useMemo(() => ({ unknown: new Set(known?.checked ? known.missing : []), build: known?.build ?? null }), [known]);
}

/** Your version of Deadlock, with its number if it says one. */
const version = (build: string | null) => `your version of Deadlock${build ? ` (${build})` : ""}`;

/**
 * Lines of the text that name commands the game does not have. The game is
 * asked about the saved text only: a word that is still being typed is none.
 */
export function UnknownCommands({ saved, text, onChange }: { saved: string; text: string; onChange: (text: string) => void }) {
  const names = useMemo(() => usedNames(saved).map((u) => u.name), [saved]);
  const { unknown, build } = useUnknown(names);
  const lines = useMemo(() => {
    // Does anything of the line still do something?
    const byLine = new Map<number, { works: boolean; gone: string[] }>();
    for (const { line, name, handsOn } of usedNames(text)) {
      const entry = byLine.get(line) ?? { works: false, gone: [] };
      if (!unknown.has(name.toLowerCase())) entry.works ||= !handsOn;
      else if (!entry.gone.includes(name)) entry.gone.push(name);
      byLine.set(line, entry);
    }
    return [...byLine].filter(([, e]) => e.gone.length > 0);
  }, [text, unknown]);
  if (lines.length === 0) return null;
  const dead = lines.filter(([, e]) => !e.works).map(([line]) => line);
  const raw = text.split(/\r?\n/);
  const shown = lines.slice(0, 8);
  return (
    <Notice
      tone="warning"
      actions={
        dead.length > 0 && (
          <Button size="sm" title="Puts // in front of the lines that do nothing at all. The file changes when you save." onClick={() => onChange(commentOut(text, dead))}>
            {dead.length === 1 ? "Turn it into a comment" : "Turn them into comments"}
          </Button>
        )
      }
    >
      {plural(lines.length, "line")} {lines.length === 1 ? "names a command" : "name commands"} that {version(build)} does not have. The game skips what it does not know:
      <ul className="unknown-lines">
        {shown.map(([line, entry]) => (
          <li key={line}>
            Line {line + 1}: <code>{raw[line].trim()}</code>
            {entry.works && ` (only ${entry.gone.join(", ")})`}
          </li>
        ))}
        {lines.length > shown.length && <li>and {lines.length - shown.length} more</li>}
      </ul>
    </Notice>
  );
}

/** The options of a line that have a name: `-novid`, and of `+fps_max 240` the command. */
function optionNames(args: string): string[] {
  return args
    .split(/\s+/)
    .map((a) => a.replaceAll('"', ""))
    .filter((a) => /^[+-][^\d.]/.test(a))
    .map((a) => (a.startsWith("+") ? a.slice(1) : a));
}

/** Under each of the own launch options: what of it the game does not know. */
export function useUnknownOptions(all: string[]): (args: string) => string | null {
  const { unknown, build } = useUnknown(all.flatMap(optionNames));
  return (args) => {
    const gone = [...new Set(optionNames(args).filter((n) => unknown.has(n.toLowerCase())))];
    if (gone.length === 0) return null;
    return `${listed(gone)} ${gone.length === 1 ? "means" : "mean"} nothing to ${version(build)}.`;
  };
}
