// The small windows about groups: into which one mods go, a group's name,
// and handing the groups to another profile.

import { useState } from "react";
import { plural } from "../../lib/format";
import { changed, groupOf, groupsOf, placed, withNew } from "../../lib/groups";
import type { InstalledMod, ModGroup } from "../../lib/types";
import { useApp } from "../../store/app";
import { Button, Modal } from "../ui";

const NEW = "new";

/** Which group these mods are in. */
export function GroupDialog({ mods, onClose }: { mods: InstalledMod[]; onClose: () => void }) {
  const groups = useApp((s) => groupsOf(s.library));
  const setGroups = useApp((s) => s.setGroups);
  const busy = useApp((s) => s.busy.groups);
  const now = new Set(mods.map((m) => groupOf(groups, m.id)?.id ?? ""));
  // Without a group yet, a new one is the only thing to do here.
  const [into, setInto] = useState<string | null>(groups.length === 0 ? NEW : now.size === 1 ? [...now][0] : null);
  const [name, setName] = useState("");
  const what = mods.length === 1 ? `"${mods[0].name}"` : plural(mods.length, "mod");
  const ids = mods.map((m) => m.id);
  const ready = into !== null && (into !== NEW || name.trim() !== "");
  const save = async () => {
    if (!ready) return;
    const are = mods.length === 1 ? "is" : "are";
    const done =
      into === NEW
        ? await setGroups(withNew(groups, name.trim(), ids), `${what} ${are} in the new group "${name.trim()}"`)
        : await setGroups(placed(groups, ids, into || null), into ? `${what} ${are} in "${groups.find((g) => g.id === into)?.name}" now` : `${what} ${are} in no group now`);
    if (done) onClose();
  };
  return (
    <Modal
      size="sm"
      title={mods.length === 1 ? `Group of ${what}` : `Group of ${what}`}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" busy={busy} disabled={!ready} onClick={() => void save()}>
            Save
          </Button>
        </>
      }
    >
      <form
        className="group-choice"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        {groups.length > 0 && (
          <label className="row">
            <input type="radio" name="group" checked={into === ""} onChange={() => setInto("")} /> No group
          </label>
        )}
        {groups.map((g) => (
          <label key={g.id} className="row">
            <input type="radio" name="group" checked={into === g.id} onChange={() => setInto(g.id)} /> {g.name} <span className="faint small">{plural(g.mods.length, "mod")}</span>
          </label>
        ))}
        <label className="row">
          {groups.length > 0 && <input type="radio" name="group" checked={into === NEW} onChange={() => setInto(NEW)} />}
          <input
            className="input grow"
            aria-label="Name of a new group"
            placeholder={groups.length > 0 ? "A new group" : "Name of the group, e.g. Announcers"}
            maxLength={48}
            autoFocus={groups.length === 0}
            value={name}
            onFocus={() => setInto(NEW)}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
      </form>
    </Modal>
  );
}

/** The name of a group; `group` null: a new, empty one. */
export function GroupName({ group, onClose }: { group: ModGroup | null; onClose: () => void }) {
  const groups = useApp((s) => groupsOf(s.library));
  const setGroups = useApp((s) => s.setGroups);
  const busy = useApp((s) => s.busy.groups);
  const [name, setName] = useState(group?.name ?? "");
  const save = async () => {
    const wanted = name.trim();
    if (!wanted) return;
    if (await setGroups(group ? changed(groups, group.id, { name: wanted }) : withNew(groups, wanted, []))) onClose();
  };
  return (
    <Modal
      size="sm"
      title={group ? "Rename the group" : "New group"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" busy={busy} disabled={!name.trim()} onClick={() => void save()}>
            {group ? "Save" : "Create"}
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <label className="field">
          <span className="field-label">Name</span>
          <input className="input" value={name} maxLength={48} autoFocus onFocus={(e) => e.currentTarget.select()} placeholder="e.g. Announcers, Streaming, Try these" onChange={(e) => setName(e.target.value)} />
        </label>
      </form>
    </Modal>
  );
}

/** Gives another profile the groups of the active one. */
export function CopyGroups({ onClose }: { onClose: () => void }) {
  const profiles = useApp((s) => s.library.profiles);
  const copyGroups = useApp((s) => s.copyGroups);
  const busy = useApp((s) => s.busy.groups);
  const others = profiles.profiles.filter((p) => p.id !== profiles.active);
  const [to, setTo] = useState(others[0]?.id ?? "");
  const target = others.find((p) => p.id === to);
  const lost = target?.groups?.length ?? 0;
  return (
    <Modal
      size="sm"
      title="Copy the groups to another profile"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            busy={busy}
            disabled={!target}
            onClick={async () => {
              if (target && (await copyGroups(target))) onClose();
            }}
          >
            Copy
          </Button>
        </>
      }
    >
      <label className="field">
        <span className="field-label">Profile</span>
        <select className="input" value={to} onChange={(e) => setTo(e.target.value)}>
          {others.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      <p className="muted small">
        It gets the same groups with the same mods in them. Which mods are on in it stays as it is.
        {lost > 0 && ` Its own ${lost === 1 ? "group is" : `${lost} groups are`} replaced.`}
      </p>
    </Modal>
  );
}
