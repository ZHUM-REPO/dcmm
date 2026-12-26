// Where plugins run: one closed-off frame each, on their page or, for those
// that may go on without it, behind the others.

import { Puzzle, RotateCw, Settings } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { PLUGIN_API, answering, noting } from "../lib/plugins/answers";
import { pluginIcon, pluginPage } from "../lib/plugins/frames";
import { downloadsHappened, modsHappened, profileHappened } from "../lib/plugins/happened";
import { logger } from "../lib/log";
import type { Plugin } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Empty } from "./ui";

/** A plugin's own picture, or the sign for plugins. */
export function PluginIcon({ plugin, size = 17 }: { plugin: Plugin; size?: number }) {
  const [failed, setFailed] = useState(false);
  const src = plugin.enabled ? pluginIcon(plugin) : "";
  useEffect(() => setFailed(false), [src]);
  return src && !failed ? <img className="plugin-icon" src={src} alt="" width={size} height={size} onError={() => setFailed(true)} /> : <Puzzle size={size} aria-hidden />;
}

/** The colors of the window, for a page that wants to look like it. */
const COLORS = ["bg", "surface", "surface-2", "surface-3", "text", "text-muted", "text-faint", "border", "border-strong", "accent", "accent-text", "accent-soft", "on-accent", "success", "warning", "danger", "radius", "radius-sm"];

function theme() {
  const now = getComputedStyle(document.documentElement);
  return { dark: document.documentElement.dataset.themeMode !== "light", colors: Object.fromEntries(COLORS.map((name) => [`--${name}`, now.getPropertyValue(`--${name}`).trim()])) };
}

function PluginFrame({ plugin, shown }: { plugin: Plugin; shown: boolean }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const isShown = useRef(shown);
  const tell = useRef<(event: string, data?: unknown) => void>(() => {});

  useEffect(() => {
    const say = (message: unknown) => frame.current?.contentWindow?.postMessage(message, "*");
    const note = noting(plugin);
    const answer = answering(plugin, useApp.getState, say, () => isShown.current);
    // Until its script is there it would miss what it is told.
    let ready = false;
    tell.current = (event, data = null) => {
      if (ready) say({ dcmm: 1, event, data });
    };
    const hear = (e: MessageEvent) => {
      // Only this frame speaks for this plugin, whatever a message says.
      if (e.source !== frame.current?.contentWindow || e.data?.dcmm !== PLUGIN_API) return;
      if (e.data.ready === true) {
        ready = true;
        tell.current("theme", theme());
        tell.current(isShown.current ? "shown" : "hidden");
      } else if (e.data.log !== undefined || e.data.problem !== undefined) note(e.data);
      else void answer(e.data);
    };
    window.addEventListener("message", hear);
    const stop = useApp.subscribe((now, before) => {
      if (now.library !== before.library && plugin.may.includes("library.read")) {
        const [mods, profile] = [modsHappened(now.library, before.library), profileHappened(now.library, before.library)];
        if (mods) tell.current("mods", mods);
        if (profile) tell.current("profile", profile);
        tell.current("library");
      }
      if (now.downloads !== before.downloads && plugin.may.includes("downloads")) {
        for (const download of downloadsHappened(now.downloads, before.downloads)) tell.current("download", download);
      }
      if (now.gameRunning !== before.gameRunning && plugin.may.includes("game")) tell.current("game", { running: now.gameRunning });
    });
    const paint = new MutationObserver(() => tell.current("theme", theme()));
    paint.observe(document.documentElement, { attributes: true, attributeFilter: ["style", "data-theme-mode"] });
    logger.info(`plugins: ${plugin.id} ${plugin.version} runs`);
    return () => {
      window.removeEventListener("message", hear);
      stop();
      paint.disconnect();
      logger.info(`plugins: ${plugin.id} ended`);
    };
  }, [plugin]);

  useLayoutEffect(() => {
    isShown.current = shown;
    tell.current(shown ? "shown" : "hidden");
  }, [shown]);

  // Scripts, and nothing else: no origin of its own, no windows, no forms, no
  // way to the page around it. The script is DCMM's (stage.js); the plugin's
  // runs in a worker behind it. What both may load is in the shell's answer.
  return <iframe ref={frame} className="plugin-frame" title={plugin.name} sandbox="allow-scripts" referrerPolicy="no-referrer" allow="" hidden={!shown} {...pluginPage(plugin)} />;
}

export function PluginStage() {
  const on = useApp((s) => s.settings.pluginsOn && !s.settings.onlyMods);
  const plugins = useApp((s) => s.plugins);
  const open = useApp((s) => (s.page === "plugin" ? s.openPlugin : null));
  const openSettings = useApp((s) => s.openSettings);
  // Started again by hand, each by itself.
  const [starts, setStarts] = useState<Record<string, number>>({});
  const running = on ? plugins.filter((p) => p.enabled && (p.id === open || p.may.includes("background"))) : [];
  const shown = running.find((p) => p.id === open);
  return (
    <main className="plugin-stage" hidden={open === null}>
      {shown ? (
        <header className="plugin-head">
          <PluginIcon plugin={shown} size={20} />
          <strong className="truncate">{shown.name}</strong>
          <span className="muted small truncate grow">
            {shown.version}
            {shown.author && ` · by ${shown.author}`} · a plugin, not part of DCMM
          </span>
          <Button size="sm" variant="ghost" icon={<RotateCw size={14} aria-hidden />} title="Starts the plugin again" onClick={() => setStarts((s) => ({ ...s, [shown.id]: (s[shown.id] ?? 0) + 1 }))}>
            Reload
          </Button>
          <Button size="sm" variant="ghost" icon={<Settings size={14} aria-hidden />} onClick={() => openSettings("plugins")}>
            Plugins
          </Button>
        </header>
      ) : (
        open !== null && (
          <Empty tall icon={<Puzzle size={34} aria-hidden />} title="This plugin does not run" actions={<Button onClick={() => openSettings("plugins")}>Open the plugin settings</Button>}>
            It was removed or switched off.
          </Empty>
        )
      )}
      {running.map((plugin) => (
        <PluginFrame key={`${plugin.id} ${plugin.version} ${starts[plugin.id] ?? 0}`} plugin={plugin} shown={plugin.id === open} />
      ))}
    </main>
  );
}
