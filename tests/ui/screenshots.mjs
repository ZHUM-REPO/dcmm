// Regenerates the screenshots in docs/screenshots from the built UI running
// on the stand-in backend (sample data, not real mods).
//
//   npm run screenshots

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launchBrowser, nav, openApp, root, startPreview } from "./lib.mjs";

const out = join(root, "docs", "screenshots");
mkdirSync(out, { recursive: true });

const problems = [];
const stopPreview = await startPreview();
const browser = await launchBrowser();

async function shot(page, name) {
  await page.waitForTimeout(350); // let images and transitions settle
  await page.screenshot({ path: join(out, `${name}.png`) });
  console.log(`wrote docs/screenshots/${name}.png`);
}

try {
  let page = await openApp(browser, "?unmanaged", problems);
  await page.waitForSelector(".mod-card");
  await shot(page, "dashboard");

  await nav(page, "Mods Store");
  await page.waitForSelector(".mod-card");
  await shot(page, "browse");
  await page.click(".mod-grid .mod-card .mod-card-open >> nth=0");
  await page.waitForSelector(".gb-details");
  await shot(page, "mod-details");
  await page.keyboard.press("Escape");

  await nav(page, "Mods Library");
  await page.waitForSelector(".mod-card");
  await shot(page, "library");
  await page.click('.view-toggle button[aria-label="List view"]');
  await page.waitForSelector(".mod-row");
  await shot(page, "library-list");
  await page.click(".mod-row .row-open >> nth=1");
  await page.waitForSelector(".installed-head");
  await shot(page, "installed-mod");
  await page.keyboard.press("Escape");

  await nav(page, "Hero Skins");
  await page.waitForSelector(".hero-card");
  await shot(page, "skins");

  await nav(page, "Crosshairs");
  await page.waitForSelector(".xhair-stage canvas");
  await shot(page, "crosshair");

  await nav(page, "Autoexec Config");
  await page.waitForSelector(".editor");
  await shot(page, "autoexec");

  await nav(page, "Server Browser");
  await page.waitForSelector(".server-row.online");
  await shot(page, "servers");

  await nav(page, "Stats");
  await page.waitForSelector(".stats-table tbody tr");
  await shot(page, "stats");

  await nav(page, "Themes");
  await page.waitForSelector(".theme-card");
  await shot(page, "themes");
  await page.click('button:has-text("Create theme")');
  await page.waitForSelector(".builder");
  await shot(page, "theme-builder");
  await page.keyboard.press("Escape");

  await nav(page, "Settings");
  await page.waitForSelector(".settings-section");
  await shot(page, "settings");
  await page.click('.settings-nav-item:has-text("Privacy & Content")');
  await page.waitForSelector('.segmented[aria-label="NSFW mods"]');
  await shot(page, "privacy-content");

  // The launch dialog, while it waits for the (pretend) game to open.
  await nav(page, "Mods Library");
  await page.click('.titlebar button:has-text("Launch modded")');
  await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
  await shot(page, "launch");
  await page.waitForSelector(".launch-steps", { state: "detached", timeout: 15000 });
  await page.context().close();

  page = await openApp(browser, "?downloads", problems);
  await nav(page, "Downloads");
  await page.waitForSelector(".dl-row");
  await shot(page, "downloads");
  await page.context().close();

  page = await openApp(browser, "?welcome&vanilla", problems);
  await page.waitForSelector(".modal");
  await shot(page, "welcome");
  await page.context().close();

  page = await openApp(browser, "?theme=newsprint", problems);
  await nav(page, "Mods Library");
  await page.waitForSelector(".mod-card");
  await shot(page, "light-theme");
  await page.context().close();
} finally {
  await browser.close();
  stopPreview();
}

for (const problem of problems) console.log(problem);
process.exit(problems.length ? 1 : 0);
