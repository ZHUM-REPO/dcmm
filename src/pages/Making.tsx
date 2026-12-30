import { FileBox, FolderOpen, FolderSync, Hammer, Pause, Play, RefreshCw, RotateCcw, Unlink } from "lucide-react";
import { useEffect, useState } from "react";
import { Badge, Button, Empty, Field, Modal, Notice, PageHead, Spinner } from "../components/ui";
import { api, pickFolder, pickVpk } from "../lib/api";
import { formatBytes, plural, timeAgo } from "../lib/format";
import { logger } from "../lib/log";
import type { Follow, FollowKind, FollowStands, InstalledMod } from "../lib/types";
import { useInstalledBlurs } from "../lib/useMature";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { ModThumb } from "../components/ModThumb";

/** What was picked to be followed, before it is said for which mod. */
interface Picked {
  path: string;
  kind: FollowKind;
}

const lastPart = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** "my_haze_skin_dir.vpk" -> "My haze skin": a first suggestion. */
function suggestedName({ path, kind }: Picked): string {
  const stem = kind === "vpk" ? lastPart(path).replace(/\.vpk$/i, "").replace(/_dir$/i, "") : lastPart(path);
  // The name every mod has in the game says nothing.
  const name = (/^pak\d+$/i.test(stem) ? lastPart(path.slice(0, -lastPart(path).length)) : stem).replace(/[_-]+/g, " ").trim();
  return name ? name[0].toUpperCase() + name.slice(1) : "My mod";
}

/** Mods whose files come from this PC and may be replaced by a build. */
const canFollow = (mod: InstalledMod) => mod.source.type === "local" && !mod.recolored;

export function MakingPage() {
  const follows = useApp((s) => s.follows);
  const loadFollows = useApp((s) => s.loadFollows);
  const [picked, setPicked] = useState<Picked | null>(null);

  useEffect(() => {
    void loadFollows();
  }, [loadFollows]);

  const pick = async (kind: FollowKind) => {
    const path = kind === "vpk" ? await pickVpk() : await pickFolder("Choose the folder your mod is compiled into");
    if (path) setPicked({ path, kind });
  };
  const actions = (
    <>
      <Button icon={<FileBox size={16} aria-hidden />} onClick={() => void pick("vpk")}>
        Follow a VPK
      </Button>
      <Button variant="primary" icon={<FolderSync size={16} aria-hidden />} onClick={() => void pick("folder")}>
        Follow a folder
      </Button>
    </>
  );

  return (
    <div className="page-inner">
      <PageHead
        title="Making Mods"
        sub="Follow what you are working on. Each time your editor saves its VPK, or the game's tools fill the folder, DCMM takes the new version into your library and puts it in the game."
        actions={actions}
      />
      {follows === null ? (
        <Spinner label="Looking…" />
      ) : follows.length === 0 ? (
        <Empty icon={<Hammer size={34} />} title="Nothing is followed yet">
          Choose the VPK that your editor writes, or the folder that your mod is compiled into. A folder is packed into a VPK by DCMM; sources in it, such as
          pictures and models for Blender, are left out.
        </Empty>
      ) : (
        <div className="follow-list">
          {follows.map((follow) => (
            <FollowCard key={follow.modId} follow={follow} />
          ))}
        </div>
      )}
      <Notice tone="info">
        Deadlock reads mods when it starts, so a new version shows after the game has been started again. While it runs, a new version waits until you close it.
      </Notice>
      {picked && <FollowDialog picked={picked} onClose={() => setPicked(null)} />}
    </div>
  );
}

const STANDS: Record<FollowStands, { label: string; tone: "success" | "accent" | "warning" | "muted" }> = {
  taken: { label: "Up to date", tone: "success" },
  changing: { label: "Changing", tone: "accent" },
  waiting: { label: "Waits for Deadlock", tone: "warning" },
  missing: { label: "Nothing to take", tone: "warning" },
  paused: { label: "Paused", tone: "muted" },
};

