import { AppWindow, DatabaseBackup, EyeOff, Gamepad2, HardDrive, Info, Keyboard, Network, Package, Palette, Rocket, ScrollText, Search, ShoppingBag, SquareTerminal } from "lucide-react";
import { useState, type ReactNode } from "react";
import { logger } from "../lib/log";
import { useApp, type PageId, type SettingsSection } from "../store/app";
import { Autoexec } from "./Autoexec";
import { SettingsPage } from "./Settings";
import { Themes } from "./Themes";

interface Entry {
  label: string;
  /** More words the settings search finds this part by. */
  keywords: string;
  icon: ReactNode;
  /** A part of the Settings page, or a page of its own shown inside it. */
  section?: SettingsSection;
  page?: PageId;
}

const GROUPS: { title: string; entries: Entry[] }[] = [
  {
    title: "Game",
    entries: [
      { label: "Game", keywords: "folder path steam gameinfo load mods", icon: <Gamepad2 size={15} />, section: "game" },
      { label: "Launch options", keywords: "arguments parameters novid intro console condebug log high priority vulkan directx dx11 graphics window full screen borderless vsync controller autoexec start", icon: <Rocket size={15} />, section: "launch" },
      { label: "Autoexec.cfg", keywords: "console commands config binds", icon: <SquareTerminal size={15} />, page: "autoexec" },
      { label: "Mods Store", keywords: "maps tab custom maps works in progress wip sections favorites outdated filters default order sort continuous scrolling pages infinite download counts downloads", icon: <ShoppingBag size={15} />, section: "store" },
      { label: "Mods", keywords: "apply automatically update check previous version downloads running game hold hard links copy", icon: <Package size={15} />, section: "mods" },
    ],
  },
  {
    title: "Application",
    entries: [
      { label: "Application", keywords: "dcmm update version welcome what's new whats new changelog release notes changes", icon: <AppWindow size={15} />, section: "application" },
      { label: "Privacy & Content", keywords: "nsfw mature 18+ adult hide blur show content data telemetry", icon: <EyeOff size={15} />, section: "content" },
      { label: "Network", keywords: "proxy socks http connection check diagnose internet slow download server fileserver dns blocked firewall vpn", icon: <Network size={15} />, section: "network" },
      { label: "Themes", keywords: "colours colors appearance look dark background picture image wallpaper", icon: <Palette size={15} />, page: "themes" },
      { label: "Shortcuts", keywords: "keyboard keys hotkeys keybinds zoom size larger smaller scale text ctrl", icon: <Keyboard size={15} />, section: "shortcuts" },
    ],
  },
  {
    title: "Advanced",
    entries: [
      { label: "Storage", keywords: "space disk drive folder move another location clear cache delete old logs size reinstall place again repair remove all mods addons", icon: <HardDrive size={15} />, section: "storage" },
      { label: "Backups", keywords: "snapshot restore roll back addons previous version", icon: <DatabaseBackup size={15} />, section: "backups" },
      { label: "Logging", keywords: "log file debug detail troubleshooting bundle support help report crash dump zip", icon: <ScrollText size={15} />, section: "logging" },
      { label: "About", keywords: "information about license licenses credits thanks third-party notices open source version help", icon: <Info size={15} />, section: "information" },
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
  // The search looks at a part's name and at words for what is inside it.
  const groups = GROUPS.map((g) => ({
    ...g,
    entries: g.entries.filter((e) => `${e.label} ${e.keywords}`.toLowerCase().includes(needle)),
  })).filter((g) => g.entries.length > 0);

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
