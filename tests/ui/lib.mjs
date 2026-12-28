// Shared plumbing for the UI checks and the screenshot script.
//
// Both run the *built* UI (dist/) in a normal browser. Outside the desktop
// shell the UI talks to an in-memory stand-in for the backend
// (src/lib/mock.ts), so no game, no Steam and no network are needed.
//
//   DCMM_BROWSER_PATH   full path of a Chromium-based browser to use
//   DCMM_BROWSER        Playwright channel instead: chrome (default), msedge, chromium
//   DCMM_UI_PORT        port for the local preview server (default 4173)

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

export const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
/** GitHub's machines are slow and shared: everything may take this many times longer there. */
export const PATIENCE = process.env.CI ? 3 : 1;
const port = Number(process.env.DCMM_UI_PORT ?? 4173);
export const base = `http://localhost:${port}`;

/** Serves dist/ with `vite preview`; resolves to a function that stops it.
 *  DCMM_UI_DIST is another folder to serve, beside a preview that runs. */
export async function startPreview() {
  const dist = resolve(root, process.env.DCMM_UI_DIST ?? "dist");
  if (!existsSync(join(dist, "index.html"))) {
    throw new Error(`${dist} holds no built app. Run \`npm run build\` first.`);
  }
  const vite = join(root, "node_modules", "vite", "bin", "vite.js");
  const child = spawn(process.execPath, [vite, "preview", "--port", String(port), "--strictPort", "--outDir", dist, ...(process.env.DCMM_UI_DIST ? ["--bypass-lock"] : [])], {
    cwd: root,
    stdio: ["ignore", "pipe", "pipe"],
  });
  let output = "";
  child.stdout.on("data", (d) => (output += d));
  child.stderr.on("data", (d) => (output += d));
  const stop = () => {
    if (!child.killed) child.kill();
  };
  const deadline = Date.now() + 20_000;
  for (;;) {
    if (child.exitCode !== null) throw new Error(`the preview server stopped early:\n${output}`);
    try {
      const response = await fetch(base);
      if (response.ok) return stop;
    } catch {
      // not listening yet
    }
    if (Date.now() > deadline) {
      stop();
      throw new Error(`the preview server did not answer on ${base}:\n${output}`);
    }
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** Starts a browser that cannot reach anything but this machine. */
export async function launchBrowser() {
  const args = [
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--no-first-run",
    // The 3D preview: without a graphics card, Chromium draws WebGL on the processor only when told so.
    "--enable-unsafe-swiftshader",
    "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost",
  ];
  // Containers and CI runners usually run as root, where Chromium refuses its sandbox.
  if (process.platform === "linux" && process.getuid?.() === 0) args.push("--no-sandbox");
  const executablePath = process.env.DCMM_BROWSER_PATH;
  if (executablePath) return chromium.launch({ executablePath, args });
  const channels = process.env.DCMM_BROWSER ? [process.env.DCMM_BROWSER] : ["chrome", "msedge", "chromium"];
  let lastError;
  for (const channel of channels) {
    try {
      return await chromium.launch({ channel, args });
    } catch (e) {
      lastError = e;
    }
  }
  throw new Error(
    `no Chromium-based browser found (tried ${channels.join(", ")}). Set DCMM_BROWSER_PATH to chrome.exe or msedge.exe.\n${lastError}`,
  );
}

/**
 * A list for `openApp` that also gets what was refused for a reason: a warning in
 * the log, and no problem anywhere else.
 */
export const withRefusals = () => Object.assign([], { refusals: true });

/**
 * Opens the app in a fresh browser context. `query` selects a scenario of the
 * stand-in backend: ?welcome ?nogame ?vanilla ?pending ?unmanaged ?downloads ?theme=<id>
 * `heard` gets every line the app writes to its log (here: the console).
 * `pc.before` runs in the page before DCMM does.
 */
export async function openApp(browser, query = "", problems = [], heard = () => {}, { before, ...pc } = {}) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 760 }, deviceScaleFactor: 1, ...pc });
  context.setDefaultTimeout(10_000 * PATIENCE);
  // The checks never reach the internet: YouTube's still pictures and the two
  // video players are answered here (a 1x1 picture, an empty page).
  const pixel = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", "base64");
  await context.route(/^https:\/\/i\.ytimg\.com\//, (route) => route.fulfill({ contentType: "image/png", body: pixel }));
  await context.route(/^https:\/\/(pictures\.)?example(\.com)?\//, (route) => route.fulfill({ contentType: "image/png", body: pixel }));
  await context.route(/^https:\/\/(www\.youtube-nocookie\.com|player\.vimeo\.com)\//, (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><title>player</title><p>player</p>" }));
  // A link opens in a tab of its own, and the page behind it is drawn once a
  // second from then on: every later step would wait for that.
  await context.addInitScript(() => {
    window.open = () => null;
  });
  if (before) await context.addInitScript(before);
  const page = await context.newPage();
  page.on("console", (m) => {
    heard(m.text());
    const refused = problems.refusals && m.type() === "warning" && m.text().includes('" failed');
    if (m.type() === "error" || refused) problems.push(`[console] ${m.text()}`);
  });
  page.on("pageerror", (e) => problems.push(`[page error] ${e.message}`));
  // DCMM_UI_CPU=4 runs the page as on a machine four times slower, to find
  // checks that only pass on a fast one (the CI runners are slow).
  const slow = Number(process.env.DCMM_UI_CPU ?? 0);
  if (slow > 1) {
    const cdp = await context.newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: slow });
  }
  // DCMM_UI_QUERY="latency=400&seed=2" is added to every address: the same
  // checks, with answers that take longer and come in another order.
  const more = process.env.DCMM_UI_QUERY;
  await page.goto(`${base}/${more ? `${query || "?"}${query ? "&" : ""}${more}` : query}`);
  await page.waitForSelector(".app", { timeout: 15000 });
  return page;
}

/** Pages that live inside Settings, by the name of their entry there. */
const IN_SETTINGS = { Themes: "Themes", "Autoexec Config": "Autoexec.cfg" };

export async function nav(page, label) {
  if (IN_SETTINGS[label]) {
    await page.click('.nav-item:has-text("Settings")');
    await page.click(`.settings-nav-item:has-text("${IN_SETTINGS[label]}")`);
  } else {
    await page.click(`.nav-item:has-text("${label}")`);
  }
  await page.waitForTimeout(250);
}

/** Opens one part of the Settings page. */
export async function settingsSection(page, label) {
  await page.click('.nav-item:has-text("Settings")');
  // The exact entry: "Mods" must not open "Mods Store".
  const escaped = label.replace(/[.*+?^$()|[\]{}\\]/g, "\\$&");
  const exact = new RegExp("^\\s*" + escaped + "\\s*$");
  await page.locator(".settings-nav-item").filter({ hasText: exact }).click();
  await page.waitForTimeout(150);
}

export function expect(condition, message) {
  if (!condition) throw new Error(message);
}