function FollowCard({ follow }: { follow: Follow }) {
  const mod = useApp((s) => s.library.mods.find((m) => m.id === follow.modId));
  const on = useApp((s) => activeProfile(s.library).entries.some((e) => e.modId === follow.modId && e.enabled));
  const busy = useApp((s) => s.busy[`follow:${follow.modId}`]);
  const restarting = useApp((s) => s.restartFor === follow.modId);
  const run = useApp((s) => s.run);
  const setFollows = useApp((s) => s.setFollows);
  const showInstalled = useApp((s) => s.showInstalled);
  const blurred = useInstalledBlurs();
  const restartWith = useApp((s) => s.restartWith);
  const [earlier, setEarlier] = useState(false);
  const act = async (what: () => Promise<Follow[]>, done?: string) => {
    const follows = await run(`follow:${follow.modId}`, what, done);
    if (follows) setFollows(follows);
  };
  const name = mod?.name ?? "Your mod";
  const stands = STANDS[follow.stands];
  const good = follow.builds.find((b) => !b.problem);
  const failed = follow.builds[0]?.problem ? follow.builds[0] : null;
  const taken = follow.taken;

  return (
    <section className="card follow-card">
      <div className="follow-head">
        <button type="button" className="follow-open" onClick={() => showInstalled(follow.modId)} title={`Open the page of "${name}"`}>
          {mod && <ModThumb mod={mod} alt={name} blur={blurred(mod)} className="follow-thumb" />}
        </button>
        <div className="follow-what">
          <div className="row wrap">
            <h2>{name}</h2>
            <Badge tone={stands.tone}>{stands.label}</Badge>
            {mod && !on && <Badge tone="warning">Switched off</Badge>}
          </div>
          <div className="row follow-path">
            {follow.kind === "vpk" ? <FileBox size={14} aria-hidden /> : <FolderSync size={14} aria-hidden />}
            <span className="mono truncate" title={follow.path}>
              {follow.path}
            </span>
          </div>
          <div className="muted small">
            {good ? `Build ${good.number}, ${timeAgo(good.at)}: ${plural(good.files, "file")}, ${formatBytes(good.bytes)}` : "No build yet"}
            {taken && taken.leftOut > 0 && ` · ${plural(taken.leftOut, "other file")} in the folder left out`}
          </div>
        </div>
        <div className="follow-buttons">
          <Button size="sm" icon={<FolderOpen size={14} aria-hidden />} onClick={() => void run("open-folder", () => api.followShow(follow.modId))}>
            Show
          </Button>
          <Button size="sm" icon={<RefreshCw size={14} aria-hidden />} busy={busy} title="Take it over once more, changed or not" onClick={() => void act(() => api.followAgain(follow.modId))}>
            Take again
          </Button>
          <Button size="sm" icon={follow.on ? <Pause size={14} aria-hidden /> : <Play size={14} aria-hidden />} busy={busy} onClick={() => void act(() => api.followSet(follow.modId, !follow.on))}>
            {follow.on ? "Pause" : "Go on"}
          </Button>
          <Button size="sm" icon={<Unlink size={14} aria-hidden />} busy={busy} onClick={() => void act(() => api.followEnd(follow.modId), `"${name}" is no longer followed. It stays in your library as it is.`)}>
            Stop following
          </Button>
        </div>
      </div>
      {follow.stands === "changing" && <p className="muted small">Something has changed. DCMM takes it when nothing is being written any more.</p>}
      {follow.stands === "waiting" && (
        <Notice
          tone="warning"
          actions={
            <Button size="sm" variant="primary" icon={<RotateCcw size={14} aria-hidden />} busy={restarting} onClick={() => void restartWith(follow.modId)}>
              Restart Deadlock with it
            </Button>
          }
        >
          There is a new version. It goes into the game when you close Deadlock.
        </Notice>
      )}
      {follow.stands === "missing" && follow.why && <Notice tone="warning">There is nothing to take right now: {follow.why}. DCMM goes on looking.</Notice>}
      {failed && (
        <Notice tone="danger">
          What was there {timeAgo(failed.at)} could not be taken: {failed.problem}. {good ? `Build ${good.number} is still in use.` : ""}
        </Notice>
      )}
      {follow.builds.filter((b) => !b.problem).length > 1 && (
        <div className="follow-earlier">
          <button type="button" className="link small" aria-expanded={earlier} onClick={() => setEarlier(!earlier)}>
            {earlier ? "Hide earlier builds" : "Earlier builds"}
          </button>
          {earlier && (
            <ul className="game-version-list">
              {follow.builds
                .filter((b) => !b.problem)
                .slice(1)
                .map((b) => (
                  <li key={b.number}>
                    <span>Build {b.number}</span>
                    <span className="faint small nowrap">
                      {timeAgo(b.at)} · {plural(b.files, "file")}, {formatBytes(b.bytes)}
                    </span>
                  </li>
                ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}

const NEW = "";

/** For which mod something is followed: a new one, or one that is there. */
function FollowDialog({ picked, onClose }: { picked: Picked; onClose: () => void }) {
  const mods = useApp((s) => s.library.mods);
  const follows = useApp((s) => s.follows) ?? [];
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy["follow-add"]);
  const setLibrary = useApp((s) => s.setLibrary);
  const setFollows = useApp((s) => s.setFollows);
  const local = mods.filter(canFollow);
  // A mod that was added from this very file is most likely the one.
  const [modId, setModId] = useState(() => local.find((m) => m.source.type === "local" && (m.source.originalPath === picked.path || m.units.some((u) => u.label === lastPart(picked.path))))?.id ?? NEW);
  const [name, setName] = useState(() => suggestedName(picked));
  const chosen = local.find((m) => m.id === modId);
  const replaced = follows.find((f) => f.modId === modId);

  const start = async () => {
    logger.info(`making mods: following a ${picked.kind} for ${chosen ? chosen.id : "a new mod"}`);
    const done = await run("follow-add", () => api.followAdd(picked.path, picked.kind, chosen?.id ?? null, name.trim()), `"${chosen?.name ?? name.trim()}" is followed now`);
    if (!done) return;
    setLibrary(done.library);
    setFollows(done.follows);
    onClose();
  };

  return (
    <Modal
      title={`Follow ${lastPart(picked.path)}`}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button variant="primary" busy={busy} disabled={!chosen && !name.trim()} onClick={() => void start()}>
            Follow
          </Button>
        </>
      }
    >
      <p className="muted small mono follow-picked">{picked.path}</p>
      <Field label="Put it into">
        <select className="input" value={modId} onChange={(e) => setModId(e.target.value)}>
          <option value={NEW}>A new mod</option>
          {local.map((m) => (
            <option key={m.id} value={m.id}>
              {m.name}
            </option>
          ))}
        </select>
      </Field>
      {chosen ? (
        <p className="muted small">
          The files of "{chosen.name}" are replaced by each new version; earlier ones are not kept. Its name, hero, notes and place in the load order stay.
          {replaced && ` It no longer follows ${lastPart(replaced.path)} then.`}
        </p>
      ) : (
        <Field label="Name" hint="The mod is made of what is there now, and switched on.">
          <input className="input" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
        </Field>
      )}
    </Modal>
  );
}
