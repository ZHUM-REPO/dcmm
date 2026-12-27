import { Bug, CircleAlert, Upload } from "lucide-react";
import { useEffect, useState } from "react";
import { GbModModal } from "./components/GbModModal";
import { PluginStage } from "./components/PluginStage";
import { SiteModModal } from "./components/SiteModModal";
import { InstalledModal } from "./components/InstalledModal";
import { HeroPictures } from "./components/HeroPictures";
import { HeroEffects } from "./components/HeroEffects";
import { HeroSounds } from "./components/HeroSounds";
import { Hints } from "./components/Hints";
import { CoverMaker } from "./components/ModThumb";
import { ModelPreview } from "./components/ModelPreview";
import { LaunchModal } from "./components/LaunchModal";
import { LinkModal } from "./components/LinkModal";
import { Logo } from "./components/Logo";
import { ConfirmDialog, ErrorBoundary, Toasts } from "./components/Overlays";
import { WhatsNew } from "./components/WhatsNew";
import { CrashDialog } from "./components/CrashDialog";
import { DamagedFiles } from "./components/DamagedFiles";
import { EndingBar } from "./components/EndingBar";
import { FilePick } from "./components/FilePick";
import { Backdrop } from "./components/Backdrop";
import { useShortcuts } from "./components/Shortcuts";
import { AppUpdateBar } from "./components/AppUpdateBar";
import { GameUpdateBar } from "./components/GameUpdateBar";
import { SeasonFind, SeasonLook } from "./components/season/Season";
import { ReportedFiles, TellHowItWorks } from "./components/ModReports";
import { ReportProblem } from "./components/ReportProblem";
import { SkinsTogether } from "./components/SkinsTogether";
import { SearchBar } from "./components/SearchBar";
import { Setup } from "./components/Setup";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { Button, CloseWindowButton, Spinner } from "./components/ui";
import { onFileDrop } from "./lib/api";
import { logger } from "./lib/log";
import { faultOf } from "./lib/trouble";
import { Browse } from "./pages/Browse";
import { CrosshairPage } from "./pages/Crosshair";
import { Dashboard } from "./pages/Dashboard";
import { Downloads } from "./pages/Downloads";
import { Library } from "./pages/Library";
import { PlayerPage } from "./pages/Player";
import { MakingPage } from "./pages/Making";
import { PerformancePage } from "./pages/Performance";
import { ServerPicker } from "./pages/ServerPicker";
import { Servers } from "./pages/Servers";
import { SettingsShell } from "./pages/SettingsShell";
import { Skins } from "./pages/Skins";
import { Stats } from "./pages/Stats";
import { useApp } from "./store/app";
import type { PageId } from "./store/state";
import { Wrapped } from "./wrapped/Wrapped";

const PAGES: Record<Exclude<PageId, "plugin">, () => React.JSX.Element> = {
  dashboard: Dashboard,
  browse: Browse,
  library: Library,
  skins: Skins,
  downloads: Downloads,
  crosshair: CrosshairPage,
  autoexec: SettingsShell,
  servers: Servers,
  serverPicker: ServerPicker,
  stats: Stats,
  performance: PerformancePage,
  making: MakingPage,
  player: PlayerPage,
  themes: SettingsShell,
  settings: SettingsShell,
};

export default function App() {
  const phase = useApp((s) => s.phase);
  const fatal = useApp((s) => s.fatal);
  const page = useApp((s) => s.page);
  const init = useApp((s) => s.init);
  const importPaths = useApp((s) => s.importPaths);
  const [dragging, setDragging] = useState(false);
  useShortcuts();

  useEffect(() => {
    void init();
  }, [init]);

  // Files dropped anywhere on the window are installed as local mods.
  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    onFileDrop((event) => {
      if (event.type === "enter") setDragging(true);
      else if (event.type === "leave") setDragging(false);
      else {
        setDragging(false);
        const mods = event.paths.filter((p) => /\.(vpk|zip|7z|rar)$/i.test(p));
        if (mods.length > 0) void importPaths(mods);
        else if (event.paths.length > 0) useApp.getState().toast("warning", "Only .vpk, .zip, .7z and .rar files can be installed.");
      }
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((e: unknown) => logger.warn("drag and drop is unavailable", e));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [importPaths]);

  if (phase === "loading") {
    return (
      <div className="splash" data-tauri-drag-region>
        <Logo size={72} />
        <Spinner label="Starting DCMM…" />
      </div>
    );
  }
  if (phase === "error") {
    return (
      <div className="crash" data-tauri-drag-region>
        <CircleAlert size={34} aria-hidden />
        <h2>DCMM could not start</h2>
        <pre className="crash-detail">{fatal}</pre>
        <p className="muted">If trying again does not help, a report does: DCMM saves a file that shows what happened.</p>
        <div className="row center">
          <Button variant="primary" onClick={() => window.location.reload()}>
            Try again
          </Button>
          <Button icon={<Bug size={15} aria-hidden />} onClick={() => useApp.getState().openReport(faultOf({ code: "start" }, `DCMM could not start: ${fatal}`))}>
            Report it
          </Button>
          <CloseWindowButton />
        </div>
        <ReportProblem />
      </div>
    );
  }

  const Page = page === "plugin" ? null : PAGES[page];
  return (
    <div className="app">
      <Backdrop />
      <SeasonLook />
      <div>
        <TitleBar />
        <AppUpdateBar />
        <EndingBar />
        <GameUpdateBar />
        <SearchBar />
      </div>
      <div className="app-body">
        <Sidebar />
        {Page && (
          <div className="page-frame">
            <main className="page" key={page === "autoexec" || page === "themes" ? "settings" : page}>
              <ErrorBoundary>
                <Page />
              </ErrorBoundary>
            </main>
            <SeasonFind page={page} />
          </div>
        )}
        <PluginStage />
      </div>
      <StatusBar />
      <Wrapped />
      <GbModModal />
      <SiteModModal />
      <InstalledModal />
      <ModelPreview />
      <HeroPictures />
      <HeroSounds />
      <HeroEffects />
      <LinkModal />
      <LaunchModal />
      <FilePick />
      <Setup />
      <WhatsNew />
      <DamagedFiles />
      <CrashDialog />
      <ReportedFiles />
      <TellHowItWorks />
      <ReportProblem />
      <CoverMaker />
      <SkinsTogether />
      <Hints />
      <ConfirmDialog />
      <Toasts />
      {dragging && (
        <div className="drop-overlay">
          <Upload size={40} aria-hidden />
          <div>Drop mod files to install</div>
          <span className="muted">.vpk · .zip · .7z · .rar</span>
        </div>
      )}
    </div>
  );
}
