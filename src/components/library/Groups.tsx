// The Mods Library by group: a section for each, with a switch for all of it.
// Mods go into another group by dragging them there (list view) or through
// their menu; the load order stays what it is.

import { closestCenter, DndContext, KeyboardSensor, PointerSensor, pointerWithin, useDroppable, useSensor, useSensors, type CollisionDetection } from "@dnd-kit/core";
import { SortableContext, sortableKeyboardCoordinates } from "@dnd-kit/sortable";
import { ArrowDown, ArrowUp, ChevronDown, ChevronRight, Copy, FolderPlus, Pencil, Shuffle, Trash2 } from "lucide-react";
import { useState, type ReactNode } from "react";
import { plural } from "../../lib/format";
import { changed, groupOf, groupsOf, moved, placed } from "../../lib/groups";
import { logger } from "../../lib/log";
import { readPref, writePref } from "../../lib/prefs";
import type { InstalledMod, ModGroup } from "../../lib/types";
import { useApp } from "../../store/app";
import { Badge, Button, Toggle } from "../ui";
import { CopyGroups, GroupName } from "./GroupDialogs";

type Listed = { mod: InstalledMod; enabled: boolean };

const FOLDED_PREF = "library-folded";
/** The section of the mods that are in no group, among the places to drop. */
const LOOSE = "group:";

/** What is under the pointer; from the keyboard, what is nearest. */
const target: CollisionDetection = (args) => {
  const within = pointerWithin(args);
  return within.length > 0 ? within : closestCenter(args);
};

interface GroupedProps {
  /** Every mod in load order, and those that pass the search and the filters. */
  all: Listed[];
  shown: Listed[];
  filtering: boolean;
  view: "grid" | "list";
  children: (item: Listed) => ReactNode;
}

export function GroupedMods({ all, shown, filtering, view, children }: GroupedProps) {
  const groups = useApp((s) => groupsOf(s.library));
  const profiles = useApp((s) => s.library.profiles.profiles.length);
  const setGroups = useApp((s) => s.setGroups);
  const [folded, setFoldedState] = useState<string[]>(() => (readPref(FOLDED_PREF) ?? "").split(" ").filter(Boolean));
  const [naming, setNaming] = useState<ModGroup | "new" | null>(null);
  const [copying, setCopying] = useState(false);
  const [over, setOver] = useState<string | null>(null);
  const setFolded = (next: string[]) => {
    // Those of groups that are gone are forgotten here.
    writePref(FOLDED_PREF, next.filter((id) => id === LOOSE || useApp.getState().library.profiles.profiles.some((p) => p.groups?.some((g) => g.id === id))).join(" "));
    setFoldedState(next);
  };
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  /** The section something belongs to that a mod is dragged over: its group's id, or LOOSE. */
  const sectionAt = (id: string) => (id.startsWith("group:") ? id.slice(6) || LOOSE : (groupOf(groups, id)?.id ?? LOOSE));

  const sections: { group: ModGroup | null; items: Listed[] }[] = [
    ...groups.map((group) => ({ group, items: shown.filter(({ mod }) => group.mods.includes(mod.id)) })),
    { group: null, items: shown.filter(({ mod }) => !groupOf(groups, mod.id)) },
  ];
  const allFolded = groups.every((g) => folded.includes(g.id));
  return (
    <>
      <div className="row wrap group-tools">
        <Button size="sm" icon={<FolderPlus size={14} aria-hidden />} onClick={() => setNaming("new")}>
          New group
        </Button>
        {groups.length > 1 && (
          <Button size="sm" variant="ghost" onClick={() => setFolded(allFolded ? [] : [...groups.map((g) => g.id), LOOSE])}>
            {allFolded ? "Unfold all" : "Fold all"}
          </Button>
        )}
        {groups.length > 0 && profiles > 1 && (
          <Button size="sm" variant="ghost" icon={<Copy size={14} aria-hidden />} onClick={() => setCopying(true)}>
            Copy to another profile…
          </Button>
        )}
        <span className="faint small">
          {groups.length === 0
            ? "A group holds mods that belong together, and switches them all at once. Make one, or right-click a mod and choose Group."
            : view === "list"
              ? "Drag a mod into another group, or right-click it and choose Group."
              : "Right-click a mod and choose Group to put it into another one."}
        </span>
      </div>
      <DndContext
        sensors={sensors}
        collisionDetection={target}
        onDragOver={(e) => setOver(e.over ? sectionAt(String(e.over.id)) : null)}
        onDragCancel={() => setOver(null)}
        onDragEnd={(e) => {
          setOver(null);
          const mod = all.find((a) => a.mod.id === e.active.id)?.mod;
          if (!e.over || !mod) return;
          const into = sectionAt(String(e.over.id));
          if (into === sectionAt(mod.id)) return;
          logger.debug(`mods library: "${mod.name}" is dragged into another group`);
          const name = groups.find((g) => g.id === into)?.name;
          void setGroups(placed(groups, [mod.id], into === LOOSE ? null : into), name ? `"${mod.name}" is in "${name}" now` : `"${mod.name}" is in no group now`);
        }}
      >
        {sections
          .filter(({ group, items }) => (groups.length > 0 || !group) && (!filtering || items.length > 0))
          .map(({ group, items }) => (
            <Section
              key={group?.id ?? LOOSE}
              group={group}
              place={group ? groups.indexOf(group) : -1}
              mods={group ? all.filter(({ mod }) => group.mods.includes(mod.id)) : null}
              headed={groups.length > 0}
              folded={folded.includes(group?.id ?? LOOSE)}
              over={over === (group?.id ?? LOOSE)}
              onFold={() => {
                const id = group?.id ?? LOOSE;
                setFolded(folded.includes(id) ? folded.filter((f) => f !== id) : [...folded, id]);
              }}
              onRename={() => setNaming(group)}
            >
              {items.length === 0 ? (
                <p className="faint small group-empty">{group ? "Nothing in it yet." : "Every mod is in a group."}</p>
              ) : (
                <SortableContext items={items.map(({ mod }) => mod.id)} strategy={() => null}>
                  <ul className={view === "grid" ? "mod-grid" : "mod-list"}>{items.map(children)}</ul>
                </SortableContext>
              )}
            </Section>
          ))}
      </DndContext>
      {naming && <GroupName group={naming === "new" ? null : naming} onClose={() => setNaming(null)} />}
      {copying && <CopyGroups onClose={() => setCopying(false)} />}
    </>
  );
}

