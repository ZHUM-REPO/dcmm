// The right-click menu of a mod in the Mods Library: open it, switch it,
// copy its GameBanana link, show its files in the game folder or DCMM's
// storage, select it, put it into a group, update, reinstall or remove it.

import { ArrowUpCircle, Box, CheckSquare, Copy, FolderOpen, FolderSearch, FolderTree, PackageOpen, Paintbrush, PanelTopOpen, Power, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, copyText } from "../lib/api";
import { logger } from "../lib/log";
import { webPage } from "../lib/sites";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { CHANGE_LOOK, hasLooks, hasModels } from "./ModelPreview";
import { saveAsVpk } from "./SaveVpk";

export interface ModMenuAt {
  mod: InstalledMod;
  enabled: boolean;
  x: number;
  y: number;
}

interface Item {
  label: string;
  icon: ReactNode;
  danger?: boolean;
  disabled?: boolean;
  title?: string;
  run: () => void | Promise<void>;
}

export function ModMenu({ at, onClose, onSelect, onGroup }: { at: ModMenuAt; onClose: () => void; onSelect: (id: string) => void; onGroup: (mod: InstalledMod) => void }) {
  const { mod, enabled } = at;
  const showInstalled = useApp((s) => s.showInstalled);
  const showPreview = useApp((s) => s.showPreview);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const updateMods = useApp((s) => s.updateMods);
  const reinstallMod = useApp((s) => s.reinstallMod);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: at.x, top: at.y });
  const link = webPage(mod);

  const items: (Item | "line")[] = [
    { label: "Open", icon: <PanelTopOpen size={14} aria-hidden />, run: () => showInstalled(mod.id) },
    { label: enabled ? "Disable" : "Enable", icon: <Power size={14} aria-hidden />, run: () => toggleMod(mod.id, !enabled) },
    ...(hasModels(mod) ? [{ label: "3D preview", icon: <Box size={14} aria-hidden />, title: hasLooks(mod) ? "Look at its models in 3D" : "Look at its effects in 3D", run: () => showPreview({ modId: mod.id }) } as Item] : []),
    ...(hasLooks(mod) ? [{ label: "Change look", icon: <Paintbrush size={14} aria-hidden />, title: mod.recolored ? "Change its colors and parts again" : CHANGE_LOOK, run: () => showPreview({ modId: mod.id, colors: true }) } as Item] : []),
    { label: "Select", icon: <CheckSquare size={14} aria-hidden />, title: "Select this mod to change several together", run: () => onSelect(mod.id) },
    { label: "Group…", icon: <FolderTree size={14} aria-hidden />, title: "Put it into a group of mods, or take it out", run: () => onGroup(mod) },
    "line",
    {
      label: "Copy link",
      icon: <Copy size={14} aria-hidden />,
      disabled: !link,
      title: link ?? (mod.source.type === "site" ? "The site names no page for this mod" : "A mod added from a file has no GameBanana page"),
      run: async () => {
        if (!link) return;
        const ok = await copyText(link);
        logger.info(`mod menu: ${ok ? "copied" : "could not copy"} the link of "${mod.name}"`);
        toast(ok ? "success" : "error", ok ? "Link copied to the clipboard" : "Could not copy to the clipboard");
      },
    },
    {
      label: "Show in game folder",
      icon: <FolderSearch size={14} aria-hidden />,
      disabled: !enabled,
      title: enabled ? "Show its VPK in the game's addons folder" : "A mod that is switched off is not in the game folder",
      run: () => void run(`reveal:${mod.id}`, () => api.revealDeployed(mod.id)),
    },
    { label: "Save as one VPK…", icon: <PackageOpen size={14} aria-hidden />, title: "All of it in one file, for a friend or another mod manager", run: () => saveAsVpk(mod) },
    { label: "Open storage folder", icon: <FolderOpen size={14} aria-hidden />, title: "Where DCMM keeps this mod's files", run: () => void api.openFolder(`mod:${mod.id}`) },
    "line",
    ...(mod.update ? [{ label: "Update", icon: <ArrowUpCircle size={14} aria-hidden />, run: () => updateMods(mod.id) } as Item] : []),
    ...(mod.source.type !== "local" ? [{ label: "Reinstall", icon: <RotateCcw size={14} aria-hidden />, run: () => reinstallMod(mod) } as Item] : []),
    { label: "Remove", icon: <Trash2 size={14} aria-hidden />, danger: true, run: () => removeMod(mod) },
  ];

  // Kept inside the window.
  useLayoutEffect(() => {
    const menu = ref.current;
    if (!menu) return;
    const { width, height } = menu.getBoundingClientRect();
    setPlace({
      left: Math.max(4, Math.min(at.x, window.innerWidth - width - 4)),
      top: Math.max(4, Math.min(at.y, window.innerHeight - height - 4)),
    });
  }, [at.x, at.y]);

  useEffect(() => {
    const menu = ref.current;
    menu?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const onDown = (e: MouseEvent) => {
      if (menu && !menu.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (!menu) return;
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
        return;
      }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const buttons = [...menu.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      const next = e.key === "ArrowDown" ? (at + 1) % buttons.length : (at - 1 + buttons.length) % buttons.length;
      buttons[next]?.focus();
    };
    const close = () => onClose();
    window.addEventListener("mousedown", onDown, true);
    window.addEventListener("keydown", onKey, true);
    // Turning the wheel closes it; a scroll the page makes by itself (such
    // as bringing the mod into view as the menu opens) does not.
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    window.addEventListener("wheel", close, { capture: true, passive: true });
    return () => {
      window.removeEventListener("mousedown", onDown, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("wheel", close, { capture: true });
    };
  }, [onClose]);

  return (
    <div ref={ref} className="context-menu" role="menu" aria-label={`${mod.name}: actions`} style={{ left: place.left, top: place.top }}>
      {items.map((item, index) =>
        item === "line" ? (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed separators
          <div key={`line-${index}`} className="context-menu-line" role="separator" />
        ) : (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            className={item.danger ? "danger" : undefined}
            disabled={item.disabled}
            title={item.title}
            onClick={() => {
              onClose();
              void item.run();
            }}
          >
            {item.icon}
            <span>{item.label}</span>
          </button>
        ),
      )}
    </div>
  );
}
