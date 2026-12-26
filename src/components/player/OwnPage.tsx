// A page of one's own on the player page: tiles to add, drag, widen and take
// away.

import { closestCenter, DndContext, type DragEndEvent, KeyboardSensor, PointerSensor, useSensor, useSensors } from "@dnd-kit/core";
import { arrayMove, SortableContext, sortableKeyboardCoordinates, useSortable } from "@dnd-kit/sortable";
import { Check, GripVertical, MoveHorizontal, Pencil, Plus, Trash2, X } from "lucide-react";
import { useState } from "react";
import { canAddTile, LONGEST_NAME, newTile, type PlayerPage, type Tile, type TileKind, TILES, wider } from "../../lib/playerPages";
import type { PlayerMatch } from "../../lib/types";
import { MatchDialog } from "../MatchDialog";
import { Button, Empty } from "../ui";
import { heroName } from "./parts";
import { type Around, Widget } from "./Widgets";

const WIDTHS = { 1: "a quarter", 2: "half", 4: "the whole width" } as const;

function OwnTile({ tile, around, editing, onChange, onRemove }: { tile: Tile; around: Around; editing: boolean; onChange: (patch: Partial<Tile>) => void; onRemove: () => void }) {
  const { attributes, listeners, setNodeRef, transform, isDragging, isOver } = useSortable({ id: tile.id, disabled: !editing });
  const { name, widths } = TILES[tile.kind];
  const played = around.record.heroes;
  return (
    <div
      ref={setNodeRef}
      className={`own-tile wide-${tile.width}${editing ? " editing" : ""}${isDragging ? " dragging" : ""}${isOver && !isDragging ? " over" : ""}`}
      style={transform && isDragging ? { transform: `translate(${transform.x}px, ${transform.y}px)` } : undefined}
      data-tile={tile.kind}
    >
      {editing && (
        <div className="own-tools">
          <button type="button" className="mini" aria-label={`Move ${name}`} title="Drag it to another place" {...attributes} {...listeners}>
            <GripVertical size={14} aria-hidden />
          </button>
          <span className="grow truncate small">{name}</span>
          {tile.kind === "hero" && (
            <select className="input" aria-label="Hero of this tile" value={tile.hero ?? played[0]?.heroId ?? ""} onChange={(e) => onChange({ hero: Number(e.target.value) })}>
              {played.map((h) => (
                <option key={h.heroId} value={h.heroId}>
                  {heroName(around.heroes, h.heroId)}
                </option>
              ))}
            </select>
          )}
          {widths.length > 1 && (
            <button type="button" className="mini" aria-label={`Width of ${name}`} title={`It takes ${WIDTHS[tile.width]}. Click for ${WIDTHS[wider(tile)]}.`} onClick={() => onChange({ width: wider(tile) })}>
              <MoveHorizontal size={14} aria-hidden />
            </button>
          )}
          <button type="button" className="mini danger" aria-label={`Remove ${name}`} title="Take it off the page" onClick={onRemove}>
            <X size={14} aria-hidden />
          </button>
        </div>
      )}
      {/* While the page is changed, a click on a tile is meant for the tile. */}
      <div className="own-inside" inert={editing}>
        <Widget tile={tile} around={around} />
      </div>
    </div>
  );
}

interface Props {
  page: PlayerPage;
  around: Omit<Around, "onOpen">;
  editing: boolean;
  onEditing: (on: boolean) => void;
  onChange: (page: PlayerPage) => void;
  onDelete: () => void;
}

export function OwnPage({ page, around, editing, onEditing, onChange, onDelete }: Props) {
  const [open, setOpen] = useState<PlayerMatch | null>(null);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  const setTiles = (tiles: Tile[]) => onChange({ ...page, tiles });
  const drop = ({ active, over }: DragEndEvent) => {
    const [from, to] = [active.id, over?.id].map((id) => page.tiles.findIndex((t) => t.id === id));
    if (from >= 0 && to >= 0 && from !== to) setTiles(arrayMove(page.tiles, from, to));
  };
  return (
    <section className="own-page" aria-label={page.name}>
      <div className="row wrap own-head">
        {editing ? (
          <>
            <input className="input" aria-label="Name of this page" value={page.name} maxLength={LONGEST_NAME} onChange={(e) => onChange({ ...page, name: e.target.value })} />
            <span className="grow" />
            <Button size="sm" variant="ghost" icon={<Trash2 size={14} aria-hidden />} onClick={onDelete}>
              Delete this page
            </Button>
            <Button size="sm" variant="primary" icon={<Check size={14} aria-hidden />} onClick={() => onEditing(false)}>
              Done
            </Button>
          </>
        ) : (
          <>
            <span className="grow" />
            <Button size="sm" variant="ghost" icon={<Pencil size={14} aria-hidden />} onClick={() => onEditing(true)}>
              Change this page
            </Button>
          </>
        )}
      </div>

      {page.tiles.length === 0 && !editing && <Empty title="Nothing on this page yet">"Change this page" puts tiles on it.</Empty>}
      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={drop}>
        <SortableContext items={page.tiles.map((t) => t.id)} strategy={() => null}>
          <div className="own-grid">
            {page.tiles.map((tile) => (
              <OwnTile
                key={tile.id}
                tile={tile}
                around={{ ...around, onOpen: setOpen }}
                editing={editing}
                onChange={(patch) => setTiles(page.tiles.map((t) => (t.id === tile.id ? { ...t, ...patch } : t)))}
                onRemove={() => setTiles(page.tiles.filter((t) => t.id !== tile.id))}
              />
            ))}
          </div>
        </SortableContext>
      </DndContext>

      {editing && (
        <section className="own-more" aria-label="Tiles to add">
          <h3>Add a tile</h3>
          <div className="own-choice">
            {(Object.keys(TILES) as TileKind[]).map((kind) => (
              <button key={kind} type="button" disabled={!canAddTile(page)} onClick={() => setTiles([...page.tiles, newTile(kind)])}>
                <Plus size={14} aria-hidden />
                <span>
                  <strong>{TILES[kind].name}</strong>
                  <span className="muted small">{TILES[kind].what}</span>
                </span>
              </button>
            ))}
          </div>
        </section>
      )}
      {open && <MatchDialog match={open} accountId={around.data.player.accountId} heroes={around.heroes} onClose={() => setOpen(null)} />}
    </section>
  );
}
