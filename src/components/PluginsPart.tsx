// Settings > Plugins: switching them on, adding one after a look at what it
// may do, and the ones that are there.

import { ExternalLink, FileUp, Plus, Puzzle, Trash2 } from "lucide-react";
import { useState } from "react";
import { api, pickPlugin } from "../lib/api";
import { formatBytes } from "../lib/format";
import { mayWords } from "../lib/plugins/words";
import type { Plugin, PluginManifest, PluginPackage } from "../lib/types";
import { useApp } from "../store/app";
import { PluginIcon } from "./PluginStage";
import { Badge, Button, Field, Notice, Toggle } from "./ui";

const GUIDE = "https://github.com/ZHUM-REPO/dcmm/tree/main/docs/plugins";

/** What it may do, a line each. */
function MayList({ plugin, before }: { plugin: PluginManifest; before?: PluginManifest | null }) {
  const lines = mayWords(plugin, before ?? null);
  if (lines.length === 0) return <p className="small muted">Nothing but showing its page and remembering things for itself.</p>;
  return (
    <ul className="plugin-may small">
      {lines.map((line) => (
        <li key={line.text}>
          {line.text} {line.fresh && <Badge tone="warning">New</Badge>}
        </li>
      ))}
    </ul>
  );
}

function Looked({ path, found, onDone }: { path: string; found: PluginPackage; onDone: () => void }) {
  const busy = useApp((s) => s.busy["plugin-add"]);
  const addPlugin = useApp((s) => s.addPlugin);
  const { before } = found;
  return (
    <section className="site-look" aria-label="The plugin you looked at">
      <div className="row">
        <span className="site-icon" style={{ width: 42, height: 42 }} aria-hidden>
          <Puzzle size={22} />
        </span>
        <div className="grow">
          <strong className="site-name">{found.name}</strong>
          <div className="muted small">
            Version {found.version}
            {found.author && ` · by ${found.author}`} · {formatBytes(found.size)}
          </div>
        </div>
        {found.homepage && (
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} title={`Opens in your browser: ${found.homepage}`} onClick={() => void api.openExternal(found.homepage as string)}>
            Its website
          </Button>
        )}
      </div>
      {found.description && <p className="small">{found.description}</p>}
      {before && (
        <p className="small">
          You have version {before.version}. This one takes its place; what the plugin remembered stays.
        </p>
      )}
      <div>
        <h4>What it may do</h4>
        <MayList plugin={found} before={before} />
      </div>
      <Notice tone="warning">
        A plugin is a program by somebody else, and nobody has checked it. It runs closed off: it sees no files and none of DCMM but what stands here. Add it only if you trust whoever made it.
      </Notice>
      <div className="row end">
        <Button variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <Button
          variant="primary"
          icon={<Plus size={15} aria-hidden />}
          busy={busy}
          onClick={async () => {
            if (await addPlugin(path, found)) onDone();
          }}
        >
          {before ? `Change to ${found.version}` : "Add this plugin"}
        </Button>
      </div>
    </section>
  );
}

function PluginRow({ plugin }: { plugin: Plugin }) {
  const busy = useApp((s) => s.busy[`plugin:${plugin.id}`]);
  const { enablePlugin, removePlugin, showPlugin } = useApp.getState();
  return (
    <li className="site-row">
      <div className="row">
        <span className="site-icon" style={{ width: 34, height: 34 }} aria-hidden>
          <PluginIcon plugin={plugin} size={19} />
        </span>
        <div className="grow site-what">
          <strong className="truncate">{plugin.name}</strong>
          <div className="muted small">
            Version {plugin.version}
            {plugin.author && ` · by ${plugin.author}`} · {formatBytes(plugin.size)}
          </div>
        </div>
        <Toggle checked={plugin.enabled} label={plugin.enabled ? `Switch ${plugin.name} off` : `Switch ${plugin.name} on`} disabled={busy} onChange={(on) => void enablePlugin(plugin.id, on)} />
      </div>
      {plugin.description && <p className="small plugin-about">{plugin.description}</p>}
      <MayList plugin={plugin} />
      <div className="row wrap end">
        <Button size="sm" disabled={!plugin.enabled} onClick={() => showPlugin(plugin.id)}>
          Open
        </Button>
        <Button size="sm" variant="danger" icon={<Trash2 size={14} aria-hidden />} busy={busy} onClick={() => void removePlugin(plugin)}>
          Remove
        </Button>
      </div>
    </li>
  );
}

export function PluginsPart() {
  const on = useApp((s) => s.settings.pluginsOn);
  const plugins = useApp((s) => s.plugins);
  const saveSettings = useApp((s) => s.saveSettings);
  const run = useApp((s) => s.run);
  const looking = useApp((s) => s.busy["plugin-look"]);
  const [looked, setLooked] = useState<{ path: string; found: PluginPackage } | null>(null);
  const pick = async () => {
    const path = await pickPlugin();
    if (!path) return;
    setLooked(null);
    const found = await run("plugin-look", () => api.pluginLook(path));
    if (found) setLooked({ path, found });
  };
  return (
    <>
      <Field
        inline
        label="Run plugins"
        hint="Plugins are small programs by other people that add a page to DCMM. Nobody checks them. They run closed off from your files, the internet and DCMM, and can do only what is listed when you add one. This is new and off until you switch it on."
      >
        <Toggle checked={on} label="Run plugins" onChange={(pluginsOn) => void saveSettings({ pluginsOn })} />
      </Field>
      {on && (
        <>
          <div className="row">
            <p className="field-hint grow">
              A plugin is a .zip file from whoever made it.{" "}
              <button type="button" className="link" title={`Opens in your browser: ${GUIDE}`} onClick={() => void api.openExternal(GUIDE)}>
                An example, and how to make one
              </button>
            </p>
            <Button icon={<FileUp size={15} aria-hidden />} busy={looking} onClick={() => void pick()}>
              Look at a plugin…
            </Button>
          </div>
          {looked && <Looked key={looked.path} {...looked} onDone={() => setLooked(null)} />}
          {plugins.length > 0 ? (
            <ul className="site-list" aria-label="Your plugins">
              {plugins.map((plugin) => (
                <PluginRow key={plugin.id} plugin={plugin} />
              ))}
            </ul>
          ) : (
            !looked && <p className="muted small">There are none yet.</p>
          )}
        </>
      )}
    </>
  );
}
