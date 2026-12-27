import { AppWindow, ChartColumn, DatabaseBackup, EyeOff, Gamepad2, Globe, HardDrive, Info, Keyboard, LayoutList, MessageSquare, Network, Package, Palette, Puzzle, Rocket, ScrollText, Search, ShoppingBag, SquareTerminal, Users } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { EXTRAS } from "../lib/extras";
import { logger } from "../lib/log";
import { useApp } from "../store/app";
import type { PageId, SettingsSection } from "../store/state";
import { Autoexec } from "./Autoexec";
import { SettingsPage } from "./Settings";
import { Themes } from "./Themes";

interface Entry {
  label: string;
  /** More words the settings search finds this part by. */
  keywords: string;
  /** The names of its settings, as the page shows them. */
  settings?: string[];
  icon: ReactNode;
  /** A part of the Settings page, or a page of its own shown inside it. */
  section?: SettingsSection;
  page?: PageId;
}

const GROUPS: { title: string; entries: Entry[] }[] = [
  {
    title: "Game",
    entries: [
      { label: "Game", keywords: "folder path steam gameinfo load mods", settings: ["Steam folder", "Load mods (gameinfo.gi)", "Mods only when launched from DCMM"], icon: <Gamepad2 size={15} />, section: "game" },
      { label: "Launch options", keywords: "arguments parameters novid intro console condebug log high priority vulkan directx dx11 graphics window full screen borderless vsync controller autoexec start", settings: ["Skip the intro", "Developer console", "Write a console log", "High priority", "No controllers", "VSync off", "Run autoexec.cfg once more", "Graphics", "Window", "Use them without mods, too"], icon: <Rocket size={15} />, section: "launch" },
      { label: "Autoexec.cfg", keywords: "console commands config binds", settings: ["Your commands", "Command library"], icon: <SquareTerminal size={15} />, page: "autoexec" },
      { label: "Mods Store", keywords: "maps tab custom maps works in progress wip sections favorites outdated filters default order sort continuous scrolling pages infinite download counts downloads", settings: ["Maps tab", "Outdated means not updated since", "Default order", "Continuous scrolling", "Download counts on cards", "Volume of sound previews"], icon: <ShoppingBag size={15} />, section: "store" },
      { label: "Mods", keywords: "apply automatically update check previous version downloads running game hold hard links copy", settings: ["Apply changes automatically", "Keep new mods out of a running game", "Switch new mods on", "Make pictures of skins that have none", "Switch held mods on when Deadlock closes", "Wait for Deadlock to close before changing its files", "Warn when a second skin for a hero is switched on", "Allow several skins per hero", "Say when a mod needs another one", "Ask before launching with map mods on", "Check for crashes after a launch", "Check for mod updates on start", "Mark mods that have an update", "Keep the previous version when updating a mod", "Fix outdated mods automatically", "Put changes to the same list together", "How mods are placed in the game folder", "Faster downloads", "Simultaneous downloads"], icon: <Package size={15} />, section: "mods" },
      { label: "Mod sources", keywords: "other sites website repository registry gamebanana alternative dmm-source json add address host trust third party", settings: ["Add a source", "Ask before installing a mod from it"], icon: <Globe size={15} />, section: "sources" },
    ],
  },
  {
    title: "Application",
    entries: [
      { label: "Application", keywords: "dcmm update version channel stable experimental testing beta preview nightly welcome what's new whats new changelog release notes changes hints tips help windows toast popup message christmas halloween easter lunar new year seasonal snow", settings: ["Update DCMM automatically", "Update channel", "Background pattern", "Movement", "Seasons", "Place of messages", "Notifications", "Did you know?"], icon: <AppWindow size={15} />, section: "application" },
      { label: "Extras", keywords: "features pages menu sidebar hide remove simple minimal only mods crosshairs servers stats performance", settings: ["Only mods", ...EXTRAS.map((e) => e.name)], icon: <LayoutList size={15} />, section: "extras" },
      { label: "Discord", keywords: "rich presence status friends activity playing show hero picture button link member list preset code share", settings: ["Show what you play in Discord", "Say which hero you play", "Say how many mods are on", "Say how large your party is", "Also while only DCMM is open", "What it shows", "Presets"], icon: <MessageSquare size={15} />, section: "discord" },
      { label: "Match data", keywords: "stats share deadlock-api salts keys replay steam cache contribute missing details privacy", settings: ["Share match data"], icon: <ChartColumn size={15} />, section: "matches" },
      { label: "Shared lists", keywords: "reports broken mods others people say community crash works server privacy votes", settings: ["How mods work for others"], icon: <Users size={15} />, section: "shared" },
      { label: "Plugins", keywords: "extensions add-ons addons programs scripts third party install zip permissions sandbox", settings: ["Run plugins"], icon: <Puzzle size={15} />, section: "plugins" },
      { label: "Privacy & Content", keywords: "nsfw mature 18+ adult hide blur show content data telemetry", settings: ["NSFW mods", "Also when only the name says so", "Blur strength", "Remember what I show or hide"], icon: <EyeOff size={15} />, section: "content" },
      { label: "Network", keywords: "proxy socks http connection check diagnose internet slow download server fileserver dns blocked firewall vpn", settings: ["Connection check", "Download from", "Proxy"], icon: <Network size={15} />, section: "network" },
      { label: "Themes", keywords: "colours colors appearance look dark background picture image wallpaper", settings: ["Your themes", "Background picture"], icon: <Palette size={15} />, page: "themes" },
      { label: "Shortcuts", keywords: "keyboard keys hotkeys keybinds zoom size larger smaller scale text ctrl", settings: ["Size"], icon: <Keyboard size={15} />, section: "shortcuts" },
    ],
  },
  {
    title: "Advanced",
    entries: [
      { label: "Storage", keywords: "space disk drive folder move another location clear cache delete old logs size reinstall place again repair remove all mods addons", settings: ["Where your mods are", "What takes up space", "Place every mod into the game again", "Reinstall your mods", "Remove all mods", "Files of community servers"], icon: <HardDrive size={15} />, section: "storage" },
      { label: "Backups", keywords: "snapshot restore roll back addons previous version", settings: ["Take one before updating", "Snapshots kept", "Versions kept of each mod"], icon: <DatabaseBackup size={15} />, section: "backups" },
      { label: "Logging", keywords: "log file debug detail troubleshooting bundle support help report problem bug error crash dump zip", settings: ["Detail level", "Report a problem", "Troubleshooting bundle", "Deadlock crash reports"], icon: <ScrollText size={15} />, section: "logging" },
      { label: "About", keywords: "information about license licenses credits thanks third-party notices open source version help", icon: <Info size={15} />, section: "information" },
    ],
  },
];

