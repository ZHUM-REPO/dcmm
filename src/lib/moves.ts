// The game's animations by names a player understands. The files are called
// the same for nearly every hero (`weapon_run_n`, `ui_hero_select`); what is
// not listed here is shown under its own name.

export interface Move {
  /** The clip's file. */
  path: string;
  /** Its name: `weapon_run_n`. */
  name: string;
  /** The ability it belongs to. */
  ability?: string;
}

/** What a model can be shown in. */
export interface Moves {
  list: Move[];
  /** The model itself names no animations: these are the game's, which it gets when DCMM fixes it. */
  lent: boolean;
}

interface MoveGroup {
  label: string;
  moves: { move: Move; label: string }[];
}

const POSES: Record<string, string> = {
  ui_hero_select: "Hero selection",
  ui_main_menu: "Main menu",
  ui_hero_info: "Hero page",
  ui_matchmaking: "Looking for a match",
  ui_hero_pose: "Posing",
  ui_pose: "Posing",
  ui_hero_spicy_idle: "Showing off",
  ui_hero_emote: "Emote",
  ui_hero_emote_01: "Emote",
  ui_hero_mvp: "Best player",
  ui_postgame: "After the match",
  ui_shop: "At the shop",
  ui_shop_idle: "At the shop, waiting",
  out_of_combat_stand_idle: "Standing at ease",
  out_of_combat_idle: "Standing at ease",
  weapon_stand_idle: "Standing, weapon up",
  item_stand_idle: "Standing, using an item",
  hideout_stand_idle: "Standing in the hideout",
  idle_hideout: "Waiting in the hideout",
  zoomed_stand_idle: "Standing, taking aim",
  shopping_idle: "Buying items",
  shopping_stand_idle: "Buying items",
  respawn_countdown_idle: "Waiting to be back",
  weapon_crouch_idle: "Crouching, weapon up",
  out_of_combat_crouch_idle: "Crouching",
  sleep_idle: "Asleep",
  sleep_stand_idle: "Asleep",
};

const MOVING: Record<string, string> = {
  out_of_combat_run_n: "Running",
  weapon_run_n: "Running, weapon up",
  weapon_run_s: "Running backwards",
  out_of_combat_crouch_run_n: "Sneaking",
  weapon_crouch_run_n: "Sneaking, weapon up",
  slide_start: "Starting to slide",
  slide_loop: "Sliding",
  slide_getup: "Getting up from a slide",
  dash_ground: "Dash",
  dash_air_forward: "Dash in the air",
  jump_ground: "Jump",
  in_air_loop_apex: "In the air",
  in_air_loop_down: "Falling",
  landing_impact: "Landing",
  landing_impact_idle: "Landing",
  mantle_32: "Over a low ledge",
  mantle_64: "Over a ledge",
  mantle_96: "Up a wall",
  mantle_128: "Up a high wall",
  rope_climb_idle: "On a rope",
  rope_climb_up: "Up a rope",
  rope_climb_down: "Down a rope",
  zipline_attached_start: "Taking the zipline",
  zipline_attached_loop: "On the zipline",
  wall_attach_forward: "At a wall",
};

const FIGHTING: Record<string, string> = {
  shoot_idle: "Shooting",
  shoot_idle_l: "Shooting, left hand",
  shoot_idle_r: "Shooting, right hand",
  reload_idle: "Reloading",
  reload_stand_idle: "Reloading",
  reload_idle_quick: "Reloading quickly",
  reload_run: "Reloading while running",
  melee_quick_1: "Light melee",
  melee_quick_2: "Light melee, second hit",
  melee_start: "Heavy melee, winding up",
  melee_dash: "Heavy melee, dash",
  melee_hit: "Heavy melee, hit",
  parry: "Parry",
  parry_success: "Parry, successful",
  throw: "Throwing",
  flinch_back: "Hit from the front",
  knockdown_small: "Staggering",
  knockdown_medium_loop: "Stunned",
  knockdown_large_start: "Knocked down",
  knockdown_large_loop: "On the ground",
  knockdown_large_getup: "Getting up",
  lift_loop: "Lifted up",
  death_run_01: "Death while running",
  death_idle_01: "Death",
  death_idle_02: "Death, another one",
  death_in_air: "Death in the air",
};

/** What every hero has begins with one of these. Anything else is something
 *  this one alone can do, which is an ability as a rule. */
const COMMON = /^(aim|corner|dash|death|flinch|hideout|holster|idle|in_air|invis|item|jump|knockdown|land|landing|lift|loco|mantle|melee|out_of_combat|parry|reload|respawn|rope|run|shoot|shopping|sleep|slide|throw|turn|ui|unholster|wall|weapon|zipline|zoomed)(_|$)/;

/** Directions at the end of a name: `run_ne`. */
const WAYS: Record<string, string> = { n: "forward", s: "backward", e: "right", w: "left", ne: "forward right", nw: "forward left", se: "backward right", sw: "backward left", center: "on the spot" };

/** "ability_sleep_dagger" as "sleep dagger". */
function words(name: string): string {
  const parts = name.split("_").filter(Boolean);
  const way = parts.length > 1 ? WAYS[parts.at(-1)!] : undefined;
  const text = way ? `${parts.slice(0, -1).join(" ")}, ${way}` : parts.join(" ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function moveLabel(name: string): string {
  return POSES[name] ?? MOVING[name] ?? FIGHTING[name] ?? words(name.replace(/^ability_/, ""));
}

/** The animations in the order they are offered in. */
export function groupMoves(moves: Move[]): MoveGroup[] {
  const left = new Map(moves.map((m) => [m.name, m]));
  const used = new Set<string>();
  const known = (label: string, names: Record<string, string>): MoveGroup => ({
    label,
    moves: Object.entries(names).flatMap(([name, usual]) => {
      const move = left.get(name);
      if (!move) return [];
      left.delete(name);
      // The second of two that would be called the same goes by its own name.
      const label = used.has(usual) ? words(name) : usual;
      used.add(usual);
      return [{ move, label }];
    }),
  });
  const groups = [known("Poses", POSES), known("Moving", MOVING), known("Fighting", FIGHTING)];
  const rest = moves.filter((m) => left.has(m.name)).map((move) => ({ move, label: moveLabel(move.name) }));
  // One group for each ability by its name, then those whose ability is not known.
  const abilities = [...new Set(rest.flatMap(({ move }) => move.ability ?? []))].sort((a, b) => a.localeCompare(b));
  groups.push(...abilities.map((label) => ({ label, moves: rest.filter(({ move }) => move.ability === label) })));
  const others = rest.filter(({ move }) => !move.ability);
  const own = ({ move }: { move: Move }) => !COMMON.test(move.name);
  groups.push({ label: abilities.length > 0 ? "Other abilities" : "Abilities", moves: others.filter(own) }, { label: "Everything else", moves: others.filter((m) => !own(m)) });
  return groups.filter((g) => g.moves.length > 0);
}

/** What a model is shown in at first: the best of these that it has. */
export const FIRST = ["ui_hero_select", "ui_main_menu", "ui_hero_pose", "ui_pose", "out_of_combat_stand_idle", "out_of_combat_idle", "weapon_stand_idle", "hideout_stand_idle", "idle_hideout"];

export function firstMove(moves: Move[]): Move | null {
  const named = (name: string) => moves.find((m) => m.name === name);
  return FIRST.map(named).find(Boolean) ?? moves.find((m) => /idle/.test(m.name) && !/crouch|aim|sleep|death/.test(m.name)) ?? null;
}
