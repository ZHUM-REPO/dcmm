// Pages of one's own on the player page: which tiles are on them, in which
// order, and how wide each is.

/** How many of the four columns a tile takes. */
export type Width = 1 | 2 | 4;

export interface Tile {
  /** Its own name, also when there are two of a kind. */
  id: string;
  kind: TileKind;
  width: Width;
  /** The hero it is about, for tiles that are about one. */
  hero?: number;
}

export interface PlayerPage {
  id: string;
  name: string;
  tiles: Tile[];
}

/** What a tile can show. `widths`: those that make sense; the first is what it starts with. */
export const TILES = {
  won: { name: "Matches won", what: "The share of matches you won, as a ring", widths: [1, 2] },
  kda: { name: "KDA", what: "Kills and assists for each death", widths: [1, 2] },
  souls: { name: "Souls a minute", what: "On average over the matches", widths: [1, 2] },
  played: { name: "Time played", what: "In these matches", widths: [1, 2] },
  streak: { name: "In a row now", what: "Wins or losses since the last change", widths: [1, 2] },
  longest: { name: "Most wins in a row", what: "Your longest run", widths: [1, 2] },
  rank: { name: "Rank", what: "From your latest ranked matches", widths: [1, 2] },
  hero: { name: "One hero", what: "How you do with a hero of your choice", widths: [2, 1, 4] },
  form: { name: "Form", what: "Wins minus losses over your last 50 matches", widths: [4, 2] },
  heroes: { name: "Most played heroes", what: "The first six, with how often you won", widths: [2, 4] },
  best: { name: "Best heroes", what: "By the share of matches won, from ten matches on", widths: [2, 4] },
  days: { name: "Days of the week", what: "How often you play and win on each", widths: [2, 4] },
  activity: { name: "Last 13 weeks", what: "Matches on each day", widths: [2, 4] },
  matches: { name: "Newest matches", what: "The last eight", widths: [2, 4] },
  items: { name: "Items", what: "Those you win more with than usual", widths: [2, 4] },
  people: { name: "On your team", what: "Who you played with most often", widths: [2, 4] },
} as const satisfies Record<string, { name: string; what: string; widths: readonly Width[] }>;

export type TileKind = keyof typeof TILES;

const MOST_PAGES = 12;
const MOST_TILES = 40;
export const LONGEST_NAME = 30;

const isKind = (kind: unknown): kind is TileKind => typeof kind === "string" && Object.hasOwn(TILES, kind);

export const fits = (kind: TileKind, width: unknown): width is Width => (TILES[kind].widths as readonly unknown[]).includes(width);

let last = 0;
const newId = (): string => `${Date.now().toString(36)}-${(last += 1)}`;

export const newTile = (kind: TileKind): Tile => ({ id: newId(), kind, width: TILES[kind].widths[0] });

/** The next width a tile can have, round and round. */
export function wider(tile: Tile): Width {
  const sizes = [...TILES[tile.kind].widths].sort((a, b) => a - b);
  return sizes[(sizes.indexOf(tile.width as never) + 1) % sizes.length];
}

/** A page to start from: something to see at once, and to change. */
export const newPage = (name: string): PlayerPage => ({ id: newId(), name, tiles: (["won", "kda", "streak", "rank", "form", "best", "days"] as const).map(newTile) });

/** What was kept, without anything this DCMM does not know. */
export function parsePages(value: unknown): PlayerPage[] {
  const seen = new Set<string>();
  const fresh = (id: unknown): string => {
    const own = typeof id === "string" && id !== "" && !seen.has(id) ? id : newId();
    seen.add(own);
    return own;
  };
  return (Array.isArray(value) ? value : []).slice(0, MOST_PAGES).flatMap((p): PlayerPage[] => {
    if (typeof p !== "object" || p === null || !Array.isArray(p.tiles)) return [];
    const tiles = p.tiles.slice(0, MOST_TILES).flatMap((t: { id?: unknown; kind?: unknown; width?: unknown; hero?: unknown } | null): Tile[] => {
      if (!t || !isKind(t.kind)) return [];
      const width = fits(t.kind, t.width) ? t.width : TILES[t.kind].widths[0];
      return [{ id: fresh(t.id), kind: t.kind, width, ...(typeof t.hero === "number" ? { hero: t.hero } : {}) }];
    });
    const name = typeof p.name === "string" ? p.name.trim().slice(0, LONGEST_NAME) : "";
    return [{ id: fresh(p.id), name: name || "My page", tiles }];
  });
}

export const canAddPage = (pages: PlayerPage[]): boolean => pages.length < MOST_PAGES;
export const canAddTile = (page: PlayerPage): boolean => page.tiles.length < MOST_TILES;