interface SectionProps {
  /** null: the mods that are in no group. */
  group: ModGroup | null;
  /** Which one of the groups it is. */
  place: number;
  /** All mods of the group, whatever is filtered. */
  mods: Listed[] | null;
  /** With a line above it; not where there are no groups at all. */
  headed: boolean;
  folded: boolean;
  /** A mod is held over it. */
  over: boolean;
  onFold: () => void;
  onRename: () => void;
  children: ReactNode;
}

function Section({ group, place, mods, headed, folded, over, onFold, onRename, children }: SectionProps) {
  const groups = useApp((s) => groupsOf(s.library));
  const setGroups = useApp((s) => s.setGroups);
  const setManyEnabled = useApp((s) => s.setManyEnabled);
  const busy = useApp((s) => s.busy.groups || s.busy.selection);
  const { setNodeRef } = useDroppable({ id: `group:${group?.id ?? ""}` });
  const on = mods?.filter((m) => m.enabled).length ?? 0;
  const allOn = !!mods && mods.length > 0 && on === mods.length;
  return (
    <section ref={setNodeRef} className={`mod-group${over ? " over" : ""}`} aria-label={group ? group.name : "Mods in no group"}>
      {headed && (
        <div className="group-head">
          <button type="button" className="group-fold" aria-expanded={!folded} onClick={onFold}>
            {folded ? <ChevronRight size={16} aria-hidden /> : <ChevronDown size={16} aria-hidden />}
            <span className="group-name">{group ? group.name : "In no group"}</span>
            {mods && <span className="faint small">{mods.length === 0 ? "empty" : `${on} of ${mods.length} on`}</span>}
          </button>
          {group && mods && (
            <span className="group-actions">
              {group.shuffle && (
                <Badge tone="accent" title={mods.length < 2 ? "It needs two mods to choose from" : `"Launch modded" puts one of its mods on, another one each time, and the others off`}>
                  <Shuffle size={11} aria-hidden /> One at random
                </Badge>
              )}
              <button
                type="button"
                className={`mini${group.shuffle ? " accent" : ""}`}
                aria-pressed={group.shuffle}
                aria-label={`One mod of ${group.name} at random at every launch`}
                title={group.shuffle ? "Stop choosing one at random" : `At every "Launch modded", put one of its mods on at random and the others off`}
                disabled={busy}
                onClick={() => void setGroups(changed(groups, group.id, { shuffle: !group.shuffle }), group.shuffle ? `"${group.name}" stays as it is at a launch` : `One mod of "${group.name}" is on at every launch, at random`)}
              >
                <Shuffle size={14} aria-hidden />
              </button>
              <button type="button" className="mini" aria-label={`Rename ${group.name}`} title="Rename" onClick={onRename}>
                <Pencil size={14} aria-hidden />
              </button>
              <button type="button" className="mini" aria-label={`Move ${group.name} up`} title="Move the group up" disabled={busy || place === 0} onClick={() => void setGroups(moved(groups, group.id, -1))}>
                <ArrowUp size={14} aria-hidden />
              </button>
              <button type="button" className="mini" aria-label={`Move ${group.name} down`} title="Move the group down" disabled={busy || place === groups.length - 1} onClick={() => void setGroups(moved(groups, group.id, 1))}>
                <ArrowDown size={14} aria-hidden />
              </button>
              <button
                type="button"
                className="mini danger"
                aria-label={`Remove the group ${group.name}`}
                title="Remove the group; its mods stay"
                disabled={busy}
                onClick={() => void setGroups(groups.filter((g) => g.id !== group.id), `The group "${group.name}" is gone${mods.length > 0 ? `; its ${mods.length === 1 ? "mod is" : `${mods.length} mods are`} still here` : ""}`)}
              >
                <Trash2 size={14} aria-hidden />
              </button>
              {!group.shuffle && (
                <Toggle
                  checked={allOn}
                  disabled={busy || mods.length === 0}
                  label={allOn ? `Disable all ${plural(mods.length, "mod")} of ${group.name}` : `Enable all ${plural(mods.length, "mod")} of ${group.name}`}
                  onChange={(wanted) =>
                    void setManyEnabled(
                      mods.filter((m) => m.enabled !== wanted).map((m) => m.mod.id),
                      wanted,
                    )
                  }
                />
              )}
            </span>
          )}
        </div>
      )}
      {!folded && children}
    </section>
  );
}
