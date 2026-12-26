// Markdown, which mod sources write their texts in, as HTML for `Rich`. HTML
// inside it stays text, and what comes out is sanitized like every text from
// outside (lib/sanitize.ts). It knows what mod pages use: headings, lists,
// quotes, code, tables, links, pictures and emphasis.

/** Longer texts are cut; nobody reads that much about a mod. */
const LONGEST = 100_000;
/** Lists and quotes inside each other. */
const DEEPEST = 8;

const SIGNS: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" };
const escaped = (text: string) => text.replace(/[&<>"]/g, (c) => SIGNS[c]);

/** Whether a picture may be loaded from this address; a link takes its place otherwise. */
type Pictures = (url: string) => boolean;

function inline(source: string, pictures: Pictures): string {
  // Finished pieces wait here, so that nothing inside them is read again. A
  // sign that no text uses stands for each.
  const done: string[] = [];
  const keep = (html: string) => `\uE000${done.push(html) - 1}\uE000`;
  const link = (url: string, label: string) => (/^https:\/\//i.test(url) ? `${keep(`<a href="${url}">`)}${label}${keep("</a>")}` : label);
  const text = escaped(source.replace(/\uE000/g, ""))
    .replace(/(`{1,3})([^`]{1,2000})\1/g, (_, _marks, code: string) => keep(`<code>${code.trim()}</code>`))
    .replace(/\\([\\`*_{}[\]()#+\-.!~|])/g, (_, sign: string) => keep(sign))
    .replace(/!\[([^\]]{0,500})\]\(\s*((?:[^\s()]|\([^\s()]{0,200}\)){1,2000})(?:\s+&quot;[^)]{0,300}&quot;)?\s*\)/g, (_, alt: string, url: string) =>
      pictures(url.replace(/&amp;/g, "&")) ? keep(`<img src="${url}" alt="${alt}">`) : link(url, alt || "Picture"),
    )
    .replace(/\[([^[\]]{1,1000})\]\(\s*((?:[^\s()]|\([^\s()]{0,200}\)){1,2000})(?:\s+&quot;[^)]{0,300}&quot;)?\s*\)/g, (_, label: string, url: string) => link(url, label))
    .replace(/&lt;(https:\/\/[^\s<>]{1,2000}?)&gt;/gi, (_, url: string) => link(url, url))
    .replace(/(^|[\s(])(https:\/\/[^\s<>\uE000]{1,2000})/gi, (_, before: string, found: string) => {
      const end = /[.,;:!?)'*_~]+$/.exec(found)?.[0] ?? "";
      const url = found.slice(0, found.length - end.length);
      return `${before}${link(url, url)}${end}`;
    })
    .replace(/\*\*\*([^*]{1,2000})\*\*\*/g, "<strong><em>$1</em></strong>")
    .replace(/(?<![*\w])\*(?![\s*])([^*]{1,2000})(?<!\s)\*(?![*\w])/g, "<em>$1</em>")
    .replace(/(?<![_\w])_(?![\s_])([^_]{1,2000})(?<!\s)_(?![_\w])/g, "<em>$1</em>")
    .replace(/\*\*(?!\s)([^*]{1,4000})\*\*/g, "<strong>$1</strong>")
    .replace(/(?<!\w)__(?!\s)([^_]{1,4000})__(?!\w)/g, "<strong>$1</strong>")
    .replace(/~~(?!\s)([^~]{1,2000})~~/g, "<del>$1</del>")
    .replace(/(?: {2,}|\\)\n/g, "<br>")
    .replace(/\n/g, " ");
  // A finished piece can hold others (a link around a picture).
  let out = text;
  for (let i = 0; i < 3 && out.includes("\uE000"); i++) out = out.replace(/\uE000(\d+)\uE000/g, (_, n: string) => done[Number(n)] ?? "");
  return out;
}

const FENCE = /^ {0,3}(`{3,}|~{3,})/;
const HEADING = /^ {0,3}(#{1,6})[ \t]+(.*)$/;
const RULE = /^ {0,3}([-*_])[ \t]*(?:\1[ \t]*){2,}$/;
const QUOTE = /^ {0,3}>[ ]?/;
const ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])([ \t]+|$)/;
const TABLE_LINE = /^ {0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;
const blank = (line: string | undefined) => line === undefined || line.trim() === "";

function cells(line: string): string[] {
  return line
    .trim()
    .replace(/^\||\|$/g, "")
    .split("|")
    .map((c) => c.trim());
}

function blocks(lines: string[], pictures: Pictures, depth: number): string[] {
  const out: string[] = [];
  const inside = (part: string[]) => (depth >= DEEPEST ? [`<p>${inline(part.join("\n"), pictures)}</p>`] : blocks(part, pictures, depth + 1));
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (blank(line)) {
      i++;
      continue;
    }
    const fence = FENCE.exec(line)?.[1];
    if (fence) {
      const code: string[] = [];
      for (i++; i < lines.length && !lines[i].trim().startsWith(fence); i++) code.push(lines[i]);
      i++;
      out.push(`<pre><code>${escaped(code.join("\n"))}</code></pre>`);
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      // The page's own headings end at the third level.
      const level = Math.min(6, heading[1].length + 3);
      out.push(`<h${level}>${inline(heading[2].replace(/[ \t]+#+[ \t]*$/, ""), pictures)}</h${level}>`);
      i++;
      continue;
    }
    if (RULE.test(line)) {
      out.push("<hr>");
      i++;
      continue;
    }
    if (QUOTE.test(line)) {
      const quoted: string[] = [];
      for (; i < lines.length && QUOTE.test(lines[i]); i++) quoted.push(lines[i].replace(QUOTE, ""));
      out.push(`<blockquote>${inside(quoted).join("")}</blockquote>`);
      continue;
    }
    const first = ITEM.exec(line);
    if (first) {
      const ordered = /\d/.test(first[2]);
      const items: string[] = [];
      while (i < lines.length) {
        const mark = ITEM.exec(lines[i]);
        if (!mark || /\d/.test(mark[2]) !== ordered || RULE.test(lines[i])) break;
        const width = mark[0].length;
        const own = [lines[i].slice(width)];
        for (i++; i < lines.length; i++) {
          const next = lines[i];
          const indent = next.length - next.trimStart().length;
          if (blank(next)) {
            // A gap belongs to the item when more of it follows.
            const after = lines[i + 1];
            if (blank(after) || (after as string).length - (after as string).trimStart().length < 2) break;
            own.push("");
          } else if (indent >= 2) own.push(next.slice(Math.min(indent, width)));
          else if (ITEM.test(next) || HEADING.test(next) || FENCE.test(next) || QUOTE.test(next) || RULE.test(next)) break;
          else own.push(next);
        }
        const parts = inside(own);
        items.push(`<li>${parts.length > 0 && !own.includes("") ? parts.join("").replace(/^<p>([\s\S]*?)<\/p>/, "$1") : parts.join("")}</li>`);
        while (i < lines.length && blank(lines[i]) && ITEM.test(lines[i + 1] ?? "")) i++;
      }
      out.push(ordered ? `<ol>${items.join("")}</ol>` : `<ul>${items.join("")}</ul>`);
      continue;
    }
    if (line.includes("|") && TABLE_LINE.test(lines[i + 1] ?? "") && cells(line).length === cells(lines[i + 1]).length) {
      const head = cells(line);
      const rows: string[][] = [];
      for (i += 2; i < lines.length && !blank(lines[i]) && lines[i].includes("|"); i++) rows.push(cells(lines[i]));
      const row = (all: string[], tag: string) => `<tr>${head.map((_, n) => `<${tag}>${inline(all[n] ?? "", pictures)}</${tag}>`).join("")}</tr>`;
      out.push(`<table><thead>${row(head, "th")}</thead><tbody>${rows.map((r) => row(r, "td")).join("")}</tbody></table>`);
      continue;
    }
    const text: string[] = [];
    for (; i < lines.length && !blank(lines[i]); i++) {
      const next = lines[i];
      if (text.length > 0 && (FENCE.test(next) || HEADING.test(next) || RULE.test(next) || QUOTE.test(next) || ITEM.test(next))) break;
      text.push(next.trimStart());
    }
    out.push(`<p>${inline(text.join("\n"), pictures)}</p>`);
  }
  return out;
}

export function markdownToHtml(text: string, pictures: Pictures): string {
  return blocks(text.slice(0, LONGEST).replace(/\r\n?/g, "\n").replace(/\t/g, "    ").split("\n"), pictures, 0).join("");
}

/** A text without Markdown: its paragraphs and lines as they are. */
export function plainToHtml(text: string): string {
  return text
    .slice(0, LONGEST)
    .replace(/\r\n?/g, "\n")
    .split(/\n{2,}/)
    .filter((part) => part.trim() !== "")
    .map((part) => `<p>${escaped(part.trim()).replace(/\n/g, "<br>")}</p>`)
    .join("");
}
