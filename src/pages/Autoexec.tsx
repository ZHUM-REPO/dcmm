import { FolderOpen, RotateCcw, Save } from "lucide-react";
import { useEffect, useState } from "react";
import { CommandLibrary } from "../components/CommandLibrary";
import { Button, Empty, Notice, PageHead, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { useAsync } from "../lib/hooks";
import { useApp } from "../store/app";

const BLOCK_NAMES: Record<string, string> = {
  crosshair: "Crosshair (edit it on the Crosshair page)",
};

export function Autoexec() {
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy.autoexec);
  const run = useApp((s) => s.run);
  const openSettings = useApp((s) => s.openSettings);

  const file = useAsync(() => (game.found ? api.readAutoexec() : Promise.resolve(null)), [game.found], "autoexec");
  const [text, setText] = useState("");
  const saved = file.data?.userContent ?? "";
  const dirty = text !== saved;

  useEffect(() => {
    setText(file.data?.userContent ?? "");
  }, [file.data]);

  const save = async () => {
    const updated = await run("autoexec", () => api.saveAutoexec(text), "autoexec.cfg saved");
    if (updated) file.setData(updated);
  };

  if (!game.found) {
    return (
      <div className="page-inner">
        <PageHead title="Autoexec Config" />
        <Empty title="Deadlock has not been located" actions={<Button onClick={() => openSettings("game")}>Open settings</Button>}>
          autoexec.cfg lives inside the game folder, so DCMM needs to know where the game is.
        </Empty>
      </div>
    );
  }

  return (
    <div className="page-inner">
      <PageHead
        title="Autoexec Config"
        sub={
          <>
            Console commands Deadlock runs every time it starts. <span className="mono">{file.data?.path}</span>
          </>
        }
        actions={
          <>
            <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} onClick={() => void api.openFolder("cfg")}>
              Open cfg folder
            </Button>
            <Button icon={<RotateCcw size={15} aria-hidden />} disabled={!dirty} onClick={() => setText(saved)}>
              Revert
            </Button>
            <Button variant="primary" icon={<Save size={15} aria-hidden />} busy={busy} disabled={!dirty} onClick={() => void save()}>
              Save
            </Button>
          </>
        }
      />

      {file.loading && !file.data ? (
        <Spinner label="Reading autoexec.cfg…" />
      ) : file.error ? (
        <Empty title="autoexec.cfg could not be read" actions={<Button onClick={file.reload}>Try again</Button>}>
          {file.error}
        </Empty>
      ) : (
        <>
          {!file.data?.exists && (
            <Notice tone="info">There is no autoexec.cfg yet. It is created when you save.</Notice>
          )}
          <label className="field">
            <span className="field-label">Your commands</span>
            <textarea
              className="input mono editor"
              spellCheck={false}
              value={text}
              placeholder={'// One command per line, for example:\n// fps_max 240\n// bind "F5" "toggleconsole"'}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
                  e.preventDefault();
                  if (dirty) void save();
                }
              }}
            />
          </label>
          <p className="faint small">
            Ctrl+S saves. A copy of the previous file is kept in DCMM's backups folder every time it changes.
            {dirty && (
              <span className="unsaved" role="status">
                {" "}
                Not saved yet.
              </span>
            )}
          </p>

          <CommandLibrary text={text} onChange={setText} />

          <section>
            <h2>Managed by DCMM</h2>
            {(file.data?.blocks.length ?? 0) === 0 ? (
              <p className="muted">Nothing yet. Applying a crosshair adds a block here.</p>
            ) : (
              file.data?.blocks.map((block) => (
                <div key={block.id} className="managed-block">
                  <div className="managed-head">{BLOCK_NAMES[block.id] ?? block.id}</div>
                  <pre>{block.lines.join("\n")}</pre>
                </div>
              ))
            )}
            <p className="faint small">
              These blocks are written at the end of the file between marker comments and are never mixed with your own lines.
            </p>
          </section>
        </>
      )}
    </div>
  );
}
