// Reading and changing single commands in the text of autoexec.cfg.
//
// A config file is a list of statements. A line can hold several, separated
// by semicolons; text after `//` is a comment; a value can stand in quotes
// (then it may hold semicolons and slashes). The last statement that sets a
// variable wins, because the game runs the file from top to bottom.

/** One statement of the file. */
interface Statement {
  /** Zero-based line. */
  line: number;
  /** The command or variable, in lower case. */
  name: string;
  /** What follows the name, without quotes around a single value. */
  value: string;
  /** The line holds this statement and nothing else, so it can be rewritten. */
  alone: boolean;
}

/** Splits a line into its statements and its comment, quotes respected. */
function parts(line: string): { statements: string[]; comment: string } {
  const statements: string[] = [];
  let current = "";
  let quoted = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (ch === '"') quoted = !quoted;
    if (!quoted && ch === "/" && line[i + 1] === "/") {
      statements.push(current);
      return { statements, comment: line.slice(i) };
    }
    if (!quoted && ch === ";") {
      statements.push(current);
      current = "";
    } else {
      current += ch;
    }
  }
  statements.push(current);
  return { statements, comment: "" };
}

function unquote(value: string): string {
  const v = value.trim();
  return v.length >= 2 && v.startsWith('"') && v.endsWith('"') && !v.slice(1, -1).includes('"') ? v.slice(1, -1) : v;
}

/** Every statement of the text, in the order the game runs them. */
function statements(text: string): Statement[] {
  const out: Statement[] = [];
  text.split(/\r?\n/).forEach((raw, line) => {
    const found = parts(raw)
      .statements.map((s) => s.trim())
      .filter((s) => s.length > 0);
    for (const statement of found) {
      const match = /^("([^"]*)"|\S+)\s*(.*)$/.exec(statement);
      if (!match) continue;
      out.push({ line, name: (match[2] ?? match[1]).toLowerCase(), value: unquote(match[3]), alone: found.length === 1 });
    }
  });
  return out;
}

/**
 * The statement that decides a variable's value: the last one that gives it
 * one. A bare name sets nothing (in the console it prints the value).
 */
export function lastSetting(text: string, name: string): Statement | null {
  const wanted = name.toLowerCase();
  let last: Statement | null = null;
  for (const statement of statements(text)) if (statement.name === wanted && statement.value !== "") last = statement;
  return last;
}

function eol(text: string): string {
  return text.includes("\r\n") ? "\r\n" : "\n";
}

/** A value as it is written: in quotes when it holds a space or a semicolon. */
function written(value: string): string {
  return /[\s;]/.test(value) || value === "" ? `"${value.replace(/"/g, "")}"` : value;
}

/**
 * Sets a variable. The line that decides its value is rewritten in place,
 * keeping its indentation and comment, when that line holds nothing else;
 * otherwise a new line goes to the end, where it wins.
 */
export function setCommand(text: string, name: string, value: string): string {
  const nl = eol(text);
  const lines = text.split(/\r?\n/);
  const current = lastSetting(text, name);
  const statement = `${name} ${written(value)}`;
  if (current?.alone) {
    const raw = lines[current.line];
    const indent = /^\s*/.exec(raw)?.[0] ?? "";
    const { comment } = parts(raw);
    lines[current.line] = `${indent}${statement}${comment ? ` ${comment}` : ""}`;
    return lines.join(nl);
  }
  const body = text.replace(/[\s]+$/, "");
  return body ? `${body}${nl}${statement}` : statement;
}

/**
 * Takes every statement that sets a variable out of the text. A line that
 * held only that statement goes as a whole (with its comment); a shared line
 * keeps its other statements.
 */
export function removeCommand(text: string, name: string): string {
  const wanted = name.toLowerCase();
  const nl = eol(text);
  const out: string[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const { statements: found, comment } = parts(raw);
    const named = (s: string) => {
      const match = /^("([^"]*)"|\S+)/.exec(s.trim());
      return match ? (match[2] ?? match[1]).toLowerCase() === wanted : false;
    };
    if (!found.some(named)) {
      out.push(raw);
      continue;
    }
    const kept = found.filter((s) => s.trim().length > 0 && !named(s));
    if (kept.length === 0) continue;
    const indent = /^\s*/.exec(raw)?.[0] ?? "";
    out.push(`${indent}${kept.map((s) => s.trim()).join("; ")}${comment ? ` ${comment}` : ""}`);
  }
  return out.join(nl);
}

/** Splits a statement at its spaces; what stands in quotes is one word. */
function words(statement: string): string[] {
  return [...statement.matchAll(/"([^"]*)"?|[^\s"]+/g)].map((m) => m[1] ?? m[0]);
}

/** A name that the console has to know for a line to do something. */
export interface UsedName {
  /** Zero-based line. */
  line: number;
  name: string;
  /** A command that only hands on others, such as `bind`: with none of those
   *  left it does nothing. */
  handsOn: boolean;
}

/**
 * The names a text needs the console to know: of every statement, of the
 * commands a key or an alias is given, and of the variables that commands such
 * as `toggle` change. Names the text makes itself (`alias`) are left out.
 */
export function usedNames(text: string): UsedName[] {
  const own = new Set<string>();
  const used: UsedName[] = [];
  const bare = (name: string) => name.toLowerCase().replace(/^[+-]/, "");
  const look = (commands: string, line: number, depth = 0) => {
    for (const statement of parts(commands).statements) {
      const [name, first, ...rest] = words(statement);
      if (!name) continue;
      const kind = name.toLowerCase();
      const given = (kind === "alias" || kind === "bind") && rest.length > 0 && depth < 4;
      const variable = kind === "bindtoggle" ? rest[0] : kind === "toggle" || kind === "incrementvar" ? first : undefined;
      used.push({ line, name, handsOn: given || variable !== undefined });
      if (kind === "alias" && first) own.add(bare(first));
      if (given) look(rest.join(" "), line, depth + 1);
      if (variable) used.push({ line, name: variable, handsOn: false });
    }
  };
  text.split(/\r?\n/).forEach((line, i) => look(line, i));
  return used.filter((u) => !own.has(bare(u.name)));
}

/** Turns lines into comments; each keeps its text behind the two slashes. */
export function commentOut(text: string, lines: number[]): string {
  return text
    .split(/\r?\n/)
    .map((raw, i) => (lines.includes(i) ? raw.replace(/^(\s*)/, "$1// ") : raw))
    .join(eol(text));
}
