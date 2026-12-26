import { ChartColumn, Crosshair, Download, Gauge, Globe, Hammer, House, Package, PanelLeftClose, PanelLeftOpen, Search, Server, Settings, Shirt } from "lucide-react";
import type { ReactNode } from "react";
import { inMenu } from "../lib/extras";
import { useMedia } from "../lib/hooks";
import { useApp } from "../store/app";
import { activeDownloads } from "../store/selectors";
import type { PageId } from "../store/state";
import { Logo } from "./Logo";
import { PluginIcon } from "./PluginStage";

interface NavEntry {
  id: PageId;
  label: string;
  icon: ReactNode;
}

const GROUPS: { title: string; items: NavEntry[] }[] = [
  {
    title: "General",
    items: [
      { id: "dashboard", label: "Dashboard", icon: <House size={17} /> },
      { id: "downloads", label: "Downloads", icon: <Download size={17} /> },
      { id: "settings", label: "Settings", icon: <Settings size={17} /> },
    ],
  },
  {
    title: "Mods",
    items: [
      { id: "library", label: "Mods Library", icon: <Package size={17} /> },
      { id: "browse", label: "Mods Store", icon: <Search size={17} /> },
    ],
  },
  {
    title: "Servers",
    items: [
      { id: "servers", label: "Server Browser", icon: <Server size={17} /> },
      { id: "serverPicker", label: "Server Picker", icon: <Globe size={17} /> },
    ],
  },
  {
    title: "Customization",
    items: [
      { id: "crosshair", label: "Crosshairs", icon: <Crosshair size={17} /> },
      { id: "skins", label: "Hero Skins", icon: <Shirt size={17} /> },
      { id: "performance", label: "Performance", icon: <Gauge size={17} /> },
      { id: "stats", label: "Stats", icon: <ChartColumn size={17} /> },
      { id: "making", label: "Making Mods", icon: <Hammer size={17} /> },
    ],
  },
];

/** Pages that are shown inside Settings keep the Settings entry selected. */
const PARENT: Partial<Record<PageId, PageId>> = { autoexec: "settings", themes: "settings" };

export function Sidebar() {
  const page = useApp((s) => s.page);
  const navigate = useApp((s) => s.navigate);
  const modCount = useApp((s) => s.library.mods.length);
  const downloads = useApp((s) => s.downloads);
  const version = useApp((s) => s.boot?.version);
  const chosen = useApp((s) => s.sidebarCollapsed);
  // Everything drawn larger in a small window leaves no room for the names.
  const narrow = useMedia("(max-width: 780px)");
  const collapsed = chosen || narrow;
  const setCollapsed = useApp((s) => s.setSidebarCollapsed);
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const extrasOff = useApp((s) => s.settings.extrasOff);
  const pluginsOn = useApp((s) => s.settings.pluginsOn && !s.settings.onlyMods);
  const allPlugins = useApp((s) => s.plugins);
  const plugins = pluginsOn ? allPlugins.filter((p) => p.enabled) : [];
  const openPlugin = useApp((s) => s.openPlugin);
  const showPlugin = useApp((s) => s.showPlugin);

  const current = PARENT[page] ?? page;
  const groups = GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => inMenu({ onlyMods, extrasOff }, i.id)) })).filter((g) => g.items.length > 0);
  // The library always shows how many mods are installed, downloads only
  // while something is running.
  const counts: Partial<Record<PageId, { value: number; label: string; always?: boolean }>> = {
    library: { value: modCount, label: "installed", always: true },
    downloads: { value: activeDownloads(downloads), label: "in progress" },
  };

  return (
    <aside className={`sidebar${collapsed ? " collapsed" : ""}`}>
      <div className="brand" title="Deadlock Custom Mod Manager">
        <Logo size={34} />
        <div className="brand-text">
          <div className="brand-name">Custom Mod Manager</div>
          <div className="brand-sub">DCMM{version ? ` v${version}` : ""} · unofficial</div>
        </div>
      </div>

      <nav className="nav" aria-label="Sections">
        {groups.map((group) => (
          <div key={group.title} className="nav-group">
            <div className="nav-title">{group.title}</div>
            {group.items.map((item) => {
              const count = counts[item.id];
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`nav-item${current === item.id ? " active" : ""}`}
                  aria-current={current === item.id ? "page" : undefined}
                  aria-label={item.label}
                  title={collapsed ? item.label : undefined}
                  onClick={() => navigate(item.id)}
                >
                  <span className="nav-icon" aria-hidden>
                    {item.icon}
                  </span>
                  <span className="nav-label">{item.label}</span>
                  {count && (count.always || count.value > 0) && (
                    <span className="nav-badge" title={`${count.value} ${count.label}`}>
                      {count.value}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        ))}
        {plugins.length > 0 && (
          <div className="nav-group">
            <div className="nav-title">Plugins</div>
            {plugins.map((plugin) => {
              const active = page === "plugin" && openPlugin === plugin.id;
              return (
                <button key={plugin.id} type="button" className={`nav-item${active ? " active" : ""}`} aria-current={active ? "page" : undefined} aria-label={plugin.name} title={collapsed ? plugin.name : undefined} onClick={() => showPlugin(plugin.id)}>
                  <span className="nav-icon" aria-hidden>
                    <PluginIcon plugin={plugin} />
                  </span>
                  <span className="nav-label">{plugin.name}</span>
                </button>
              );
            })}
          </div>
        )}
      </nav>

      {!narrow && (
        <div className="sidebar-foot">
          <button
            type="button"
            className="nav-item"
            aria-expanded={!collapsed}
            aria-label={collapsed ? "Expand menu" : "Collapse menu"}
            title={collapsed ? "Expand menu" : undefined}
            onClick={() => setCollapsed(!collapsed)}
          >
            <span className="nav-icon" aria-hidden>
              {collapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
            </span>
            <span className="nav-label">Collapse menu</span>
          </button>
        </div>
      )}
    </aside>
  );
}
