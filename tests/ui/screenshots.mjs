// Regenerates the pictures in docs/screenshots, which the README and the guide
// show, from the built UI running on the stand-in backend (sample data, not real
// mods). Pictures nothing shows any more are deleted.
//
//   npm run screenshots            all of them
//   npm run screenshots -- stats   only this one

import { mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { launchBrowser, nav, openApp, root, startPreview } from "./lib.mjs";

/** The name of the picture, how the stand-in is started, and the way there. */
const PICTURES = {
  dashboard: ["", (page) => page.waitForSelector(".mod-card")],
  browse: [
    "",
    async (page) => {
      await nav(page, "Mods Store");
      await page.waitForSelector(".mod-card");
    },
  ],
  library: [
    "",
    async (page) => {
      await nav(page, "Mods Library");
      await page.waitForSelector(".mod-card");
    },
  ],
  skins: [
    "",
    async (page) => {
      await nav(page, "Hero Skins");
      await page.waitForSelector(".hero-card");
    },
  ],
  servers: [
    "",
    async (page) => {
      await nav(page, "Server Browser");
      await page.waitForSelector(".pub-row, .server-row");
    },
  ],
  stats: [
    "",
    async (page) => {
      await nav(page, "Stats");
      await page.waitForSelector(".stats-table tbody tr");
    },
  ],
  profile: [
    "?player&heroart",
    async (page) => {
      await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
      await page.click('.player-menu button:has-text("Your profile")');
      await page.waitForSelector(".player-tiles");
    },
  ],
  crosshair: [
    "",
    async (page) => {
      await nav(page, "Crosshairs");
      await page.waitForSelector(".xhair-stage canvas");
    },
  ],
  themes: [
    "?theme=newsprint",
    async (page) => {
      await nav(page, "Themes");
      await page.waitForSelector(".theme-card");
    },
  ],
  setup: ["?welcome&vanilla", (page) => page.waitForSelector(".setup-steps")],
  launch: [
    "",
    async (page) => {
      await nav(page, "Mods Library");
      await page.click('.titlebar button:has-text("Launch modded")');
      // While it waits for the (pretend) game to open.
      await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
    },
  ],
};

const out = join(root, "docs", "screenshots");
mkdirSync(out, { recursive: true });
const wanted = process.argv.slice(2);
const names = Object.keys(PICTURES).filter((name) => wanted.length === 0 || wanted.includes(name));
for (const file of readdirSync(out)) if (!(file.replace(/\.png$/, "") in PICTURES)) rmSync(join(out, file));

const problems = [];
const stopPreview = await startPreview();
const browser = await launchBrowser();
try {
  for (const name of names) {
    const [query, way] = PICTURES[name];
    const page = await openApp(browser, query, problems);
    await way(page);
    await page.mouse.move(2, 400); // nothing is under the pointer
    await page.waitForTimeout(900); // images and transitions settle
    await page.screenshot({ path: join(out, `${name}.png`) });
    console.log(`wrote docs/screenshots/${name}.png`);
    await page.context().close();
  }
} finally {
  await browser.close();
  stopPreview();
}
for (const problem of problems) console.log(problem);
process.exit(problems.length ? 1 : 0);
