// Crosshairs people share: 21 values each, no name and no text. So there is
// nothing anybody would have to read and remove.

import { mark, Refusal, whole } from "./checks.js";
import { today } from "./tables.js";

const PAGE = 30;
/** So many that nobody likes yet stay; the newest of them. */
export const UNLIKED_KEPT = 5000;

/** The values in their order, with what makes sense on a screen; as in
 *  `crates/dcmm-core/src/crosshair.rs`. */
const share = [0, 1];
const byte = [0, 255];
const yes = [0, 1];
export const VALUES = [
  ["gap", -50, 100], ["width", 0, 100], ["height", 0, 100], ["pipOpacity", ...share], ["pipOutline", 0, 20], ["pipOutlineGap", 0, 100], ["pipOutlineOpacity", ...share],
  ["pipGapStatic", ...yes], ["pipGapCollapse", ...yes], ["dotSize", 0, 100], ["dotOpacity", ...share], ["dotOutline", 0, 20], ["dotOutlineGap", 0, 100], ["dotOutlineOpacity", ...share],
  ["red", ...byte], ["green", ...byte], ["blue", ...byte], ["outlineRed", ...byte], ["outlineGreen", ...byte], ["outlineBlue", ...byte], ["themed", ...yes],
];
const WHOLE = /^(pipGap(Static|Collapse)|themed|(outline)?(red|green|blue))$/i;

/** The values as they are kept: rounded to hundredths, so that two that look
 *  the same are the same. */
function look(values) {
  if (!Array.isArray(values) || values.length !== VALUES.length) throw new Refusal(400, "that is no crosshair");
  return JSON.stringify(
    values.map((value, i) => {
      const [name, least, most] = VALUES[i];
      if (typeof value !== "number" || !(value >= least && value <= most) || (WHOLE.test(name) && !Number.isInteger(value))) throw new Refusal(400, `${name} of the crosshair is out of its range`);
      return Math.round(value * 100) / 100;
    }),
  );
}

/** `?sort=new|liked&page=1` */
export async function page(db, query) {
  const at = whole(Number(query.get("page") ?? 1), "the page");
  if (at > 1000) throw new Refusal(400, "there are not so many pages");
  const order = query.get("sort") === "new" ? "id DESC" : "likes DESC, id DESC";
  const { results } = await db.prepare(`SELECT id, look, likes, day FROM crosshairs ORDER BY ${order} LIMIT ? OFFSET ?`).bind(PAGE + 1, (at - 1) * PAGE).all();
  return { crosshairs: results.slice(0, PAGE).map(({ id, look, likes, day }) => ({ id, values: JSON.parse(look), likes, day })), more: results.length > PAGE };
}

export async function add(db, sent) {
  const [values, by] = [look(sent.values), mark(sent.by)];
  const there = await db.prepare("SELECT id FROM crosshairs WHERE look = ?").bind(values).first();
  // Somebody had the same idea: it is one crosshair.
  if (there) return { id: there.id, new: false };
  await db.prepare("INSERT INTO crosshairs (look, by, day) VALUES (?, ?, ?) ON CONFLICT (look) DO NOTHING").bind(values, by, today()).run();
  const made = await db.prepare("SELECT id FROM crosshairs WHERE look = ?").bind(values).first();
  return { id: made.id, new: true };
}

/** Only the copy of DCMM that shared it can take it back. */
export async function remove(db, id, sent) {
  const { meta } = await db.prepare("DELETE FROM crosshairs WHERE id = ? AND by = ?").bind(whole(id, "the crosshair"), mark(sent.by)).run();
  if (meta.changes === 0) throw new Refusal(404, "You have no such crosshair there.");
  await db.prepare("DELETE FROM likes WHERE crosshair = ?").bind(id).run();
  return { ok: true };
}

export async function like(db, id, sent) {
  const [crosshair, by] = [whole(id, "the crosshair"), mark(sent.by)];
  if (typeof sent.on !== "boolean") throw new Refusal(400, "on or off?");
  if (!(await db.prepare("SELECT id FROM crosshairs WHERE id = ?").bind(crosshair).first())) throw new Refusal(404, "This crosshair is not shared any more.");
  const change = sent.on ? "INSERT INTO likes (crosshair, by) VALUES (?, ?) ON CONFLICT DO NOTHING" : "DELETE FROM likes WHERE crosshair = ? AND by = ?";
  await db.batch([
    db.prepare(change).bind(crosshair, by),
    db.prepare("UPDATE crosshairs SET likes = (SELECT COUNT(*) FROM likes WHERE crosshair = ?1) WHERE id = ?1").bind(crosshair),
  ]);
  const { likes } = await db.prepare("SELECT likes FROM crosshairs WHERE id = ?").bind(crosshair).first();
  return { likes };
}

/** Once a day: a flood of crosshairs nobody wanted goes. */
export async function tidy(db) {
  const { meta } = await db
    .prepare("DELETE FROM crosshairs WHERE likes = 0 AND id NOT IN (SELECT id FROM crosshairs WHERE likes = 0 ORDER BY id DESC LIMIT ?)")
    .bind(UNLIKED_KEPT)
    .run();
  return meta.changes;
}
