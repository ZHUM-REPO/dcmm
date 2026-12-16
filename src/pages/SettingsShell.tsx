import {
  AppWindow,
  DatabaseBackup,
  Gamepad2,
  Info,
  Package,
  Palette,
  ScrollText,
  Search,
  SquareTerminal,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import { logger } from "../lib/log";
import { useApp, type PageId, type SettingsSection } from "../store/app";
import { Autoexec } from "./Autoexec";
import { SettingsPage } from "./Settings";
import { Themes } from "./Themes";

interface Entry {
  label: string;
  icon: ReactNode;
  /** A part of the Settings page, or a page of its own shown inside it. */
  section?: SettingsSection;
  page?: PageId;
}

const GROUPS: { title: string; entries: Entry[] }[] = [
  {
    title: "Game",
    entries: [
      { label: "Game", icon: <Gamepad2 size={15} />, section: "game" },
      { label: "Autoexec.cfg", icon: <SquareTerminal size={15} />, page: "autoexec" },
      { label: "Mods", icon: <Package size={15} />, section: "mods" },
    ],
  },
  {
    title: "Application",
    entries: [
      { label: "Application", icon: <AppWindow size={15} />, section: "application" },
      { label: "Themes", icon: <Palette size={15} />, page: "themes" },
    ],
  },
  {
    title: "Advanced",
    entries: [
      { label: "Backups", icon: <DatabaseBackup size={15} />, section: "backups" },
      { label: "Logging", icon: <ScrollText size={15} />, section: "logging" },
      { label: "Information", icon: <Info size={15} />, section: "information" },
    ],
  },
];

/** Settings with its own list of parts on the left. The autoexec editor and
 *  the themes are separate pages that are shown in the same frame. */
export function SettingsShell() {
  const page = useApp((s) => s.page);
  const section = useApp((s) => s.settingsSection);
  const navigate = useApp((s) => s.navigate);
  const openSettings = useApp((s) => s.openSettings);
  const [filter, setFilter] = useState("");

  const isActive = (entry: Entry) => (entry.page ? page === entry.page : page === "settings" && section === entry.section);
  const open = (entry: Entry) => {
    logger.debug(`settings: opening "${entry.label}"`);
    if (entry.page) navigate(entry.page);
    else if (entry.section) openSettings(entry.section);
  };

  const needle = filter.trim().toLowerCase();
  const groups = GROUPS.map((g) => ({ ...g, entries: g.entries.filter((e) => e.label.toLowerCase().includes(needle)) })).filter(
    (g) => g.entries.length > 0,
  );

  return (
    <div className="page-inner settings-shell">
      <div className="page-head">
        <div>
          <h1>Settings</h1>
        </div>
      </div>
      <div className="settings-layout">
        <nav className="settings-nav" aria-label="Settings sections">
          <div className="search-box">
            <Search size={14} aria-hidden />
            <input
              className="input"
              type="search"
              placeholder="Search settings"
              aria-label="Search settings"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
            />
          </div>
          {groups.length === 0 && <p className="faint small">No setting matches.</p>}
          {groups.map((group) => (
            <div key={group.title} className="settings-nav-group">
              <div className="settings-nav-title">{group.title}</div>
              {group.entries.map((entry) => (
                <button
                  key={entry.label}
                  type="button"
                  className={`settings-nav-item${isActive(entry) ? " active" : ""}`}
                  aria-current={isActive(entry) ? "true" : undefined}
                  onClick={() => open(entry)}
                >
                  <span aria-hidden className="nav-icon">
                    {entry.icon}
                  </span>
                  {entry.label}
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="settings-body">{page === "autoexec" ? <Autoexec /> : page === "themes" ? <Themes /> : <SettingsPage />}</div>
      </div>
    </div>
  );
}
