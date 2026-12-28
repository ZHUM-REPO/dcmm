// First of all: it tells when something after it breaks.
import "./lib/early";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/Overlays";
import { installGlobalErrorLogging, logCommands } from "./lib/log";
import { behaveLikeAnApp } from "./lib/notAPage";
import { readPref } from "./lib/prefs";
import { applyTheme, DEFAULT_THEME } from "./lib/themes";
import "@fontsource-variable/geist/wght.css";
import "@fontsource-variable/fraunces/wght.css";
import { applyPlace, readPlace } from "./lib/messagePlace";
import { applyMotion, readMotion } from "./lib/motion";
import { useApp } from "./store/app";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/pages.css";
import "./styles/wrapped.css";
import "./styles/contrast.css";

installGlobalErrorLogging(
  (refused) => useApp.getState().fail(refused),
  (error) => useApp.getState().fail(error, "Something in DCMM's window went wrong. If a button did nothing, try it once more."),
);
logCommands();
behaveLikeAnApp();
// Paint with the default theme right away; the saved one is applied after start-up.
applyTheme(DEFAULT_THEME);
document.documentElement.dataset.pattern = readPref("pattern") === "off" ? "off" : "on";
applyMotion(readMotion());
applyPlace(readPlace());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary whole>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
