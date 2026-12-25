// What the steps of an effect do, by the names the game has for them. Each
// takes its settings once and gives back what it does from then on. Steps that
// need the game's world (walls, other players, sounds) are left out.

/** The ways of drawing that are known (`cards.ts`). */
export const LOOKS = new Set(["RenderSprites", "RenderTrails", "RenderRopes"]);

export { MAKES } from "./makes";
export { HOLDS, PUSHES } from "./pushes";
export { SETS } from "./sets";
export { STARTS } from "./starts";
export { WORKS } from "./works";
