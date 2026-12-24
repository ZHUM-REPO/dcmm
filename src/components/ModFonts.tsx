import { useEffect, useState } from "react";
import { Type } from "lucide-react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import type { InstalledMod, ModFont } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Notice, Toggle } from "./ui";

/** So many are shown before "Show all". */
const SHOWN = 4;

/** Loads a font of a mod for this window, to show a line in it. */
function useSample(mod: InstalledMod, font: ModFont) {
  const [family, setFamily] = useState<string | null>(null);
  useEffect(() => {
    let face: FontFace | null = null;
    let gone = false;
    const name = `mod-font-${mod.id}-${font.file}`.replace(/[^\w-]+/g, "-");
    api
      .modFontBytes(mod.id, font.file)
      .then((bytes) => new FontFace(name, bytes).load())
      .then((loaded) => {
        if (gone) return;
        face = loaded;
        document.fonts.add(face);
        setFamily(name);
      })
      .catch((e: unknown) => logger.warn(`mod fonts: ${font.file} cannot be shown`, e));
    return () => {
      gone = true;
      if (face) document.fonts.delete(face);
    };
  }, [mod.id, mod.updatedAt, font.file]);
  return family;
}

/** What became of it, in a few words. */
function state(font: ModFont, off: boolean) {
  if (font.problem) return <span className="warning-text small">Could not be put into the game: {font.problem}</span>;
  if (font.beatenBy) return <span className="muted small">"{font.beatenBy}" is higher up and has one of this name, so that one is used</span>;
  if (off || !font.inGame) return <span className="faint small">Not in the game now</span>;
  if (font.same) return <span className="muted small">The same as the game's own</span>;
  return font.replaces ? <Badge tone="warning">In place of the game's own</Badge> : <Badge tone="success">In the game</Badge>;
}

function FontRow({ mod, font }: { mod: InstalledMod; font: ModFont }) {
  const family = useSample(mod, font);
  const style = font.style && font.style !== "Regular" ? ` ${font.style}` : "";
  return (
    <li className="mod-font">
      <div className="mod-font-sample" style={family ? { fontFamily: `"${family}"` } : undefined} data-shown={family ? "true" : undefined} aria-hidden>
        {family ? "Souls 12,450 · 07:35" : "…"}
      </div>
      <div className="mod-font-about">
        <span className="truncate">
          {font.family ? `${font.family}${style}` : font.file} {font.family && <span className="mono faint small">{font.file}</span>}
        </span>
        {state(font, mod.fontsOff ?? false)}
      </div>
    </li>
  );
}

/** The fonts a mod brings: what they look like, whether the game has them, and
 *  a switch for them. Nothing for a mod without any. */
export function ModFonts({ mod }: { mod: InstalledMod }) {
  const revision = useApp((s) => s.library.revision);
  const patched = useApp((s) => s.game.gameinfo?.patched ?? false);
  const busy = useApp((s) => s.busy[`fonts:${mod.id}`]);
  const setModFonts = useApp((s) => s.setModFonts);
  const [fonts, setFonts] = useState<ModFont[]>([]);
  const [all, setAll] = useState(false);
  useEffect(() => {
    let gone = false;
    api
      .modFonts(mod.id)
      .then((found) => !gone && setFonts(found))
      .catch((e: unknown) => logger.warn(`mod fonts: those of "${mod.name}" could not be listed`, e));
    return () => {
      gone = true;
    };
  }, [mod.id, mod.name, revision, patched]);
  if (fonts.length === 0) return null;
  const off = mod.fontsOff ?? false;
  const replaced = fonts.filter((f) => f.replaces && f.inGame).length;
  return (
    <section className="game-version mod-fonts">
      <div className="row mod-fonts-head">
        <h3>
          <Type size={15} aria-hidden /> Fonts
        </h3>
        <label className="row small">
          <span>Use them in the game</span>
          <Toggle checked={!off} label="Use the fonts of this mod" disabled={busy} onChange={(on) => void setModFonts(mod.id, on)} />
        </label>
      </div>
      <p className="faint small">
        The game does not find fonts inside a mod, so DCMM puts {fonts.length === 1 ? "this one" : "these"} into the game's folder of fonts while the mod is on.
      </p>
      {replaced > 0 && !off && (
        <Notice tone="info">
          {plural(replaced, "font")} {replaced === 1 ? "has" : "have"} the name of one of the game's own, so text all over the game changes. The game's {replaced === 1 ? "is" : "are"} kept
          and {replaced === 1 ? "comes" : "come"} back when the mod or this switch is off.
        </Notice>
      )}
      <ul className="game-version-list">
        {fonts.slice(0, all ? undefined : SHOWN).map((font) => (
          <FontRow key={font.file} mod={mod} font={font} />
        ))}
      </ul>
      {fonts.length > SHOWN && !all && (
        <Button size="sm" variant="ghost" onClick={() => setAll(true)}>
          Show all {fonts.length}
        </Button>
      )}
    </section>
  );
}