/** Settings with its own list of parts on the left. The autoexec editor and
 *  the themes are separate pages that are shown in the same frame. */
export function SettingsShell() {
  const server = useApp((s) => s.commonsServer);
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

  const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
  const hasAll = (text: string) => words.every((w) => text.toLowerCase().includes(w));
  // The search looks at a part's name, its settings and words for what is
  // inside it; every word typed has to be there, in any order.
  const groups = GROUPS.map((g) => ({
    ...g,
    entries: g.entries
      // Without DCMM's own server there are no shared lists.
      .filter((e) => e.section !== "shared" || server)
      .map((e) => ({ ...e, found: words.length > 0 ? (e.settings ?? []).filter(hasAll) : [] }))
      .filter((e) => e.found.length > 0 || hasAll(`${e.label} ${e.keywords}`)),
  })).filter((g) => g.entries.length > 0);

  // Another part starts at its beginning, wherever the one before was left, and
  // its entry in the list is in view, also when a link elsewhere opened it.
  const frame = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const body = frame.current?.querySelector(".settings-body");
    if (body) body.scrollTop = 0;
    frame.current?.querySelector(".settings-nav-item.active")?.scrollIntoView({ block: "nearest" });
  }, [page, section]);

  // A setting picked in the search is brought into view and marked briefly.
  const wanted = useRef<string | null>(null);
  const [asked, setAsked] = useState(0);
  useEffect(() => {
    if (!wanted.current) return;
    let tries = 0;
    // Some parts load their contents first.
    const timer = window.setInterval(() => {
      const label = [...document.querySelectorAll<HTMLElement>(".settings-body :is(.field-label, h2, h3)")].find((l) => l.textContent?.trim().startsWith(wanted.current ?? ""));
      const field = label?.closest<HTMLElement>(".field") ?? label;
      if (field) {
        field.scrollIntoView({ block: "center" });
        field.classList.add("setting-found");
        window.setTimeout(() => field.classList.remove("setting-found"), 1800);
      }
      if (field || ++tries >= 30) {
        window.clearInterval(timer);
        wanted.current = null;
      }
    }, 100);
    return () => window.clearInterval(timer);
  }, [asked]);

  return (
    <div className="page-inner settings-shell">
      <div className="page-head">
        <div>
          <h1>Settings</h1>
        </div>
      </div>
      <div className="settings-layout" ref={frame}>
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
                <div key={entry.label} className="settings-nav-entry">
                  <button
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
                  {entry.found.map((name) => (
                    <button
                      key={name}
                      type="button"
                      className="settings-nav-found"
                      onClick={() => {
                        open(entry);
                        wanted.current = name;
                        setAsked((n) => n + 1);
                      }}
                    >
                      {name}
                    </button>
                  ))}
                </div>
              ))}
            </div>
          ))}
        </nav>
        <div className="settings-body">
          {page === "autoexec" ? <Autoexec /> : page === "themes" ? <Themes /> : <SettingsPage />}
        </div>
      </div>
    </div>
  );
}
