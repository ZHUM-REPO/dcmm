import { Check, ChevronsUpDown, Copy, Download, Pencil, Plus, Share2, Trash2, Users } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { ImportShareDialog, ShareDialog } from "./ShareProfile";
import { Button, Modal } from "./ui";

type Editing =
  | { mode: "create"; copyFrom: string | null }
  | { mode: "rename"; id: string }
  | null;

/** Dropdown in the title bar: switch, create, duplicate, rename, delete profiles. */
export function ProfileSwitcher() {
  const library = useApp((s) => s.library);
  const switchProfile = useApp((s) => s.switchProfile);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const ask = useApp((s) => s.ask);
  const busy = useApp((s) => s.busy.profile);

  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Editing>(null);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [sharing, setSharing] = useState<"share" | "import" | null>(null);
  const boxRef = useRef<HTMLDivElement>(null);

  const active = activeProfile(library);
  const profiles = library.profiles.profiles;

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!boxRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const startEdit = (next: Editing, initial: string, about = "") => {
    setOpen(false);
    setName(initial);
    setDescription(about);
    setEditing(next);
  };

  const submit = async () => {
    const trimmed = name.trim();
    if (!editing || !trimmed) return;
    const result =
      editing.mode === "create"
        ? await run("profile", () => api.createProfile(trimmed, editing.copyFrom, true, description), `Profile "${trimmed}" created`)
        : await run("profile", () => api.editProfile(editing.id, trimmed, description));
    if (result) {
      setLibrary(result);
      setEditing(null);
    }
  };

  const remove = async (id: string, profileName: string) => {
    setOpen(false);
    const ok = await ask({
      title: `Delete profile "${profileName}"?`,
      message: "Only the selection and order are deleted. Installed mods stay in your library.",
      confirmLabel: "Delete",
      danger: true,
    });
    if (!ok) return;
    const result = await run("profile", () => api.deleteProfile(id), `Profile "${profileName}" deleted`);
    if (result) setLibrary(result);
  };

  return (
    <div className="profile-box" ref={boxRef}>
      <button
        type="button"
        className="profile-button"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={busy}
        title={active.description ? `${active.name}: ${active.description}` : "Profiles: each has its own enabled mods and load order"}
        onClick={() => setOpen((v) => !v)}
      >
        <Users size={14} aria-hidden />
        <span className="profile-name truncate">{active.name}</span>
        <ChevronsUpDown size={13} aria-hidden />
      </button>

      {open && (
        <div className="menu" role="menu">
          {profiles.map((profile) => (
            <div key={profile.id} className="menu-row">
              <button
                type="button"
                role="menuitemradio"
                aria-checked={profile.id === active.id}
                className="menu-item grow"
                onClick={() => {
                  setOpen(false);
                  if (profile.id !== active.id) void switchProfile(profile.id);
                }}
              >
                <span className="menu-check">{profile.id === active.id && <Check size={14} aria-hidden />}</span>
                <span className="profile-lines">
                  <span className="truncate">{profile.name}</span>
                  {profile.description && (
                    <span className="profile-about truncate" title={profile.description}>
                      {profile.description}
                    </span>
                  )}
                </span>
                <span className="faint">{profile.entries.filter((e) => e.enabled).length} on</span>
              </button>
              <button
                type="button"
                className="menu-icon"
                title="Rename, or say what it is for"
                aria-label={`Edit ${profile.name}`}
                onClick={() => startEdit({ mode: "rename", id: profile.id }, profile.name, profile.description ?? "")}
              >
                <Pencil size={13} aria-hidden />
              </button>
              <button
                type="button"
                className="menu-icon"
                title="Delete"
                aria-label={`Delete ${profile.name}`}
                disabled={profiles.length === 1}
                onClick={() => void remove(profile.id, profile.name)}
              >
                <Trash2 size={13} aria-hidden />
              </button>
            </div>
          ))}
          <div className="menu-sep" />
          <button type="button" role="menuitem" className="menu-item" onClick={() => startEdit({ mode: "create", copyFrom: null }, "")}>
            <span className="menu-check">
              <Plus size={14} aria-hidden />
            </span>
            New empty profile
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => startEdit({ mode: "create", copyFrom: active.id }, `${active.name} copy`)}
          >
            <span className="menu-check">
              <Copy size={14} aria-hidden />
            </span>
            Duplicate "{active.name}"
          </button>
          <div className="menu-sep" />
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              setSharing("share");
            }}
          >
            <span className="menu-check">
              <Share2 size={14} aria-hidden />
            </span>
            Share "{active.name}"
          </button>
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              setOpen(false);
              setSharing("import");
            }}
          >
            <span className="menu-check">
              <Download size={14} aria-hidden />
            </span>
            Import a shared profile
          </button>
        </div>
      )}

      {sharing === "share" && <ShareDialog profile={active} onClose={() => setSharing(null)} />}
      {sharing === "import" && <ImportShareDialog onClose={() => setSharing(null)} />}
      {editing && (
        <Modal
          size="sm"
          sticky
          title={editing.mode === "rename" ? "Edit profile" : editing.copyFrom ? "Duplicate profile" : "New profile"}
          onClose={() => setEditing(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setEditing(null)}>
                Cancel
              </Button>
              <Button variant="primary" busy={busy} disabled={!name.trim()} onClick={() => void submit()}>
                {editing.mode === "rename" ? "Save" : "Create"}
              </Button>
            </>
          }
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void submit();
            }}
          >
            <label className="field">
              <span className="field-label">Name</span>
              <input
                className="input"
                value={name}
                maxLength={48}
                autoFocus
                // A suggested or current name is selected, so typing replaces it.
                onFocus={(e) => e.currentTarget.select()}
                placeholder="e.g. Ranked, Streaming, Meme night"
                onChange={(e) => setName(e.target.value)}
              />
            </label>
            <label className="field">
              <span className="field-label">What it is for (optional)</span>
              <input className="input" value={description} maxLength={200} placeholder="e.g. Only what is allowed in tournaments" onChange={(e) => setDescription(e.target.value)} />
            </label>
            {/* With two fields, Enter only submits a form that has a submit button. */}
            <button type="submit" hidden tabIndex={-1} aria-hidden />
            {editing.mode === "create" && (
              <p className="muted small">
                {editing.copyFrom
                  ? "The new profile starts with the same mods enabled, in the same order."
                  : "The new profile starts with every mod disabled."}
              </p>
            )}
          </form>
        </Modal>
      )}
    </div>
  );
}
