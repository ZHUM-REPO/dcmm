// UI checks: drive the built interface the way a person would (typing,
// clicking, dragging, keyboard) and verify what happens. They run against the
// in-memory stand-in backend, so they test the interface and its wiring, not
// the Rust code (that is `cargo test -p dcmm-core`).
//
//   npm run test:ui

import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { base, expect, launchBrowser, nav, openApp, PATIENCE, root, settingsSection, startPreview, withRefusals } from "./lib.mjs";

// The preview runs as the version in package.json; the update it "finds" is the
// next one, and ?updated starts it as the first run after the version before.
const VERSION = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version.replace("+", ".");
const NEXT = VERSION.replace(/^(\d+)\.(\d+).*$/, (_, major, minor) => `${major}.${Number(minor) + 1}.0`);
const RELEASES = JSON.parse(readFileSync(join(root, "src", "lib", "changelog.json"), "utf8"));
/** The version that came out so many before this one. */
const versionBefore = (steps) => RELEASES[RELEASES.findIndex((r) => r.version === VERSION) + steps].version;
const PREVIOUS = versionBefore(1);
// The install button of a file whose archive holds one VPK. The preview's
// "_no_fx_" files hold three variants and open the file picker after they
// are installed; only the checks for that picker download them.
const PLAIN_FILE_INSTALL = '.file-row:not(:has-text("_no_fx_")) button.btn-primary';

/** Waits until the store shows its mods and none waits for its scan any more,
 *  both seen in the same moment. */
async function storeCards(page) {
  await page.waitForFunction(() => {
    const grid = document.querySelector(".page-head")?.textContent?.includes("Mods Store") ? document.querySelector(".mod-grid") : null;
    return !!grid?.querySelector(".mod-card .card-action:not(:disabled)") && !grid.querySelector(".card-unknown:not(.card-found)");
  });
}

/** To the player's own profile, by the picture in the title bar. */
async function toProfile(page) {
  await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
  await page.click('.player-menu button:has-text("Your profile")');
  await page.locator(".player-head").waitFor();
}

/** Opens store cards until one has a plain file to install, installs it and
 *  closes the mod's page. Returns the mod's name. */
async function installPlainFile(page) {
  await storeCards(page);
  const cards = await page.locator(".mod-grid .mod-card").filter({ has: page.locator(".card-action:not(:disabled)") }).all();
  for (const card of cards.slice(0, 24)) {
    const name = (await card.locator(".mod-name").innerText()).trim();
    await card.locator(".mod-card-open").click(EDGE);
    await page.waitForSelector(".file-row");
    const install = page.locator(PLAIN_FILE_INSTALL);
    if ((await install.count()) > 0) {
      await install.first().click();
      await page.keyboard.press("Escape");
      await page.waitForSelector(".modal", { state: "detached" });
      return name;
    }
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  }
  throw new Error("no mod on this page has a plain file left to install");
}

const failures = join(root, "tests", "ui", "failures");

const problems = [];
let passed = 0;
let page;

async function check(name, fn) {
  const started = Date.now();
  let timer;
  try {
    await Promise.race([
      fn(),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(`took longer than ${60 * PATIENCE} s`)), 60_000 * PATIENCE);
      }),
    ]);
    passed += 1;
    console.log(`ok    ${name} (${Date.now() - started} ms)`);
  } catch (e) {
    // The first line says what went wrong, the call log below it what was waited for.
    const [first, ...log] = String(e?.message ?? e).replace(/\u001b\[\d+m/g, "").split("\n");
    const waited = log.find((line) => line.includes("waiting for"))?.trim().replace(/^- /, "");
    const message = waited ? `${first} (${waited})` : first;
    problems.push(`[${name}] ${message}`);
    console.log(`FAIL  ${name}: ${message}`);
    // GitHub shows these above the log.
    const plain = (text) => text.replace(/%/g, "%25").replace(/\r?\n/g, "%0A");
    if (process.env.GITHUB_ACTIONS) console.log(`::error title=${plain(name).replace(/:/g, "%3A").replace(/,/g, "%2C")}::${plain(message)}`);
    // A picture of the moment it went wrong (tests/ui/failures/, not committed).
    mkdirSync(failures, { recursive: true });
    const file = join(failures, `${name.replace(/[^a-z0-9]+/gi, "-").slice(0, 60)}.png`);
    await page.screenshot({ path: file }).catch(() => {});
    // Leave no dialog behind for the next check.
    await page.keyboard.press("Escape").catch(() => {});
    await page.waitForTimeout(200).catch(() => {});
  } finally {
    clearTimeout(timer);
  }
}

/** The library in its list view, which shows the load order as rows. */
async function toLibraryList(target) {
  await nav(target, "Mods Library");
  const list = target.locator('.view-toggle button[aria-label="List view"]');
  if ((await list.count()) > 0) await list.click();
}

const rowNames = async () => (await page.locator(".mod-row .row-name").allTextContents()).map((t) => t.trim());

/** What the next file or folder picker returns in the preview. */
const nextPickGlobal = (paths) => page.evaluate((p) => (window.__dcmmNextPick = p), paths);

/** Update all opens the update dialog; this updates every mod it lists. */
async function updateAllFromDialog(target) {
  await target.click('button:has-text("Update all")');
  const dialog = target.locator('.modal:has-text("Update mods")');
  await dialog.waitFor();
  await dialog.locator(".modal-foot button.btn-primary").click();
  await dialog.waitFor({ state: "detached" });
}

const stopPreview = await startPreview();
// The 3D preview, for the checks of it and of what is done in it.
/** Opens a mod's page in the library. */
const openMod = async (name) => {
  await nav(page, "Mods Library");
  await page.locator(`.mod-row:has-text("${name}") .row-title, .mod-row:has-text("${name}") .truncate, .mod-card:has-text("${name}") .mod-name`).first().click();
  await page.locator(".installed-head").waitFor();
};
/** Opens a part of the settings. */
const openPart = async (label) => {
  await page.click('nav button:has-text("Settings")');
  await page.click(`.settings-nav button:has-text("${label}")`);
};
/** Takes the errors out of the list that a check brought about itself. */
const meant = (...texts) => problems.splice(0, problems.length, ...problems.filter((p) => !texts.some((t) => p.includes(t))));
const stage = () => page.locator(".preview-stage canvas");
/** Waits until this is drawn: path ends with, VPK, shown with, look. */
const shown = async (...parts) => page.waitForFunction((want) => (document.querySelector(".preview-stage canvas")?.dataset.shown ?? "").endsWith(want), `.vmdl|${parts.join("|")}`, { timeout: 15_000 });
/** Saves the picture through the button and looks at its colors: the share of each main one among the pixels that are not see-through. */
const colors = async () => {
  const before = await page.evaluate(() => window.__dcmmPreview.pictures.length);
  await page.evaluate(() => (window.__dcmmNextPick = ["C:\\Pictures\\skin.png"]));
  await page.click('.preview-tools button[aria-label="Save as a picture"]');
  await page.waitForFunction((n) => window.__dcmmPreview.pictures.length > n, before, { timeout: 30_000 });
  return page.evaluate(async () => {
    const saved = window.__dcmmPreview.pictures.at(-1);
    const image = await createImageBitmap(new Blob([Uint8Array.from(saved.data)], { type: "image/png" }));
    const canvas = document.createElement("canvas");
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(0, 0, image.width, image.height);
    const count = { red: 0, green: 0, blue: 0, purple: 0, gold: 0, gray: 0, none: 0 };
    let widest = 0;
    let dark = 0;
    const edge = { left: image.width, top: image.height };
    for (let y = 0, i = 0; y < image.height; y++) {
      let row = 0;
      for (let x = 0; x < image.width; x++, i += 4) {
        const [r, g, b, a] = [data[i], data[i + 1], data[i + 2], data[i + 3]];
        if (a < 128) {
          count.none++;
          continue;
        }
        row++;
        edge.left = Math.min(edge.left, x);
        edge.top = Math.min(edge.top, y);
        const high = Math.max(r, g, b);
        if (high < 80) dark++;
        if (high - Math.min(r, g, b) < 40) count.gray++;
        else if (r === high && b > g * 1.4 && b > r * 0.6) count.purple++;
        else if (b === high) count[r > g * 1.4 ? "purple" : "blue"]++;
        else if (g === high) count.green++;
        else count[g > r * 0.6 ? "gold" : "red"]++;
      }
      widest = Math.max(widest, row);
    }
    const solid = image.width * image.height - count.none;
    const main = Object.entries(count).filter(([k]) => k !== "none").sort((a, b) => b[1] - a[1])[0][0];
    const of = Object.fromEntries(Object.entries(count).map(([k, n]) => [k, n / solid]));
    return { main, of, share: solid / (image.width * image.height), gray: count.gray / solid, dark: dark / solid, widest: widest / image.width, left: edge.left / image.width, top: edge.top / image.height, name: saved.path };
  });
};
/** The changed skins the window asked for. */
const paints = () => page.evaluate(() => window.__dcmmPreview.paints);
/** Clicks the model at a place given as shares of the stage. */
const clickModel = async (x, y) => {
  const box = await stage().boundingBox();
  await page.mouse.click(box.x + box.width * x, box.y + box.height * y);
};
/** The colors that were changed, as the panel lists them. */
const changed = async () => (await page.locator(".color-change-open").evaluateAll((rows) => rows.map((r) => r.getAttribute("aria-label")))).join("|");

// ---- what the checks of the 3D preview share
/** Waits for the animation with this name; "": the pose the model was made in. */
const inMove = (name) => page.waitForFunction((want) => (document.querySelector(".preview-stage canvas")?.dataset.move ?? "") === want, name, { timeout: 15_000 });
const moveChoice = () => page.locator('.preview-side label:has-text("Pose or movement") select');
/** How far the left edge of the figure goes within a moment. */
const goes = async () => {
  const seen = [];
  for (let i = 0; i < 4; i++) {
    seen.push((await colors()).left);
    await page.waitForTimeout(120);
  }
  return Math.max(...seen) - Math.min(...seen);
};
/** How far the cloth hangs from where the animation alone has it; "still": it only goes along; "": there is none. */
const hangs = () => page.evaluate(() => document.querySelector(".preview-stage canvas")?.dataset.cloth ?? "");
const hangsAs = (want) => page.waitForFunction((w) => (document.querySelector(".preview-stage canvas")?.dataset.cloth ?? "") === w, want, { timeout: 15_000 });
/** "seen", "none" (nothing to be seen just now), "off", or "" for a model without. */
const effectsAre = (want) => page.waitForFunction((w) => (document.querySelector(".preview-stage canvas")?.dataset.effects ?? "") === w, want, { timeout: 15_000 });
/** Waits until something holds, for ten seconds at most. */
const soon = async (holds, what) => {
  const end = Date.now() + 10_000;
  while (!(await holds())) {
    if (Date.now() > end) throw new Error(`still waiting for ${what}`);
    await page.waitForTimeout(100);
  }
};
/** Looks until the picture shows this: a slow machine draws few of them in a second. */
const until = async (shows, what) => {
  let seen = await colors();
  for (let i = 0; i < 25 && !shows(seen); i++) {
    await page.waitForTimeout(200);
    seen = await colors();
  }
  expect(shows(seen), `${what}: ${JSON.stringify(seen)}`);
};
/** A button over the 3D preview. */
const switchOf = (label) => page.locator(`.preview-tools button[aria-label="${label}"]`);

/** Where a mod's card opens whatever is on it: in the middle of a sound's or a film's picture is a button that plays it. */
const EDGE = { position: { x: 40, y: 3 } };
const browser = await launchBrowser();
try {
  // ---- first run -------------------------------------------------------------
  page = await openApp(browser, "?welcome&vanilla", problems);
  await check("first run: the setup goes through its steps, sets the game up for mods, and leaves everything else as it was", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    const at = (name) => setup.locator(`.setup-steps [aria-current="step"]:has-text("${name}")`).waitFor();
    const next = () => setup.locator('button:has-text("Next")').click();
    await at("Hello");
    expect((await page.locator(".statusbar").innerText()).includes("Mods off"), "the status bar should say mods are off");
    await next();
    await at("Your game");
    expect((await setup.innerText()).includes("Deadlock found at"), "the game's folder is shown");
    await next();
    await at("Mods in the game");
    expect((await setup.locator('[role="radio"][aria-checked="true"] strong').innerText()) === "Always", "a new user is offered mods");
    await next();
    await at("Mods you have");
    await page.waitForFunction(() => document.querySelector(".statusbar")?.textContent?.includes("Mods on"));
    await next();
    await at("Look");
    expect((await setup.locator('.setup-themes [aria-checked="true"]').getAttribute("aria-label")) === "Nocturne", "the theme in use is marked");
    await next();
    await at("Extras");
    await next();
    await at("Ready");
    await setup.locator(':text("GameBanana and the other services answer")').waitFor();
    expect((await setup.locator(".setup-summary li").allInnerTexts()).map((l) => l.trim()).join("|").startsWith("Deadlock was found|Deadlock has your mods|"), "the summary says what is set");
    await setup.locator('button:has-text("Done")').click();
    await setup.waitFor({ state: "detached" });
  });
  await check("first run: no What's new window, and this version counts as seen", async () => {
    // Remembered a moment after start (later on a busy machine).
    await page.waitForFunction((v) => localStorage.getItem("dcmm.notes-seen") === v, VERSION, { timeout: 5000 }).catch(() => undefined);
    expect((await page.locator('[role="dialog"]').count()) === 0, "a new user gets the welcome guide only");
    expect((await page.evaluate(() => localStorage.getItem("dcmm.notes-seen"))) === VERSION, "the running version should be remembered");
  });
  await page.context().close();

  // ---- the seasons ------------------------------------------------------------------------
  const accent = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim());
  page = await openApp(browser, "?date=2026-12-10", problems);
  await check("seasons: DCMM asks before it dresses up, wears its colors, and puts all of it away again", async () => {
    const plain = await accent();
    const ask = page.locator('.notice:has-text("DCMM can dress up")');
    expect((await ask.innerText()).startsWith("Christmas:"), "it says which season it is");
    expect((await page.locator(".season-sky").count()) === 0, "nothing changes before the answer");
    await ask.locator('button:has-text("Dress up")').click();
    await page.waitForSelector('.season-sky[data-season="christmas"]');
    expect((await accent()) !== plain, "the season has its own colors");
    await page.click('.status-item:has-text("Christmas")');
    const window = page.locator(".modal:has(.season-found)");
    await window.locator(':text("15 days until Christmas")').waitFor();
    await window.locator('.toggle[aria-label="Its colors"]').click();
    expect((await accent()) === plain, "the colors of the theme can stay");
    await window.locator('.toggle[aria-label="Its colors"]').click();
    await window.locator('button:has-text("Put it away until next time")').click();
    await page.waitForSelector(".season-sky", { state: "detached" });
    expect((await accent()) === plain && (await ask.count()) === 0, "it is as before, and does not ask again");
  });
  await check("seasons: Settings can always dress up or never, and shows each season at any time", async () => {
    await settingsSection(page, "Application");
    const plain = await accent();
    await page.click('[aria-label="Dress up for the seasons"] button:has-text("Always")');
    await page.waitForSelector('.season-sky[data-season="christmas"]');
    await page.click('[aria-label="Dress up for the seasons"] button:has-text("Never")');
    await page.waitForSelector(".season-sky", { state: "detached" });
    for (const [name, id] of [["Halloween", "halloween"], ["Lunar New Year", "lunarNewYear"], ["Easter", "easter"]]) {
      await page.click(`[aria-label="Try one on"] button:has-text("${name}")`);
      await page.waitForSelector(`.season-sky[data-season="${id}"]`);
    }
    await page.click('[aria-label="Try one on"] button:has-text("Take it off again")');
    await page.waitForSelector(".season-sky", { state: "detached" });
    expect((await accent()) === plain, "the theme is back");
    await page.click('[aria-label="Dress up for the seasons"] button:has-text("Always")');
    // A theme that is picked takes the place of the season's colors.
    await nav(page, "Themes");
    await page.click('.theme-pick:has-text("Ember")');
    await page.waitForFunction(() => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() === "#f0a445");
    expect((await page.locator(".season-sky").count()) === 1, "the snow stays");
    // So does one that is picked in the setup.
    await page.click('.status-item:has-text("Christmas")');
    await page.click('.modal .toggle[aria-label="Its colors"]');
    await page.waitForFunction(() => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() !== "#f0a445");
    await page.keyboard.press("Escape");
    await settingsSection(page, "Application");
    await page.click('button:has-text("Go through the setup again")');
    for (let i = 0; i < 4; i++) await page.click('.modal-foot button:has-text("Next")');
    await page.click('.setup-themes button[aria-label="Newsprint"]');
    await page.waitForFunction(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() === "#efeadf");
    await page.click('.modal-foot button:has-text("Skip the setup")');
  });
  await check("seasons: a door of the Advent calendar opens on its day, and stays open", async () => {
    await page.click('.status-item:has-text("Christmas")');
    expect(await page.locator('.door[aria-label="Door 11, opens on December 11"]').isDisabled(), "tomorrow's door is shut");
    await page.click('.door[aria-label="Open door 10"]');
    await page.locator('.advent [role="status"]').filter({ hasText: "Door 10." }).waitFor();
    await page.keyboard.press("Escape");
    await page.click('.status-item:has-text("Christmas")');
    await page.waitForSelector('.door.open[aria-label="Door 10, open"]');
    await page.keyboard.press("Escape");
  });
  await check("seasons: the things hidden on the pages can all be found, and are kept", async () => {
    for (const [i, label] of ["Dashboard", "Mods Library", "Mods Store", "Downloads", "Settings", "Hero Skins", "Crosshairs", "Stats"].entries()) {
      await nav(page, label);
      await page.click('.season-find[aria-label="Hidden here: star"]');
      await page.locator(".toast").filter({ hasText: i < 7 ? `${i + 1} of 8 found` : "you found all 8 stars" }).waitFor();
    }
    await nav(page, "Dashboard");
    expect((await page.locator(".season-find").count()) === 0, "what was found is gone from its page");
    await page.click('.status-item:has-text("Christmas")');
    await page.locator(':text("You found all 8 stars.")').waitFor();
    await page.keyboard.press("Escape");
    // Pages that are put away hide nothing that would be missing then.
    await page.evaluate(() => localStorage.removeItem("dcmm.seasons"));
    await page.reload();
    await page.click('.notice button:has-text("Dress up")');
    await settingsSection(page, "Extras");
    await page.click('.toggle[aria-label="Only mods"]');
    await page.click('.status-item:has-text("Christmas")');
    await page.locator(':text("0 of 5 stars found.")').waitFor();
    await page.keyboard.press("Escape");
  });
  await page.context().close();
  page = await openApp(browser, "?date=2026-12-28", problems);
  await check("seasons: New Year's sky can be lit up with rockets, and the fewest are remembered", async () => {
    await page.click('.notice button:has-text("Dress up")');
    await page.click('.status-item:has-text("New Year")');
    await page.waitForSelector(".countdown");
    const sky = page.locator(".night");
    const left = async () => Number(await sky.getAttribute("data-dark"));
    const before = await left();
    const box = await sky.boundingBox();
    await page.mouse.click(box.x + box.width * 0.3, box.y + box.height * 0.4);
    await page.waitForFunction((n) => Number(document.querySelector(".night")?.getAttribute("data-dark")) < n, before);
    // Each goes to a place that is still dark. For somebody who wants less movement they burst at once; a busy
    // machine that draws one picture a second would not get through all of them otherwise.
    await page.emulateMedia({ reducedMotion: "reduce" });
    for (let i = 0; i < before && (await left()) > 0; i++) {
      const dark = await left();
      await page.click('.game button:has-text("Launch one")');
      await page.waitForFunction((n) => Number(document.querySelector(".night")?.getAttribute("data-dark")) < n, dark);
    }
    await page.locator('.game [role="status"]').filter({ hasText: /^2027 shines, with \d+ rockets\. That is your best!$/ }).waitFor();
    await page.click('.game button:has-text("Once more")');
    expect((await left()) === before && /Best: \d+/.test(await page.locator(".game-line").innerText()), "it begins anew, with the best result beside it");
    await page.emulateMedia({ reducedMotion: null });
  });
  await page.context().close();
  page = await openApp(browser, "?date=2027-02-06", problems);
  await check("seasons: the pairs of Lunar New Year, with the animal of the year among them", async () => {
    await page.click('.notice button:has-text("Dress up")');
    await page.click('.status-item:has-text("Lunar New Year")');
    await page.locator(':text("Happy Lunar New Year!")').waitFor();
    // Look at every card, then turn the pairs.
    const cards = page.locator(".pair-card");
    const names = [];
    for (let i = 0; i < 12; i += 1) {
      const card = cards.nth(i);
      if ((await card.getAttribute("class")).includes("paired")) names.push((await card.getAttribute("aria-label")) ?? "");
      else {
        await card.click();
        names.push((await card.locator(".small").innerText()).trim());
      }
    }
    expect(names.includes("Goat"), `2027 is the year of the Goat: ${names.join(", ")}`);
    for (const animal of new Set(names)) {
      const [a, b] = names.flatMap((n, i) => (n === animal ? [i] : []));
      if ((await cards.nth(a).getAttribute("class")).includes("paired")) continue;
      // A card that lies open from before is turned with another one first.
      for (const i of [a, b]) if (!(await cards.nth(i).getAttribute("class")).includes("open")) await cards.nth(i).click();
      if (!(await cards.nth(a).getAttribute("class")).includes("paired")) for (const i of [a, b]) if (!(await cards.nth(i).getAttribute("class")).includes("open")) await cards.nth(i).click();
    }
    await page.locator('.game [role="status"]').filter({ hasText: "All pairs with" }).waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?date=2026-10-30", problems);
  await check("seasons: a ghost at a window of the haunted house counts, and the round ends", async () => {
    await page.click('.notice button:has-text("Dress up")');
    await page.click('.status-item:has-text("Halloween")');
    await page.click('.game button:has-text("Ring the bell")');
    await page.locator(".room.ghost:not(.caught)").first().click();
    await page.locator('.ghosts .game-line strong:has-text("1 point")').waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?date=2027-03-20", problems);
  await check("seasons: an egg is painted band by band, and kept", async () => {
    await page.click('.notice button:has-text("Dress up")');
    await page.click('.status-item:has-text("Easter")');
    await page.click('[aria-label="Band"] button:has-text("4")');
    await page.click('.paint-colors button[aria-label="Color #7fc4ff"]');
    await page.click('[aria-label="Pattern"] button:has-text("Dots")');
    expect((await page.locator(".paint-egg circle").count()) === 4, "the band has dots now");
    await page.keyboard.press("Escape");
    await page.click('.status-item:has-text("Easter")');
    await page.waitForFunction(() => document.querySelectorAll(".paint-egg circle").length === 4);
  });
  await page.context().close();

  // ---- the setup, step by step ------------------------------------------------------------
  page = await openApp(browser, "?welcome&vanilla&unmanaged", problems);
  await check("setup: every step can be used: mods only from DCMM, files in the game's folder, a theme, and only mods in the menu", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    const next = () => setup.locator('button:has-text("Next")').click();
    await next();
    await next();
    await setup.locator('[role="radio"]:has-text("Only when I launch it from DCMM")').click();
    await next();
    // What is in the game's folder already can go into the library.
    await setup.locator(".notice").filter({ hasText: "already in the game's folder" }).locator('button:has-text("to the library")').click();
    await setup.locator(':text("went into your library")').waitFor();
    await setup.locator('button:has-text("Bring mods from another mod manager")').click();
    const bring = page.locator(".modal").filter({ hasText: "Import" }).last();
    await bring.waitFor();
    await page.keyboard.press("Escape");
    await page.waitForFunction(() => document.querySelectorAll(".modal").length === 1);
    await next();
    await setup.locator('.setup-themes button[aria-label="Newsprint"]').click();
    await page.waitForFunction(() => document.documentElement.dataset.mode === "light" || getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() === "#efeadf");
    await setup.locator('[aria-label="NSFW mods"] button:has-text("Hidden")').click();
    await next();
    await setup.locator('[aria-label="What is in the menu"] button:has-text("Only mods")').click();
    await page.waitForFunction(() => document.querySelectorAll(".nav-item").length < 9);
    expect(await setup.locator('.toggle[aria-label="Share match data"]').isDisabled(), "what pauses with only mods cannot be switched");
    // Back shows what was chosen, and a step that was seen can be opened from the top.
    await setup.locator('.setup-steps button:has-text("Mods in the game")').click();
    expect((await setup.locator('[role="radio"][aria-checked="true"] strong').innerText()) === "Only when I launch it from DCMM", "the choice is still there");
    for (let i = 0; i < 4; i += 1) await next();
    expect((await setup.innerText()).includes("Deadlock has your mods when you launch it from DCMM"), "the summary says so");
    expect((await setup.locator('.setup-places button:has-text("Your profile")').count()) === 0, "an extra that is away is not offered");
    await setup.locator('.setup-places button:has-text("Mods Library")').click();
    await setup.waitFor({ state: "detached" });
    await page.waitForSelector('.page-head h1:has-text("Mods Library")');
  });
  await check("setup: it can be opened again in Settings and closed at any step", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("Go through the setup again")');
    const setup = page.locator(".modal:has(.setup-steps)");
    await setup.locator('button:has-text("Next")').click();
    await setup.locator('button:has-text("Skip the setup")').click();
    await setup.waitFor({ state: "detached" });
    expect((await page.locator(".statusbar").innerText()).includes("Mods on when launched from DCMM"), "nothing was changed");
  });
  await page.context().close();
  page = await openApp(browser, "?welcome&unmanaged=3&slowtake&slowsave=6000", problems);
  await check("setup: big files on their way into the library show how far they are, and nobody has to wait for them", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    for (let i = 0; i < 3; i += 1) await setup.locator('button:has-text("Next")').click();
    await setup.locator('button:has-text("Add all to the library")').click();
    await setup.locator('.taking:has-text("Adding to the library: 2 of 3")').waitFor();
    const said = await setup.locator(".taking").innerText();
    expect(/2 of 3 · [\d.]+ MB of 227 MB\. You can go on meanwhile\./.test(said), said);
    const at = Number(await setup.locator('.taking [role="progressbar"]').getAttribute("aria-valuenow"));
    expect(at >= 7 && at < 100, `the bar goes along: ${at}`);
    // Also while a save takes long.
    const from = Date.now();
    await setup.locator('button:has-text("Skip the setup")').click();
    await setup.waitFor({ state: "detached" });
    expect(Date.now() - from < 3000, `the setup closed after ${Date.now() - from} ms`);
    // The page behind it shows the same, until they are there.
    const notice = page.locator('.notice:has-text("unrecognized files")');
    await notice.locator('.taking:has-text("Comparing with the game\'s own files: 1 of 2")').waitFor();
    await page.locator('.notice:has-text("1 unrecognized file")').waitFor();
    expect((await page.locator(".taking").count()) === 0, "nothing is on its way any more");
    const told = await page.locator(".toast").allInnerTexts();
    expect(told.some((t) => t.includes("One file was not added and stays in the game's folder: pak11_dir.vpk (this is not a VPK file")), told.join(" | "));
    await toLibraryList(page);
    const names = await rowNames();
    expect(names.includes("pak07") && names.includes("pak08"), `the others are in the library: ${names}`);
  });
  await page.context().close();
  page = await openApp(browser, "?welcome&nogame&offline", problems);
  await check("setup: without the game and offline it goes on, and says once what is missing", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    await setup.locator('button:has-text("Next")').click();
    // The way to the folder is right below, so nobody is sent to Settings.
    await setup.locator(':text("Deadlock was not found. Install it through Steam")').waitFor();
    await setup.locator('button:has-text("Go on without the game")').click();
    await setup.locator(':text("which DCMM does not know yet")').waitFor();
    for (let i = 0; i < 4; i += 1) await setup.locator('button:has-text("Next")').click();
    await setup.locator('.setup-summary :text("Is the PC online?")').waitFor();
    const lines = await setup.locator(".setup-summary li").allInnerTexts();
    expect(lines.length === 2 && lines[0].includes("Deadlock was not found") && lines[1].includes("Names cannot be looked up"), `one line for the game and one for the connection: ${lines.join(" | ")}`);
    await page.keyboard.press("Escape");
    await setup.waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "?welcome&walled", problems);
  await check("setup: services that cannot be reached for the same reason share one line", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    for (let i = 0; i < 6; i += 1) await setup.locator('button:has-text("Next")').click();
    await setup.locator('.setup-summary :text("cannot be reached")').waitFor();
    const lines = await setup.locator(".setup-summary li").allInnerTexts();
    expect(lines.length === 3 && lines[2].includes("GameBanana, GameBanana's pictures, GameBanana's files, the Deadlock statistics, the list of community servers and DCMM's updates cannot be reached. A firewall"), lines.join(" | "));
    await page.keyboard.press("Escape");
    await setup.waitFor({ state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?welcome&proxylogin", problems);
  await check("setup: a proxy that refuses the password is said in one line", async () => {
    const setup = page.locator(".modal:has(.setup-steps)");
    for (let i = 0; i < 6; i += 1) await setup.locator('button:has-text("Next")').click();
    const line = setup.locator('.setup-summary li:has-text("The proxy wants a user name and password")');
    await line.waitFor();
    const text = await line.innerText();
    expect(!text.includes("GameBanana") && !text.includes("internet connection"), text);
    await page.keyboard.press("Escape");
    await setup.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- files of its own that were damaged ----------------------------------------
  page = await openApp(browser, "?damaged", problems);
  await check("damaged files: DCMM says at the start what it could not read and what it uses instead", async () => {
    const notice = page.locator('.modal:has-text("DCMM\'s own files were damaged")');
    await notice.waitFor();
    const said = (await notice.locator(".notice").allInnerTexts()).map((t) => t.replace(/\s+/g, " "));
    expect(said.length === 3 && /^The list of your mods could not be read\. DCMM uses its copy from .+: what you changed after that is not in it\. Kept for a look: C:/.test(said[0]), `with a copy: ${said[0]}`);
    expect(said[1].startsWith("The list of your profiles could not be read and there was no copy, so DCMM starts with a new one."), `without one: ${said[1]}`);
    expect(said[2].startsWith("The list of your favorites could not be read. DCMM uses its copy from"), `a list of the window's own: ${said[2]}`);
    await notice.locator('button:has-text("OK")').click();
    await notice.waitFor({ state: "detached" });
  });
  await check("the window is no web page: pictures stay where they are, and there is nothing to print or save", async () => {
    // Whether the web view would still do its own thing with it.
    const left = (type, selector, more = {}) =>
      page.evaluate(
        ([kind, at, extra]) => {
          const event = kind.startsWith("key") ? new KeyboardEvent(kind, { bubbles: true, cancelable: true, ...extra }) : new MouseEvent(kind, { bubbles: true, cancelable: true });
          return document.querySelector(at).dispatchEvent(event);
        },
        [type, selector, more],
      );
    await page.click('.nav-item:has-text("Mods Library")');
    const search = 'input[type="search"], input[placeholder^="Search"]';
    await page.waitForSelector(search);
    expect(!(await left("dragstart", ".nav-item")) && !(await left("contextmenu", ".sidebar")), "neither dragged nor with the menu of a page");
    expect(await left("contextmenu", search), "where text is written, Copy and Paste come up");
    expect(!(await left("keydown", "body", { key: "p", ctrlKey: true })) && !(await left("keydown", "body", { key: "s", ctrlKey: true })), "Ctrl+P and Ctrl+S");
    expect((await left("keydown", "body", { key: "p" })) && (await left("keydown", "body", { key: "F5" })), "a letter is a letter, and F5 still loads the window again");
  });
  await page.context().close();

  // ---- pending changes ---------------------------------------------------------
  page = await openApp(browser, "?pending", problems);
  await check("pending changes can be applied from the title bar", async () => {
    const button = page.locator('.titlebar button:has-text("Apply")');
    await button.waitFor();
    await button.click();
    await button.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- dialogs, typing and the keyboard ----------------------------------------
  page = await openApp(browser, "?unmanaged", problems);

  await check("frame: the status bar reports the game and leads to the library", async () => {
    const bar = page.locator(".statusbar");
    const text = await bar.innerText();
    expect(text.includes("Game ready") && text.includes("Mods on"), `unexpected status bar: ${text}`);
    await bar.locator('button:has-text("enabled")').click();
    await page.waitForSelector('h1:has-text("Mods Library")');
    await nav(page, "Dashboard");
  });

  await check("frame: the sidebar collapses to icons and still navigates", async () => {
    await page.click('.sidebar-foot button[aria-label="Collapse menu"]');
    await page.waitForSelector(".sidebar.collapsed");
    expect(!(await page.locator(".nav-label").first().isVisible()), "labels should be hidden when collapsed");
    await page.click('.nav-item[aria-label="Downloads"]');
    await page.waitForSelector('h1:has-text("Downloads")');
    await page.reload();
    await page.waitForSelector(".sidebar.collapsed"); // remembered
    await page.click('.sidebar-foot button[aria-label="Expand menu"]');
    await page.waitForSelector(".sidebar:not(.collapsed)");
    await nav(page, "Dashboard");
  });

  await check("servers: add one by typing its address and pressing Enter", async () => {
    await nav(page, "Server Browser");
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
    await page.click('button:has-text("Add server")');
    await page.waitForSelector(".modal");
    const before = await page.locator(".server-row").count();
    // The address field takes the focus by itself and must keep it while typing.
    await page.keyboard.type("10.20.30.40:27016", { delay: 15 });
    const value = await page.inputValue("#server-add-form input.mono");
    expect(value === "10.20.30.40:27016", `the address field holds "${value}"`);
    await page.keyboard.press("Tab");
    await page.keyboard.type("Typed server", { delay: 10 });
    await page.keyboard.press("Enter");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForFunction((n) => document.querySelectorAll(".server-row").length === n + 1, before);
    expect((await page.locator('.server-row:has-text("Typed server")').count()) === 1, "the new server is not listed under its name");
  });

  await check("dialogs: Escape closes and the focus goes back to the button", async () => {
    await page.click('button:has-text("Add server")');
    await page.waitForSelector(".modal");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    const focused = () => page.evaluate(() => document.activeElement?.textContent?.trim());
    expect((await focused()) === "Add server", `the focus went to "${await focused()}"`);
    // Also to one that was at work, and so disabled, when its dialog came.
    await nav(page, "Mods Library");
    await page.click('button:has-text("Inspect a VPK")');
    await page.waitForSelector('.modal:has-text("VPK inspector")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await focused()) === "Inspect a VPK", `the focus went to "${await focused()}"`);
  });

  await check("profiles: create one by typing a name", async () => {
    await page.click(".profile-button");
    await page.click(".menu >> text=New empty profile");
    await page.waitForSelector(".modal");
    await page.keyboard.type("Meme night", { delay: 15 });
    await page.keyboard.press("Enter");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForFunction(() => document.querySelector(".profile-button")?.textContent?.includes("Meme night"));
  });

  await check("profiles: a new one starts empty, switching back restores the old one", async () => {
    await toLibraryList(page);
    await page.waitForSelector(".mod-row");
    const enabled = await page.locator(".mod-row:not(.off)").count();
    expect(enabled === 0, `${enabled} mods are enabled in the new empty profile`);
    await page.click(".profile-button");
    await page.click('.menu button:has-text("Default")');
    await page.waitForFunction(() => document.querySelectorAll(".mod-row:not(.off)").length > 0);
  });

  await check("profiles: duplicate, rename, delete", async () => {
    await page.click(".profile-button");
    await page.click('.menu button:has-text("Duplicate")');
    await page.waitForSelector(".modal");
    // The suggested name is selected, so typing replaces it.
    await page.keyboard.type("Copy A", { delay: 10 });
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector(".profile-button")?.textContent?.includes("Copy A"));
    await page.click(".profile-button");
    await page.click('button[aria-label="Edit Copy A"]');
    await page.waitForSelector(".modal input");
    await page.keyboard.type("Copy B", { delay: 10 });
    // What the profile is for is kept with it and shown in the menu.
    await page.locator('.modal input[placeholder*="tournaments"]').fill("  Only   what is allowed in ranked  ");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector(".profile-button")?.textContent?.includes("Copy B"));
    expect((await page.locator(".profile-button").getAttribute("title")) === "Copy B: Only what is allowed in ranked", "the button says what the profile is for");
    await page.click(".profile-button");
    expect((await page.locator('.menu-row:has-text("Copy B") .profile-about').innerText()) === "Only what is allowed in ranked", "the menu shows it");
    await page.click('button[aria-label="Edit Copy B"]');
    expect((await page.locator('.modal input[placeholder*="tournaments"]').inputValue()) === "Only what is allowed in ranked", "it can be changed");
    await page.click('.modal button:has-text("Cancel")');
    await page.click(".profile-button");
    await page.click('button[aria-label="Delete Copy B"]');
    await page.waitForSelector(".modal");
    await page.click('.modal button:has-text("Delete")');
    await page.waitForFunction(() => !document.querySelector(".profile-button")?.textContent?.includes("Copy B"));
  });

  // ---- library -------------------------------------------------------------------
  await check("library: switch a mod off and on", async () => {
    await toLibraryList(page);
    const row = page.locator(".mod-row").first();
    const name = (await row.locator(".row-name").textContent()).trim();
    expect(!(await row.getAttribute("class")).includes("off"), "the first mod should start enabled");
    const isOff = (n) =>
      [...document.querySelectorAll(".mod-row")]
        .find((r) => r.querySelector(".row-name")?.textContent?.trim() === n)
        ?.classList.contains("off");
    await row.locator(".toggle").click();
    await page.waitForFunction(isOff, name);
    await page.locator(`.mod-row:has-text("${name}") .toggle`).click();
    await page.waitForFunction((n) => {
      const row = [...document.querySelectorAll(".mod-row")].find((r) => r.querySelector(".row-name")?.textContent?.trim() === n);
      return row && !row.classList.contains("off");
    }, name);
  });

  await check("library: move a mod down with the arrow button", async () => {
    const before = await rowNames();
    await page.locator(".mod-row").first().locator('button[aria-label="Move down"]').click();
    await page.waitForFunction((first) => document.querySelector(".mod-row .row-name")?.textContent?.trim() !== first, before[0]);
    const after = await rowNames();
    expect(after[0] === before[1] && after[1] === before[0], `the order is ${after.slice(0, 3).join(" | ")}`);
  });

  await check("library: drag a mod to a new position", async () => {
    // Let the answer to the previous reorder arrive before starting a drag.
    await page.waitForTimeout(500);
    const before = await rowNames();
    const a = await page.locator(".mod-row").nth(0).locator(".drag-handle").boundingBox();
    const b = await page.locator(".mod-row").nth(2).boundingBox();
    const x = a.x + a.width / 2;
    const y = a.y + a.height / 2;
    const targetY = b.y + b.height / 2 + 6;
    // A deliberate drag, with pauses: the drag library measures the rows after
    // the drag starts, and picks the drop target on pointer movement.
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x, y + 12, { steps: 4 });
    await page.waitForTimeout(120);
    await page.mouse.move(x + 20, targetY, { steps: 15 });
    await page.waitForTimeout(120);
    await page.mouse.move(x + 20, targetY + 2);
    await page.waitForTimeout(120);
    await page.mouse.up();
    await page.waitForFunction(
      ([name]) => [...document.querySelectorAll(".mod-row .row-name")][2]?.textContent?.trim() === name,
      [before[0]],
    ).catch(() => {});
    const after = await rowNames();
    expect(after[2] === before[0], `the dragged mod ended at position ${after.indexOf(before[0]) + 1}`);
    // After a drop the drag library puts the keyboard focus back on the
    // handle, a moment later. Typing that starts before then goes nowhere,
    // which is what made the search check after this one fail now and then.
    await page.waitForFunction(() => document.activeElement?.classList.contains("drag-handle"), null, { timeout: 2000 }).catch(() => {});
    await page.waitForTimeout(300);
  });

  await check("library: searching filters the list and pauses reordering", async () => {
    // The drag of the check before has to be over.
    await page.waitForFunction(() => !document.querySelector(".mod-row.dragging"));
    const all = (await rowNames()).length;
    const field = page.locator('input[aria-label="Search installed mods"]');
    await field.fill("haze");
    await page
      .waitForFunction(() => {
        const names = [...document.querySelectorAll(".mod-row .row-name")].map((n) => n.textContent ?? "");
        return names.length > 0 && names.every((n) => /haze/i.test(n));
      })
      .catch(() => {});
    const names = await rowNames();
    const held = await field.inputValue();
    expect(names.length > 0 && names.every((n) => /haze/i.test(n)), `rows: ${names.join(" | ")} (the search field holds "${held}")`);
    expect(await page.locator(".mod-row .drag-handle").first().isDisabled(), "the drag handle should be disabled while filtering");
    // Clearing the search has to bring every row back: the checks after
    // this one need the whole list.
    await field.fill("");
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length === n, all).catch(() => {});
    const back = (await rowNames()).length;
    expect(back === all, `after clearing the search ${back} of ${all} rows are listed (the field holds "${await field.inputValue()}")`);
  });

  await check("library: its search and filters are still there after leaving it; Reset and the status bar take them back", async () => {
    await toLibraryList(page);
    const rows = () => page.locator(".mod-row").count();
    const all = await rows();
    const search = page.locator('input[aria-label="Search installed mods"]');
    const chosen = () => page.locator('.segmented[aria-label="Filter"] [aria-checked="true"]').innerText();
    await search.fill("haze");
    await page.selectOption('select[aria-label="Kind"]', "skin");
    const few = await rows();
    expect(few > 0 && few < all, `${few} of ${all} rows after the search`);
    await nav(page, "Dashboard");
    await nav(page, "Mods Library");
    expect((await search.inputValue()) === "haze" && (await rows()) === few, "the search is still there");
    await page.click('.toolbar button:has-text("Reset")');
    expect((await search.inputValue()) === "" && (await rows()) === all, "Reset lists every mod");
    expect((await page.locator('.toolbar button:has-text("Reset")').count()) === 0, "nothing to reset any more");
    // What the status bar counts is what the library shows after a click on it.
    await search.fill("nothing has this name");
    await page.waitForSelector('.empty button:has-text("Show all mods")');
    await nav(page, "Dashboard");
    await page.click('.status-item:has-text("conflict")');
    await page.waitForSelector(".mod-row");
    expect((await chosen()).startsWith("Conflicts") && (await search.inputValue()) === "", `the filter is ${await chosen()}`);
    await page.click('.status-item:has-text("update")');
    await soon(async () => (await chosen()).startsWith("Updates"), "the status bar's updates");
    await page.click('.toolbar button:has-text("Reset")');
  });

  await check("library: Recently downloaded lists the newest download first, keeps the load order, and is remembered", async () => {
    const loadOrder = await rowNames();
    // name -> position in the load order, in a fixed order so two lists compare.
    const slots = async () =>
      (
        await page.locator(".mod-row").evaluateAll((rows) =>
          rows.map((r) => `${r.querySelector(".row-name")?.textContent?.trim()} = ${r.querySelector(".slot")?.textContent?.trim()}`),
        )
      ).sort();
    const before = await slots();
    await page.selectOption('select[aria-label="Order"]', "recent");
    await page.waitForSelector('.library-note:has-text("Newest download first")');
    // Each row says how long ago it was downloaded; the list goes from newest to oldest.
    const unit = { second: 1, minute: 60, hour: 3600, day: 86400, month: 2592000, year: 31104000 };
    const ages = (await page.locator(".mod-row .row-meta").allInnerTexts()).map((t) => {
      if (/(downloaded|added) just now/.test(t)) return 0;
      const m = t.match(/(?:downloaded|added) (\d+) (second|minute|hour|day|month|year)s? ago/);
      return m ? Number(m[1]) * unit[m[2]] : NaN;
    });
    expect(ages.length === loadOrder.length && ages.every((a) => Number.isFinite(a)), `every row should say when it was downloaded: ${ages.join(", ")}`);
    expect(ages.every((a, i) => i === 0 || ages[i - 1] <= a), `newest first: ${ages.join(", ")}`);
    expect(JSON.stringify(await rowNames()) !== JSON.stringify(loadOrder), "the preview's newest download is not first in the load order, so the order should change");
    // The load order itself is untouched: every mod keeps its position number.
    expect(JSON.stringify(await slots()) === JSON.stringify(before), "positions in the load order must not change");
    expect((await page.locator(".mod-row .drag-handle:not(:disabled)").count()) === 0, "dragging is off while listed by download time");
    // Remembered after leaving the page and after a restart of the window.
    await nav(page, "Dashboard");
    await toLibraryList(page);
    expect((await page.locator('select[aria-label="Order"]').inputValue()) === "recent", "the order should be remembered when coming back");
    // A restart reads it from the stored preferences (a reload here would also
    // reset the preview's made-up library, which the checks after this need).
    expect((await page.evaluate(() => localStorage.getItem("dcmm.library-order"))) === "recent", "the order should be stored for the next start");
    // Back to the load order: the same rows as before, dragging on again.
    await page.selectOption('select[aria-label="Order"]', "load");
    await page.waitForFunction((n) => JSON.stringify([...document.querySelectorAll(".mod-row .row-name")].map((e) => e.textContent.trim())) === n, JSON.stringify(loadOrder));
    expect(await page.locator(".mod-row .drag-handle").first().isEnabled(), "dragging works again in Load order");
  });

  await check("library: rename a mod in its dialog (Enter confirms)", async () => {
    await page.locator(".mod-row .row-open").first().click();
    await page.waitForSelector(".installed-head");
    const input = page.locator('.modal label:has-text("Name") input');
    await input.click();
    await input.press("Control+A");
    await page.keyboard.type("Renamed by test", { delay: 10 });
    expect((await input.inputValue()) === "Renamed by test", `the name field holds "${await input.inputValue()}"`);
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector(".modal-head h2")?.textContent === "Renamed by test");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator('.mod-row:has-text("Renamed by test")').count()) === 1, "the renamed mod is not in the list");
  });

  await check("library: switch the active file of a mod with variants", async () => {
    await page.click('.mod-row:has-text("Variants") .row-open');
    await page.waitForSelector(".unit-list");
    const states = await page
      .locator(".unit-list .toggle")
      .evaluateAll((els) => els.map((e) => e.getAttribute("aria-checked") === "true"));
    expect(states.length >= 2, `expected at least 2 files, got ${states.length}`);
    const index = states.indexOf(false);
    await page.locator(".unit-list .toggle").nth(index).click();
    await page.waitForFunction((i) => document.querySelectorAll(".unit-list .toggle")[i]?.getAttribute("aria-checked") === "true", index);
    await page.keyboard.press("Escape");
  });

  await check("manage files: the VPKs of a download are counted, and switching off the last one switches the mod off", async () => {
    await page.click('.mod-row:has-text("Variants") .row-open');
    await page.waitForSelector(".manage-files .unit-list");
    const toggles = page.locator(".manage-files .unit-list .toggle");
    const count = await toggles.count();
    // Leave one switched on.
    for (let i = 1; i < count; i++) {
      if ((await toggles.nth(i).getAttribute("aria-checked")) === "true") {
        await toggles.nth(i).click();
        await page.waitForFunction((n) => document.querySelectorAll(".manage-files .unit-list .toggle")[n]?.getAttribute("aria-checked") === "false", i);
      }
    }
    if ((await toggles.nth(0).getAttribute("aria-checked")) !== "true") {
      await toggles.nth(0).click();
      await page.waitForFunction(() => document.querySelector(".manage-files .unit-list .toggle")?.getAttribute("aria-checked") === "true");
    }
    await page.locator(`.manage-files-head:has-text("1 of ${count} switched on")`).waitFor();
    const modSwitch = page.locator(".installed-head .toggle");
    expect((await modSwitch.getAttribute("aria-checked")) === "true", "the mod starts switched on");
    // The last one off: the mod goes off, and its last VPK stays chosen.
    await toggles.nth(0).click();
    await page.waitForFunction(() => document.querySelector(".installed-head .toggle")?.getAttribute("aria-checked") === "false");
    expect((await toggles.nth(0).getAttribute("aria-checked")) === "true", "the last VPK stays chosen for next time");
    await modSwitch.click();
    await page.waitForFunction(() => document.querySelector(".installed-head .toggle")?.getAttribute("aria-checked") === "true");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("manage files: a VPK can be moved up or down inside its mod", async () => {
    await page.click('.mod-row:has-text("Variants") .row-open');
    const labels = () => page.locator(".manage-files .unit-list li .grow").allInnerTexts();
    const before = await labels();
    expect(before.length >= 2, `two VPKs at least: ${before}`);
    const items = page.locator(".manage-files .unit-list li");
    expect(await items.first().locator('button[aria-label^="Move"][aria-label$="up"]').isDisabled(), "the first one cannot go up");
    expect(await items.last().locator('button[aria-label^="Move"][aria-label$="down"]').isDisabled(), "the last one cannot go down");
    await items.nth(1).locator('button[aria-label$="up"]').click();
    await page.waitForFunction((first) => document.querySelector(".manage-files .unit-list li .grow")?.textContent?.trim() !== first, before[0].trim());
    const after = await labels();
    expect(after[0].trim() === before[1].trim() && after[1].trim() === before[0].trim(), `swapped: ${before} -> ${after}`);
    expect((await page.locator('.manage-files p:has-text("higher in the list wins")').count()) === 1, "the order is explained");
    // And back.
    await items.nth(1).locator('button[aria-label$="up"]').click();
    await page.waitForFunction((first) => document.querySelector(".manage-files .unit-list li .grow")?.textContent?.trim() === first, before[0].trim());
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("manage files: a GameBanana mod lists the files it does not hold; one that is downloaded joins the mod", async () => {
    const rowsBefore = await page.locator(".mod-row").count();
    await page.click('.mod-row:has-text("Noir Detective Haze") .row-open');
    const others = page.locator(".manage-files .other-files");
    await others.locator('.other-files-head:has-text("More files of this mod on GameBanana")').waitFor();
    const rows = others.locator(".other-file-list li");
    await rows.first().waitFor();
    // Its pending update is offered as that, not as another file.
    await others.locator('li:has-text("noir_haze_v2_d4e5f.zip") .badge:has-text("Update for this mod")').waitFor();
    expect((await others.locator('.badge:has-text("needs download")').count()) === (await rows.count()) - 1, "the rest needs downloading");
    expect((await others.locator("li.archived").count()) === 0, "archived files are left out at first");
    expect((await page.locator(".mod-file-list").count()) === 0, "a mod with one file has no list to choose from");
    const live = await rows.count();
    await others.locator('button:has-text("Show 1 archived file")').click();
    const archived = others.locator("li.archived");
    await archived.waitFor();
    expect((await rows.count()) === live + 1, "the archived file is listed on request");
    await archived.locator('button:has-text("Download")').click();
    // It joins this mod: the mod has a list of two files now, the new one is off.
    const files = page.locator(".mod-file-list li");
    await files.nth(1).waitFor({ timeout: 45_000 });
    expect((await files.count()) === 2, "two files");
    await files.nth(0).locator('.badge:has-text("In use")').waitFor();
    await files.nth(1).locator('.badge:has-text("Off")').waitFor();
    expect((await others.locator("li.archived").count()) === 0, "a file the mod holds is not offered again");
    expect((await page.locator(".modal-head h2").innerText()).trim() === "Noir Detective Haze", "the mod keeps its name");
    // And removed again: the mod is as it was.
    await files.nth(1).locator('button[aria-label^="Remove"]').click();
    const ask = page.locator('.modal:has-text("from this mod?")');
    await ask.waitFor();
    await ask.locator('button:has-text("Remove file")').click();
    await page.waitForFunction(() => !document.querySelector(".mod-file-list"));
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator(".mod-row").count()) === rowsBefore, "no other entry was made");
    // Leave no finished download behind for the update check that follows.
    await nav(page, "Downloads");
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => !document.querySelector(".dl-row.dl-done"));
    await toLibraryList(page);
  });

  await check("library: removing asks first, Cancel keeps the mod", async () => {
    const count = await page.locator(".mod-row").count();
    const name = (await page.locator(".mod-row .row-name").last().innerText()).trim();
    await page.locator(".mod-row").last().locator("button.mini.danger").click();
    await page.waitForSelector(".modal");
    await page.click('.modal button:has-text("Cancel")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator(".mod-row").count()) === count, "cancelling removed the mod anyway");
    await page.locator(".mod-row").last().locator("button.mini.danger").click();
    await page.waitForSelector(".modal");
    await page.keyboard.press("Enter"); // the confirm button holds the focus
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length === n - 1, count);
    expect((await page.locator(`.mod-row:has-text("${name}")`).count()) === 0, "the removed mod is still listed");
  });

  await check("library: the grid view switches a mod off and asks before removing", async () => {
    await page.click('.view-toggle button[aria-label="Grid view"]');
    const card = page.locator(".mod-grid .mod-card").first();
    await card.waitFor();
    const name = (await card.locator(".mod-name").innerText()).trim();
    const wasOff = (await card.getAttribute("class")).includes("off");
    await card.locator(".toggle").click();
    await page.waitForFunction(
      ([n, before]) => {
        const el = [...document.querySelectorAll(".mod-grid .mod-card")].find((c) => c.querySelector(".mod-name")?.textContent?.trim() === n);
        return el && el.classList.contains("off") !== before;
      },
      [name, wasOff],
    );
    const count = await page.locator(".mod-grid .mod-card").count();
    await card.locator(".card-action.danger").click();
    await page.waitForSelector(".modal");
    await page.click('.modal button:has-text("Cancel")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator(".mod-grid .mod-card").count()) === count, "cancelling removed the mod anyway");
    await page.click('.view-toggle button[aria-label="List view"]');
    await page.waitForSelector(".mod-row");
  });

  await check("library: VPKs placed by hand can be taken over", async () => {
    const count = await page.locator(".mod-row").count();
    await page.click('.notice button:has-text("Add it to the library")');
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length > n, count);
    await page.waitForSelector('.notice:has-text("unrecognized file")', { state: "detached" });
  });

  await check("library: check for updates, then update everything", async () => {
    await page.click('button:has-text("Check for updates")');
    await page.waitForSelector('button:has-text("Update all")');
    await updateAllFromDialog(page);
    await nav(page, "Downloads");
    await page.waitForSelector(".dl-row.dl-done", { timeout: 45_000 });
    await toLibraryList(page);
    await page.waitForSelector('button:has-text("Update all")', { state: "detached", timeout: 8000 });
  });

  await check("two skins: switching on a second skin for a hero says what both change and asks: Cancel, both or only the new one; it can be turned off", async () => {
    await toLibraryList(page);
    const row = (name) => page.locator(".mod-row").filter({ hasText: name });
    const isOn = async (name) => (await row(name).locator(".toggle").first().getAttribute("aria-checked")) === "true";
    const waitOn = (name, on) =>
      page.waitForFunction(
        ([n, o]) => [...document.querySelectorAll(".mod-row")].some((r) => r.textContent.includes(n) && r.querySelector(".toggle")?.getAttribute("aria-checked") === String(o)),
        [name, on],
      );
    const place = (name) => page.evaluate((n) => [...document.querySelectorAll(".mod-row")].findIndex((r) => r.textContent.includes(n)), name);
    const noir = "Noir Detective Haze";
    const midnight = "Midnight Haze";
    expect((await isOn(noir)) && !(await isOn(midnight)), "one Haze skin is on to begin with");
    const question = page.locator('.modal:has(h2:text-is("Two skins for Haze"))');

    await row(midnight).locator(".toggle").first().click();
    await question.waitFor();
    const said = await question.innerText();
    expect(said.includes(`"${midnight}" and "${noir}" can get in each other's way: both change 27 files, among them the 3D model "haze"`), said);
    await question.locator('summary:has-text("Which files")').click();
    await question.locator("text=models/heroes_staging/haze/haze.vmdl_c").waitFor();
    await question.locator("text=and 19 more").waitFor();
    expect((await question.locator('[role="radio"][aria-checked="true"]').innerText()).includes(midnight), "the new one counts unless told otherwise");
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    expect(!(await isOn(midnight)), "Cancel leaves it off");

    // Both, and the new one counts: it moves right above the other.
    await row(midnight).locator(".toggle").first().click();
    await question.locator('button:has-text("Use both")').click();
    await waitOn(midnight, true);
    expect(await isOn(noir), "the other stays on");
    expect((await place(midnight)) + 1 === (await place(noir)), `right above it: ${await place(midnight)}, ${await place(noir)}`);
    await row(midnight).locator(".toggle").first().click();
    await waitOn(midnight, false);
    // Both, and the one that was on counts.
    await row(midnight).locator(".toggle").first().click();
    await question.locator('[role="radio"]').filter({ hasText: noir }).click();
    await question.locator('button:has-text("Use both")').click();
    await waitOn(midnight, true);
    expect((await place(noir)) < (await place(midnight)), "it stands higher now");
    await row(midnight).locator(".toggle").first().click();
    await waitOn(midnight, false);

    await row(midnight).locator(".toggle").first().click();
    await question.locator('button:has-text("Only the new one")').click();
    await waitOn(noir, false);
    expect(await isOn(midnight), "only the new one is on");
    // Back as it was, the other way.
    await row(noir).locator(".toggle").first().click();
    await question.locator('button:has-text("Only the new one")').click();
    await waitOn(midnight, false);
    await waitOn(noir, true);

    // Without the question, both are simply on.
    const warn = '.toggle[aria-label="Warn when a second skin for a hero is switched on"]';
    const setWarn = async (on) => {
      await settingsSection(page, "Mods");
      await page.locator(warn).click();
      await page.waitForFunction(([t, o]) => document.querySelector(t)?.getAttribute("aria-checked") === String(o), [warn, on]);
      await toLibraryList(page);
    };
    await setWarn(false);
    await row(midnight).locator(".toggle").first().click();
    await waitOn(midnight, true);
    expect((await question.count()) === 0 && (await isOn(noir)), "no question with the setting off");
    await row(midnight).locator(".toggle").first().click();
    await waitOn(midnight, false);
    await setWarn(true);
  });

  // ---- skins ---------------------------------------------------------------------
  await check("skins: picking another skin switches the hero's current one off", async () => {
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    await page.waitForSelector(".skin-options");
    const active = (await page.locator(".skin-options button.active").innerText()).trim();
    const other = page.locator(".skin-options button:not(.active, .preview-open)").filter({ hasNotText: "Default look" }).first();
    const otherName = (await other.locator("strong").innerText()).trim();
    await other.click();
    await page.click('.modal button:has-text("Only the new one")');
    await page.waitForFunction((n) => document.querySelector(".skin-options button.active")?.textContent?.includes(n), otherName);
    await page.click('.modal button:has-text("Done")');
    await toLibraryList(page);
    const rows = await page
      .locator(".mod-row")
      .evaluateAll((els) => els.map((e) => ({ name: e.querySelector(".row-name")?.textContent?.trim(), off: e.classList.contains("off") })));
    const now = rows.find((r) => r.name === otherName);
    const before = rows.find((r) => active.includes(r.name));
    expect(now && !now.off, `${otherName} should be enabled`);
    expect(before && before.off, `${before?.name} should have been switched off`);
  });

  await check("skins: the default look disables every skin of the hero", async () => {
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    await page.click('.skin-options button:has-text("Default look")');
    await page.waitForFunction(() => document.querySelector(".skin-options button.active")?.textContent?.includes("Default look"));
    await page.click('.modal button:has-text("Done")');
  });

  // ---- browse and downloads --------------------------------------------------------
  await check("browse: search, open a mod, start a download", async () => {
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .mod-card");
    await page.locator(".search-box input").fill("haze");
    await page.waitForFunction(() => {
      const names = [...document.querySelectorAll(".mod-card .mod-name")].map((n) => n.textContent ?? "");
      return names.length > 0 && names.every((n) => /haze/i.test(n));
    });
    await page.locator(".search-box input").fill("");
    // The whole first page again, loaded: the next check clicks its cards.
    await page.waitForFunction(() => document.querySelectorAll(".mod-grid:not(.loading) .mod-card").length === 24);
  });

  await check("store: a card's button installs a one-file mod and opens the details otherwise", async () => {
    // Preview data: some mods have one file, some have two. Try cards until
    // both behaviours were seen.
    const free = page.locator(".mod-grid .mod-card").filter({ has: page.locator(".card-action:not(:disabled)") });
    const names = (await free.locator(".mod-name").allInnerTexts()).map((t) => t.trim()).slice(0, 8);
    let installed = null;
    let opened = false;
    for (const name of names) {
      if (installed && opened) break;
      await page.locator(".mod-grid .mod-card").filter({ hasText: name }).first().locator(".card-action").click();
      const handle = await page.waitForFunction(
        (n) => {
          if (document.querySelector(".gb-details")) return "details";
          const told = [...document.querySelectorAll(".toast")].some((t) => t.textContent?.includes(`Downloading "${n}"`));
          return told ? "download" : null;
        },
        name,
        { timeout: 8000 },
      );
      if ((await handle.jsonValue()) === "details") {
        opened = true;
        await page.keyboard.press("Escape");
        await page.waitForSelector(".gb-details", { state: "detached" });
      } else if (!installed) {
        installed = name;
        // While its file is on the way the button is busy, so it cannot be queued twice.
        const queued = page.locator(".mod-grid .mod-card").filter({ hasText: name }).first();
        expect(await queued.locator(".card-action").isDisabled(), "the install button should be busy during the download");
      }
    }
    expect(opened, "no card opened the details for a mod with several files");
    expect(installed, "no card installed a mod with a single file");
    // A mod that is already installed offers the on/off switch instead.
    const owned = page.locator(".mod-grid .mod-card").filter({ has: page.locator('.flag:has-text("Installed")') }).first();
    expect((await owned.locator(".toggle").count()) === 1 && (await owned.locator(".card-action").count()) === 0, "an installed mod should show its switch");

    // Leave no download behind for the next check.
    await nav(page, "Downloads");
    for (const row of await page.locator(".dl-row").filter({ has: page.locator('button:has-text("Cancel")') }).all()) {
      await row.locator('button:has-text("Cancel")').click();
    }
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => document.querySelectorAll(".dl-row").length === 0);
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .mod-card");
  });

  await check("downloads: cancel one, retry it, clear the finished ones", async () => {
    await installPlainFile(page);
    await nav(page, "Downloads");
    const row = page.locator(".dl-row").filter({ has: page.locator('button:has-text("Cancel")') }).first();
    const name = (await row.locator("strong").first().innerText()).trim();
    await row.locator('button:has-text("Cancel")').click();
    await page.locator(".dl-row").filter({ hasText: name }).locator('button:has-text("Retry")').click();
    await page.waitForFunction(
      (n) => [...document.querySelectorAll(".dl-row")].some((r) => r.textContent.includes(n) && r.classList.contains("dl-done")),
      name,
      { timeout: 45_000 },
    );
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => document.querySelectorAll(".dl-row").length === 0);
  });

  await check("new mods: with Switch new mods on off, a downloaded mod stays off and its download says so", async () => {
    await settingsSection(page, "Mods");
    const toggle = page.locator('.toggle[aria-label="Switch new mods on"]');
    expect((await toggle.getAttribute("aria-checked")) === "true", "on by default, as before");
    await toggle.click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Switch new mods on"]')?.getAttribute("aria-checked") === "false");
    expect((await page.locator('.toggle[aria-label="Switch held mods on when Deadlock closes"]').getAttribute("aria-disabled")) === "true" || (await page.locator('.toggle[aria-label="Switch held mods on when Deadlock closes"]').isDisabled()), "nothing is held back, so that switch has nothing to do");
    await nav(page, "Mods Store");
    const title = await installPlainFile(page);
    await nav(page, "Downloads");
    const row = page.locator(".dl-row.dl-done").filter({ hasText: title });
    await row.waitFor({ timeout: 45_000 });
    await row.locator('.dl-note:has-text("Added switched off")').waitFor();
    await nav(page, "Mods Library");
    const card = page.locator(".mod-grid .mod-card, .mod-row").filter({ hasText: title }).first();
    await card.waitFor();
    expect((await card.locator('.toggle').getAttribute("aria-checked")) === "false", "the new mod is off");
    // Back to the default for the checks that follow.
    await settingsSection(page, "Mods");
    await page.locator('.toggle[aria-label="Switch new mods on"]').click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Switch new mods on"]')?.getAttribute("aria-checked") === "true");
    await nav(page, "Downloads");
    await page.click('button:has-text("Clear finished")');
  });

  await check("downloads: Pause keeps what arrived, and Resume on the mod's page continues from there", async () => {
    await nav(page, "Mods Store");
    const title = await installPlainFile(page);
    await nav(page, "Downloads");
    const row = page.locator(".dl-row").filter({ hasText: title });
    // Some bytes first, so there is something to keep.
    await page.waitForFunction(
      (n) => [...document.querySelectorAll(".dl-row.dl-downloading")].some((r) => r.textContent.includes(n) && Number(r.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow") ?? 0) >= 5),
      title,
      { timeout: 20_000 },
    );
    await row.locator('button:has-text("Pause")').click();
    await page.waitForSelector(".dl-row.dl-paused");
    const line = row.locator(".dl-paused-line");
    const pausedAt = Number(((await line.innerText()).match(/Paused at (\d+)%/) ?? [])[1]);
    // The bar rounds and the line rounds down, so the line can show one less.
    expect(pausedAt >= 1 && pausedAt < 100, `the paused line should say how far it got: ${await line.innerText()}`);
    await page.waitForTimeout(1200);
    expect(Number(((await line.innerText()).match(/Paused at (\d+)%/) ?? [])[1]) === pausedAt, "nothing arrives while paused");
    expect((await row.locator('button:has-text("Pause")').count()) === 0 && (await row.locator('button:has-text("Resume")').count()) === 1, "a paused download offers Resume");
    expect((await page.locator(".dl-row.dl-downloading").count()) === 0, "a paused download frees its slot");

    // The mod's page knows it is paused and continues it.
    await nav(page, "Mods Store");
    await page.locator(".mod-grid .mod-card").filter({ hasText: title }).first().locator(".mod-card-open").click(EDGE);
    const resume = page.locator(`.file-row button:has-text("Resume (${pausedAt}%)")`);
    await resume.waitFor();
    await resume.click();
    await page.keyboard.press("Escape");
    await nav(page, "Downloads");
    // It goes on from where it stopped, not from 0, and finishes.
    await page.waitForFunction(
      ([n, at]) => [...document.querySelectorAll(".dl-row")].some((r) => r.textContent.includes(n) && (r.classList.contains("dl-done") || (r.classList.contains("dl-downloading") && Number(r.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow") ?? -1) >= at))),
      [title, pausedAt],
      { timeout: 20_000 },
    );
    await page.waitForFunction(
      (n) => [...document.querySelectorAll(".dl-row")].some((r) => r.textContent.includes(n) && r.classList.contains("dl-done")),
      title,
      { timeout: 45_000 },
    );
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => document.querySelectorAll(".dl-row").length === 0);
  });

  let twoFiles = "";
  await check("files: two files of a mod are ticked and downloaded together, into one library entry", async () => {
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .mod-card");
    // A mod with two files to choose from shows tick boxes on its page.
    let title = null;
    for (const card of (await page.locator(".mod-grid .mod-card").all()).slice(0, 24)) {
      await card.locator(".mod-card-open").click(EDGE);
      await page.waitForSelector(".file-row");
      if ((await page.locator(".file-pick-bar").count()) === 1 && (await page.locator(".file-row .file-pick:not(:disabled)").count()) >= 2) {
        title = (await page.locator(".modal-head h2").innerText()).trim();
        break;
      }
      await page.keyboard.press("Escape");
      await page.waitForSelector(".modal", { state: "detached" });
    }
    expect(title, "no mod in the first cards has two files to choose from");
    const bar = page.locator(".file-pick-bar");
    await bar.locator("text=/2 files · .* Tick some to download only those/").waitFor();
    await bar.locator('button:has-text("Download all")').waitFor();
    await bar.locator('button:has-text("Select all")').click();
    await bar.locator("text=/2 files selected/").waitFor();
    await bar.locator('button:has-text("Download selected")').click();
    await page.keyboard.press("Escape");
    await nav(page, "Downloads");
    await page.locator(".dl-row").filter({ hasText: title }).filter({ hasText: "_no_fx_" }).first().waitFor();
    expect((await page.locator(".dl-row").filter({ hasText: title }).count()) === 2, "one download per file");
    twoFiles = title;
    await page.waitForFunction(
      (n) => [...document.querySelectorAll(".dl-row.dl-done")].filter((r) => r.textContent.includes(n)).length === 2,
      title,
      { timeout: 60_000 },
    );
  });

  await check("files: after a download that holds several VPKs, the picker asks which to use", async () => {
    expect(twoFiles, "the check before this one downloads the files");
    const held = await page.evaluate((n) => window.__dcmmPreview.files(n), twoFiles);
    // Whichever arrived first, the first one ticked is the one in use.
    expect(JSON.stringify(held?.sort()) === JSON.stringify([["Main file", true], ["Without particle effects", false]]), `one entry holds both files, the first in use: ${JSON.stringify(held)}`);
    const dialog = page.locator('[role="dialog"]:has-text("Choose which files to use")');
    await dialog.waitFor();
    // Only the VPKs of the file that holds several are asked about.
    await dialog.locator("text=Without particle effects").first().waitFor();
    await dialog.locator("text=came with 3 VPK files").waitFor();
    await dialog.locator("text=None of them is in use yet").waitFor();
    const boxes = dialog.locator('.pick-list input[type="checkbox"]');
    expect((await boxes.count()) === 3, "one tick box per VPK of the download");
    expect(!(await boxes.nth(0).isChecked()) && !(await boxes.nth(1).isChecked()) && !(await boxes.nth(2).isChecked()), "none is on, as installed");
    await dialog.locator('button:has-text("Select all")').click();
    await dialog.locator('button:has-text("Use selected (3)")').waitFor();
    await boxes.nth(2).uncheck();
    await dialog.locator("text=/2 of 3 selected/").waitFor();
    await dialog.locator('button:has-text("Use selected (2)")').click();
    await dialog.waitFor({ state: "detached" });
    const units = await page.evaluate((n) => window.__dcmmPreview.units(n), twoFiles);
    expect(["[true,true,true,false]", "[true,true,false,true]"].includes(JSON.stringify(units)), `the choice should be applied, the other file left alone: ${JSON.stringify(units)}`);
    // A mod with one VPK did not ask, and nothing asks again.
    await page.waitForTimeout(500);
    expect((await page.locator('[role="dialog"]').count()) === 0, "no other picker should open");
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => document.querySelectorAll(".dl-row").length === 0);
  });

  // ---- themes ----------------------------------------------------------------------
  await check("themes: build one, save it, see it applied", async () => {
    await nav(page, "Themes");
    await page.click('button:has-text("Create theme")');
    await page.waitForSelector(".builder");
    const name = page.locator('.modal label:has-text("Name") input');
    await name.click();
    await name.press("Control+A");
    await page.keyboard.type("Test theme", { delay: 10 });
    const accent = page.locator('input[aria-label="Accent hex value"]');
    await accent.click();
    await accent.press("Control+A");
    await page.keyboard.type("#33ddaa", { delay: 10 });
    await accent.press("Tab");
    await page.click('.modal button:has-text("Save and apply")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator('.theme-card.active:has-text("Test theme")').count()) === 1, "the saved theme is not the active card");
    const accentNow = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--accent").trim());
    expect(accentNow.toLowerCase() === "#33ddaa", `--accent is ${accentNow}`);
  });

  await check("themes: switch to a built-in one, copy it, delete the copy", async () => {
    await page.click('.theme-card:has-text("Patina") .theme-pick');
    await page.waitForSelector('.theme-card.active:has-text("Patina")');
    const background = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim().toLowerCase());
    const before = await background();
    await page.click('button[aria-label="Customise Patina"]');
    await page.waitForSelector(".builder");
    await page.click('.modal button:has-text("Save and apply")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await background()) === before, "the copy changed the background color");
    await page.locator(".theme-card.active button.mini.danger").click();
    await page.waitForSelector(".modal");
    await page.click('.modal button:has-text("Delete")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator(".theme-card.active").count()) === 1, "one theme must stay active after deleting the current one");
  });

  await check("themes: quiet text and signals can be read in every theme that comes with DCMM", async () => {
    const cards = await page.locator(".theme-card:not(:has(button.mini.danger))").all();
    expect(cards.length >= 10, `${cards.length} built-in themes`);
    const poor = [];
    for (const card of cards) {
      const name = (await card.locator(".theme-name").innerText()).split("\n")[0].trim();
      await card.locator(".theme-pick").click();
      await card.locator('.theme-pick[aria-pressed="true"]').waitFor();
      const ratios = await page.evaluate(() => {
        const value = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
        const light = (hex) => {
          const [r, g, b] = [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const ratio = (a, b) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);
        const out = [];
        for (const ink of ["--text", "--text-muted", "--text-faint", "--accent-text", "--danger", "--warning", "--success", "--info"])
          for (const under of ["--bg", "--surface", "--surface-2"]) out.push([`${ink} on ${under}`, ratio(value(ink), value(under))]);
        for (const [ink, under] of [["--on-accent", "--accent"], ["--on-warning", "--warning"], ["--on-success", "--success"]]) out.push([`${ink} on ${under}`, ratio(value(ink), value(under))]);
        out.push(["white on --danger-solid", ratio("#ffffff", value("--danger-solid"))]);
        return out;
      });
      poor.push(...ratios.filter(([, r]) => !(r >= 4.45)).map(([what, r]) => `${name}: ${what} ${r.toFixed(2)}`));
    }
    expect(poor.length === 0, `too little contrast: ${poor.join("; ")}`);
    await page.locator(".theme-card").first().locator(".theme-pick").click();
  });

  await check("themes: broken JSON is explained and the dialog stays open", async () => {
    await page.click('button:has-text("Import JSON")');
    await page.waitForSelector(".modal textarea");
    await page.keyboard.type('{"name": "Broken", "bg": "not-a-color"}', { delay: 2 });
    await page.click(".modal button.btn-primary");
    await page.waitForFunction(() => /not a DCMM theme/i.test(document.querySelector(".toasts")?.textContent ?? ""));
    expect((await page.locator(".modal").count()) === 1, "the dialog closed on invalid input");
    await page.keyboard.press("Escape");
  });

  // ---- crosshair and autoexec --------------------------------------------------------
  const crosshairCode = () => page.inputValue('textarea[aria-label="Crosshair code"]');
  /** What the code to share says; the test backend puts the whole crosshair in. */
  const inCode = async () => JSON.parse(atob((await crosshairCode()).slice(3).replace(/\./g, "+").replace(/_/g, "/")));
  const loadCode = async (code) => {
    await page.click('button:has-text("Paste a code")');
    await page.fill(".modal textarea", code);
    await page.click('.modal button:has-text("Load it")');
    await page.waitForSelector(".modal", { state: "detached" });
  };

  await check("crosshair: the editor starts with the game's own; codes of both kinds are loaded, and the code to share is the game's kind", async () => {
    await nav(page, "Crosshairs");
    await soon(async () => (await page.inputValue('input[aria-label="Color code"]')) === "#ffb4ff", "the game's crosshair in the editor");
    await loadCode("citadel_crosshair_pip_gap 7; citadel_crosshair_pip_width 5; citadel_crosshair_color_r 10; citadel_crosshair_color_g 200; citadel_crosshair_color_b 30");
    expect((await page.inputValue('input[aria-label="Gap value"]')) === "7", "the gap was not loaded");
    expect((await page.inputValue('input[aria-label="Width value"]')) === "5", "the width was not loaded");
    expect((await page.inputValue('input[aria-label="Color code"]')) === "#0ac81e", "the color was not loaded");
    // The code comes from the app, a moment after the sliders change.
    expect((await crosshairCode()).startsWith("DL."), "the code to share is one of the game's");
    await page.fill('input[aria-label="Dot size value"]', "33");
    await soon(async () => (await inCode()).dotSize === 33, "the dot's size in the code");
    await page.fill('input[aria-label="Border color code"]', "#ff8800");
    await soon(async () => (await inCode()).outlineGreen === 0x88 && (await page.inputValue('input[type="color"][aria-label="Border color"]')) === "#ff8800", "the border's color in the code");
    const code = await crosshairCode();
    await page.click('.preset:has-text("Dot only") button');
    await soon(async () => (await crosshairCode()) !== code, "the preset's code");
    await loadCode(`mine is ${code}`);
    await soon(async () => (await page.inputValue('input[aria-label="Dot size value"]')) === "33" && (await page.inputValue('input[aria-label="Border color code"]')) === "#ff8800", "the code of the game to be loaded");

    // A wrong entry is no fault of DCMM's: a warning in the log.
    const logged = page.waitForEvent("console", (m) => m.type() === "warning" && m.text().includes('action "parse" failed'));
    await page.click('button:has-text("Paste a code")');
    await page.fill(".modal textarea", "hello");
    await page.click('.modal button:has-text("Load it")');
    await page.waitForSelector('.toast:has-text("no crosshair code")');
    await logged;
    await page.click('.modal button:has-text("Cancel")');
  });

  await check("crosshair: save a preset, load it again, put it into the game and take it out", async () => {
    const gap = page.locator('input[aria-label="Gap value"]');
    await gap.fill("9");
    await gap.press("Tab");
    await page.fill('input[placeholder="Name this crosshair…"]', "Wide nine");
    await page.keyboard.press("Enter");
    await page.waitForSelector('.preset:has-text("Wide nine")');
    await page.click('.preset:has-text("Game default") button');
    await page.waitForFunction(() => document.querySelector('input[aria-label="Gap value"]').value !== "9");
    await page.click('.preset:has-text("Wide nine") button');
    await page.waitForFunction(() => document.querySelector('input[aria-label="Gap value"]').value === "9");
    await page.click('button:has-text("Use in game")');
    await page.waitForSelector('.notice:has-text("Your crosshair is in the game.")');
    await gap.fill("20");
    await nav(page, "Dashboard");
    await nav(page, "Crosshairs");
    await soon(async () => (await gap.inputValue()) === "20", "what was changed, as it was left");
    await page.click('button:has-text("Load the game")');
    await soon(async () => (await gap.inputValue()) === "9", "the crosshair in the game");
    await page.click('.toast:has-text("crosshair is loaded") button:has-text("Undo")');
    await soon(async () => (await gap.inputValue()) === "20", "the one before, brought back");
    await page.click('.notice button:has-text("Take it out")');
    await page.waitForSelector('.notice:has-text("Your crosshair is in the game.")', { state: "detached" });
    await page.click('button:has-text("Load the game")');
    expect((await gap.inputValue()) === "4", "the former crosshair is back in the game");
  });

  await check("crosshair: only what matters can be set, and the preview follows", async () => {
    await page.click('.preset:has-text("Game default") button');
    const same = page.locator('.toggle[aria-label="Same gap for every hero"]');
    expect(await same.isDisabled(), "the gap of the weapons counts as long as the lines move");
    await page.click('.segmented[aria-label="Weapon"] button:has-text("Abrams")');
    const lit = () => page.locator(".xhair-stage canvas").nth(1).evaluate((canvas) => {
      const { data, width } = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height);
      let first = width;
      for (let i = 0; i < data.length; i += 4) if (data[i + 3]) first = Math.min(first, (i / 4) % width);
      return width / 2 - first;
    });
    // 4 + 4 + 8 for the line, 1 for its border; with Abrams' weapon 22 more.
    const ratio = await page.evaluate(() => window.devicePixelRatio);
    const zoom = async () => Number((await page.locator(".xhair-zoom").nth(1).innerText()).replace("×", ""));
    const ends = async (at) => Math.abs((await lit()) - at * (await zoom()) * ratio) <= 2;
    await soon(() => ends(39), "the lines to end where Abrams' weapon puts them");
    await page.click('.toggle[aria-label="Lines move"]');
    await same.click();
    await page.waitForSelector('.segmented[aria-label="Weapon"]', { state: "detached" });
    await soon(async () => (await zoom()) === 4 && (await ends(17)), "the lines near the middle at 4×");
    expect((await page.locator(".xhair-zoom").first().innerText()) === "1×", "the small preview is zoomed");
  });

  await check("autoexec: edit, look at another page, save with Ctrl+S; the text is still there later", async () => {
    await nav(page, "Autoexec Config");
    await page.locator("textarea.editor").click();
    await page.keyboard.press("Control+End");
    await page.keyboard.type("\ncl_showfps 1", { delay: 5 });
    await nav(page, "Dashboard");
    await nav(page, "Autoexec Config");
    await page.waitForSelector(".unsaved");
    expect((await page.inputValue("textarea.editor")).includes("cl_showfps 1"), "what was not saved yet is lost");
    await page.locator("textarea.editor").click();
    expect(await page.locator(".page-head button.btn-primary").isEnabled(), "Save stays disabled after editing");
    await page.keyboard.press("Control+S");
    await page.waitForFunction(() => document.querySelector(".page-head button.btn-primary")?.hasAttribute("disabled"));
    await nav(page, "Dashboard");
    await nav(page, "Autoexec Config");
    expect((await page.inputValue("textarea.editor")).includes("cl_showfps 1"), "the saved text did not come back");
  });

  await check("autoexec: lines with commands the game does not have are named, and only those that do nothing become comments", async () => {
    const editor = page.locator("textarea.editor");
    const before = await editor.inputValue();
    const mine = ["fps_max 240", "r_gone_with_it 1 // an old one", 'bind "F5" "r_gone_with_it 0; toggleconsole"', 'alias "+quick" "r_gone_as_well 1"', "+quick", "// r_gone_long_ago 1", 'bind "F6" "say r_gone_words"'].join("\n");
    await editor.fill(`${before.trimEnd()}\n${mine}`);
    expect((await page.locator(".unknown-lines").count()) === 0, "nothing is asked while the text is being written");
    await page.keyboard.press("Control+S");
    await page.waitForSelector(".unknown-lines");
    const first = before.trimEnd().split("\n").length;
    const lines = (await page.locator(".unknown-lines li").allInnerTexts()).map((l) => l.trim());
    expect(
      lines.join("|") === [`Line ${first + 2}: r_gone_with_it 1 // an old one`, `Line ${first + 3}: bind "F5" "r_gone_with_it 0; toggleconsole" (only r_gone_with_it)`, `Line ${first + 4}: alias "+quick" "r_gone_as_well 1"`].join("|"),
      lines.join("|"),
    );
    await page.click('.notice button:has-text("Turn them into comments")');
    const after = (await editor.inputValue()).split("\n");
    expect(after[first + 1] === "// r_gone_with_it 1 // an old one" && after[first + 2].startsWith("bind") && after[first + 3].startsWith("// alias"), after.slice(first).join("|"));
    expect((await page.locator(".unknown-lines li").count()) === 1, "one line is left, which still does something");
    expect((await page.locator('.notice button:has-text("comment")').count()) === 0, "it stays as it is");
    await editor.fill(before);
    await page.keyboard.press("Control+S");
    await page.waitForSelector(".unknown-lines", { state: "detached" });
  });

  // ---- stats and settings ------------------------------------------------------------
  await check("stats: clicking a column header sorts, the period can be changed", async () => {
    await nav(page, "Stats");
    await page.waitForSelector(".stats-table tbody tr");
    const first = async () => (await page.locator(".stats-table tbody tr").first().innerText()).replace(/\s+/g, " ");
    const before = await first();
    await page.click('.stats-table th:has-text("Pick rate")'); // anywhere in the cell
    await page.waitForTimeout(200);
    expect((await first()) !== before, "sorting by pick rate did not change the first row");
    await page.click('.segmented button:has-text("30 days")');
    await page.waitForSelector(".stats-table tbody tr");
  });

  await check("settings: launch options are switches, choices and options of your own", async () => {
    await settingsSection(page, "Launch options");
    const line = () => page.locator(".launch-line code").innerText();
    const becomes = (text) => page.waitForFunction((t) => document.querySelector(".launch-line code")?.textContent === t, text).catch(async () => expect(false, `the line is "${await line()}", not "${text}"`));
    await becomes("-novid");
    await page.click('.toggle[aria-label="High priority"]');
    await becomes("-novid -high");
    await page.click('.segmented[aria-label="Graphics"] button:has-text("Vulkan")');
    await page.click('.segmented[aria-label="Window"] button:has-text("Borderless")');
    await becomes("-novid -high -vulkan -sw -noborder");
    const add = async (name, args) => {
      await page.click('button:has-text("Add an option")');
      await page.fill('input[aria-label="Name of the option"]', name);
      await page.fill('input[aria-label="Options"]', args);
      await page.keyboard.press("Enter");
      await page.waitForSelector(".own-option-form", { state: "detached" });
    };
    await add("Frame limit", "+fps_max 240");
    await becomes("-novid -high -vulkan -sw -noborder +fps_max 240");
    // Something with a switch of its own is not kept twice.
    await add("", "-condebug +cl_showfps 1");
    await page.waitForSelector('.toast:has-text("There is a switch for that: Write a console log")');
    await becomes("-novid -condebug -high -vulkan -sw -noborder +fps_max 240 +cl_showfps 1");
    expect((await page.locator('.toggle[aria-label="Write a console log"]').getAttribute("aria-checked")) === "true", "its switch is on");
    // Each own option can be switched, changed and removed.
    await page.click('.own-options .toggle[aria-label="Frame limit"]');
    await becomes("-novid -condebug -high -vulkan -sw -noborder +cl_showfps 1");
    await page.click('button[aria-label="Change Frame limit"]');
    await page.fill('input[aria-label="Options"]', "+fps_max 144");
    await page.click('.own-option-form button:has-text("Save")');
    await page.click('.own-options .toggle[aria-label="Frame limit"]');
    await page.click('button[aria-label="Remove +cl_showfps 1"]');
    await page.click('.segmented[aria-label="Window"] button:has-text("As in the game")');
    await becomes("-novid -condebug -high -vulkan +fps_max 144");
    await page.click('.toggle[aria-label="Use them without mods, too"]');
    await nav(page, "Dashboard");
    await settingsSection(page, "Launch options");
    await becomes("-novid -condebug -high -vulkan +fps_max 144");
    expect((await page.locator('.toggle[aria-label="Use them without mods, too"]').getAttribute("aria-checked")) === "false", "the switch for launching without mods was kept");
    // What the game no longer knows says so, and the rest does not.
    await add("Old", "-windowed +r_gone_now 1");
    await page.waitForSelector('.own-options .warning-text:has-text("-windowed and r_gone_now mean nothing to your version of Deadlock")');
    expect((await page.locator(".own-options .warning-text").count()) === 1, "nothing about the frame limit");
    await page.click('button[aria-label="Remove Old"]');
    // The settings search finds the page by what is on it.
    await page.fill('input[aria-label="Search settings"]', "vulkan");
    expect((await page.locator(".settings-nav-item").allInnerTexts()).join().trim() === "Launch options", "the search finds the page");
    await page.fill('input[aria-label="Search settings"]', "");
  });

  await check("settings: switches are saved", async () => {
    await settingsSection(page, "Mods");
    const auto = page.locator('.field-inline:has-text("Apply changes automatically") .toggle');
    const was = await auto.getAttribute("aria-checked");
    await auto.click();
    await page.waitForFunction(
      (w) => document.querySelector('.toggle[aria-label="Apply changes automatically"]')?.getAttribute("aria-checked") !== w,
      was,
    );
    await settingsSection(page, "Backups");
    await page.click('button:has-text("Create snapshot")');
    await page.waitForSelector(".backup-list li");
    await nav(page, "Dashboard");
    await settingsSection(page, "Mods");
    const now = await page.locator('.field-inline:has-text("Apply changes automatically") .toggle').getAttribute("aria-checked");
    expect(now !== was, "the switch went back after leaving the page");
  });

  await check("settings: the list on the left opens each part, the autoexec editor and the themes", async () => {
    for (const [entry, heading] of [
      ["Launch options", "Launch options"],
      ["Application", "Application"],
      ["Logging", "Logging"],
      ["About", "About"],
      ["Autoexec.cfg", "Autoexec Config"],
      ["Themes", "Themes"],
    ]) {
      await page.click(`.settings-nav-item:has-text("${entry}")`);
      await page.waitForSelector(`.settings-body :is(h1, h2):has-text("${heading}")`);
      expect(await page.locator('.nav-item.active:has-text("Settings")').count(), `Settings is not selected in the sidebar on "${entry}"`);
    }
    await page.fill('.settings-nav input[type="search"]', "backup");
    expect((await page.locator(".settings-nav-item").count()) === 1, "the search should leave only Backups");
    await page.fill('.settings-nav input[type="search"]', "");
  });

  await check("dashboard: the banner moves on, a shelf card opens a mod, a hero leads to the store", async () => {
    await nav(page, "Dashboard");
    await page.waitForSelector(".featured-title");
    const first = await page.locator(".featured-title").innerText();
    await page.click('.featured-arrow.next');
    await page.waitForFunction((t) => document.querySelector(".featured-title")?.textContent !== t, first);
    await page.click(".featured-view");
    await page.waitForSelector(".modal");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    const hero = (await page.locator(".hero-chip:not(.hero-chip-random)").first().innerText()).trim();
    await page.locator(".hero-chip:not(.hero-chip-random)").first().click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    // The store opens on the hero's own category (Skins > hero), which also
    // lists mods whose name does not mention the hero.
    await page.waitForFunction((name) => {
      const sub = document.querySelector('select[aria-label$="sub-category"]');
      const tags = [...document.querySelectorAll(".mod-grid:not(.loading) .mod-card-tag")].map((t) => t.textContent?.trim());
      return !!sub?.selectedOptions[0]?.textContent?.startsWith(name) && tags.length > 0 && tags.every((t) => t === name);
    }, hero);
    expect((await page.locator('.toolbar input[type="search"]').inputValue()) === "", "a hero with a category of its own needs no search text");
  });

  await check("dashboard: GameBanana's top mod of the week leads the banner; trending and featured rows; See all opens the featured mods", async () => {
    await nav(page, "Dashboard");
    await page.waitForSelector('.featured-kicker:has-text("Top mod of the week on GameBanana")');
    expect((await page.locator(".featured-description").innerText()).includes("week"), "the weekly top mod comes with the start of its description");
    const shelf = (name) => page.locator(".shelf").filter({ has: page.locator(`.shelf-title:has-text("${name}")`) });
    await page.waitForFunction(() => [...document.querySelectorAll(".shelf-title")].some((t) => t.textContent.includes("Trending on")) && [...document.querySelectorAll(".shelf-title")].some((t) => t.textContent.includes("Featured by")));
    // Today, the week and the month share mods in the preview data: each is listed once.
    const trending = await shelf("Trending on").locator(".mod-card .mod-name").allInnerTexts();
    expect(trending.length >= 3 && trending.length <= 9, `the trending row lists the top mods of today, the week and the month: ${trending.length}`);
    // These records have no dates: the card shows none instead of 1970.
    expect((await shelf("Trending on").locator(".mod-card .mod-date").count()) === 0, "a trending card shows no made-up date");
    expect((await shelf("Trending on").locator('.mod-card [title="Views"]').count()) === 0, "nor a view count of 0, which these records do not carry");
    expect((await page.locator(".featured-tab").first().innerText()).trim().toLowerCase() === "this week", "the banner's first tab is the week's top mod");
    const picks = await shelf("Featured by").locator(".mod-card").count();
    expect(picks >= 1 && picks <= 12, `the featured row lists up to 12 mods: ${picks}`);
    await shelf("Featured by").locator('button:has-text("See all")').click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    await page.waitForSelector('.narrow-button:has-text("Filters (1)")');
    // The dashboard's own requests may still be arriving: look for the store's (a full page).
    await page.waitForFunction(() => window.__dcmmPreview.listQueries.filter((q) => q.perPage === 24).at(-1)?.featured === true);
    const asked = (await page.evaluate(() => window.__dcmmPreview.listQueries)).filter((q) => q.perPage === 24).at(-1);
    expect(asked?.featured === true && !asked.categoryId && !asked.search, `the store asked for the featured mods only: ${JSON.stringify(asked)}`);
    await page.click(".narrow-button");
    expect(await page.locator('.narrow-panel .pick:has-text("Featured by GameBanana") input').isChecked(), "the Filters panel shows the featured filter as on");
    await page.click('.toolbar button:has-text("Reset")');
    await page.waitForFunction(() => !document.querySelector(".narrow-button")?.textContent?.includes("("));
    expect(!(await page.locator('.narrow-panel .pick:has-text("Featured by GameBanana") input').isChecked()), "Reset switches the featured filter off");
    await page.click(".narrow-button");
  });

  await page.context().close();

  // ---- the crosshair before the first start, and from an older DCMM ------------------
  page = await openApp(browser, "?reticle=first", problems);
  await check("crosshair: before the game has run once, the crosshair waits for its settings", async () => {
    await nav(page, "Crosshairs");
    await page.click('button:has-text("Use in game")');
    await page.waitForSelector('.notice:has-text("has not written its settings yet")');
  });

  page = await openApp(browser, "?reticle=old&gamerunning", problems);
  await check("crosshair: one from an older DCMM is offered again, and while the game runs it waits", async () => {
    await nav(page, "Crosshairs");
    await page.waitForSelector('.notice:has-text("An older DCMM put a crosshair into autoexec.cfg")');
    await soon(async () => (await page.inputValue('input[aria-label="Gap value"]')) === "9", "that crosshair in the editor");
    await page.click('button:has-text("Use in game")');
    await page.waitForSelector('.notice:has-text("Deadlock is running. Your crosshair goes into the game when it is closed. Abrams and Haze have reticle settings of their own in the game")');
  });

  // ---- the settings search ---------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("settings: every part is within reach in a low window, and opens at its beginning", async () => {
    const size = page.viewportSize();
    await page.setViewportSize({ width: 1024, height: 640 });
    try {
      await settingsSection(page, "Mods Store");
      const seen = (part) => page.locator(`.settings-nav-item:text-is("${part}")`).evaluate((el) => {
        const box = el.getBoundingClientRect();
        return box.top >= 0 && box.bottom <= innerHeight && el.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
      });
      // The list scrolls by itself; what is open next to it stays where it is.
      const body = () => page.evaluate(() => document.querySelector(".settings-body").scrollTop);
      await page.evaluate(() => { document.querySelector(".settings-body").scrollTop = 240; });
      const left = await body();
      expect(left > 100, `the part is longer than the window (${left})`);
      await page.evaluate(() => { document.querySelector(".settings-nav").scrollTop = 9999; });
      expect(await seen("About"), "the last part can be brought into view");
      expect((await body()) === left, "without moving what is open");
      await page.click('.settings-nav-item:text-is("Privacy & Content")');
      await page.waitForSelector('.settings-body h2:text-is("Privacy & Content")');
      expect((await body()) === 0, `another part begins at its beginning (${await body()})`);
      // Opened again at a part far down the list, its entry is in view.
      await page.click('.settings-nav-item:text-is("About")');
      await nav(page, "Dashboard");
      await nav(page, "Settings");
      await page.waitForSelector('.settings-nav-item.active:text-is("About")');
      expect(await seen("About"), "the open part's entry is in view");
    } finally {
      await page.setViewportSize(size);
    }
  });

  await check("settings: the search finds every setting by its name", async () => {
    await nav(page, "Settings");
    const search = page.locator('input[aria-label="Search settings"]');
    const parts = await page.locator(".settings-nav-item").allInnerTexts();
    const missing = [];
    let settings = 0;
    for (const part of parts.map((t) => t.trim())) {
      await search.fill("");
      await page.click(`.settings-nav-item:text-is("${part}")`);
      await page.locator(`.settings-nav-item.active:text-is("${part}")`).waitFor();
      await page.waitForTimeout(150);
      const names = (await page.locator(".settings-body .field-label").allInnerTexts()).map((t) => t.trim()).filter(Boolean);
      for (const name of names) {
        settings += 1;
        await search.fill(name);
        if ((await page.locator(`.settings-nav-entry:has(.settings-nav-item:text-is("${part}")) .settings-nav-found:text-is("${name}")`).count()) !== 1) missing.push(`${part}: ${name}`);
      }
    }
    expect(settings > 45 && missing.length === 0, `not found by name (of ${settings}): ${missing.join("; ")}`);
    // The words may come in any order; a click leads to the setting.
    await search.fill("skins several");
    expect((await page.locator(".settings-nav-item").allInnerTexts()).join() === "Mods", "only the part it is in");
    await page.click('.settings-nav-found:text-is("Allow several skins per hero")');
    const field = page.locator('.field.setting-found:has-text("Allow several skins per hero")');
    await field.waitFor();
    const [box, height] = [await field.boundingBox(), page.viewportSize().height];
    expect(box.y > 0 && box.y + box.height < height, `the setting is in view: ${Math.round(box.y)} of ${height}`);
    await field.waitFor({ state: "detached" });
    // Headings are found as well.
    await search.fill("proxy");
    await page.click('.settings-nav-found:text-is("Proxy")');
    await page.locator('h3.setting-found:has-text("Proxy")').waitFor();
    await search.fill("no such setting");
    await page.locator("text=No setting matches.").waitFor();
  });
  await page.context().close();

  // ---- DCMM's own updates -------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("app update: with nothing new, the check says this is the newest version", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("Check for a new version")');
    await page.waitForSelector('.app-updates [role="status"]:has-text("is the newest version")');
    expect((await page.locator('button:has-text("Restart and install now")').count()) === 0, "nothing should be offered for installing");
    expect((await page.locator('.statusbar:has-text("installs at next start")').count()) === 0, "the status bar should stay quiet");
  });
  await page.context().close();

  page = await openApp(browser, "?appupdate", problems);
  await check("app update: a newer version is downloaded and announced for the next start", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("Check for a new version")');
    await page.waitForSelector('.app-updates [role="status"]:has-text("will be installed the next time you start DCMM")');
    await page.waitForSelector(`.app-update-notes:has-text("New in ${NEXT}")`);
    await page.waitForSelector(`.statusbar button:has-text("DCMM ${NEXT} installs at next start")`);
    await page.waitForSelector('button:has-text("Restart and install now")');
    // The bar is on every page, until it is put off.
    const bar = page.locator(".app-update-bar");
    await nav(page, "Mods Library");
    await bar.filter({ hasText: `DCMM ${NEXT} is ready. You are using ${VERSION}. Restarting takes a few seconds.` }).waitFor();
    await bar.locator('button:has-text("Restart now")').click();
    await page.waitForSelector('.toast:has-text("the desktop app would close and install now")');
    await bar.locator('button:has-text("Later")').click();
    await bar.waitFor({ state: "detached" });
    await page.waitForSelector(`.statusbar button:has-text("DCMM ${NEXT} installs at next start")`);
    await settingsSection(page, "Application");
  });

  await check("app update: with automatic updates off, a newer version is only announced", async () => {
    const auto = page.locator('.toggle[aria-label="Update DCMM automatically"]');
    expect((await auto.getAttribute("aria-checked")) === "true", "automatic updates should be on by default");
    await auto.click();
    await page.waitForFunction(
      () => document.querySelector('.toggle[aria-label="Update DCMM automatically"]')?.getAttribute("aria-checked") === "false",
    );
    await page.click('button:has-text("Check for a new version")');
    await page.waitForSelector('.app-updates [role="status"]:has-text("Switch automatic updates on")');
    expect((await page.locator('button:has-text("Restart and install now")').count()) === 0, "nothing is downloaded, so nothing can be installed");
    await page.waitForSelector(`.statusbar button:has-text("DCMM ${NEXT} is available")`);
  });
  await page.context().close();

  page = await openApp(browser, "?appupdate", problems);
  await check("app update: Stable is looked at as soon as it is chosen, and an Experimental version that was fetched is not installed", async () => {
    await settingsSection(page, "Application");
    const channel = (name) => page.locator(`[role="radiogroup"][aria-label="Update channel"] [role="radio"]:has-text("${name}")`);
    const line = page.locator('.app-updates [role="status"]');
    expect((await channel("Experimental").getAttribute("aria-checked")) === "true", "who had DCMM before keeps getting every version");
    await page.click('button:has-text("Check for a new version")');
    await page.waitForSelector('button:has-text("Restart and install now")');
    await channel("Stable").click();
    await line.filter({ hasText: `DCMM ${VERSION} is newer than the newest Stable version (${versionBefore(2)}) and stays until a newer one is Stable.` }).waitFor();
    await page.locator('.app-updates .field-hint:has-text("tried in the running game")').waitFor();
    expect((await page.locator('button:has-text("Restart and install now")').count()) === 0, "the Experimental version is not offered any more");
    expect((await page.locator('.statusbar:has-text("installs at next start")').count()) === 0, "the status bar should be quiet again");
    // Back to every version: it is fetched again.
    await channel("Experimental").click();
    await page.waitForSelector('button:has-text("Restart and install now")');
    await page.waitForSelector(`.statusbar button:has-text("DCMM ${NEXT} installs at next start")`);
  });
  await page.context().close();

  page = await openApp(browser, "?stable=none", problems);
  await check("app update: while no version is Stable, that is said", async () => {
    await settingsSection(page, "Application");
    await page.locator('[role="radiogroup"][aria-label="Update channel"] [role="radio"]:has-text("Stable")').click();
    await page.locator('.app-updates [role="status"]').filter({ hasText: "No version is Stable yet" }).waitFor();
  });
  await page.context().close();

  // ---- downloads left from the last run ---------------------------------------------
  page = await openApp(browser, "?downloads", problems);
  await check("downloads: one stopped by closing DCMM is listed paused with a note; Clear finished keeps it; Cancel ends it", async () => {
    await nav(page, "Downloads");
    const paused = page.locator(".dl-row.dl-paused").filter({ hasText: "Velvet Night Seven" });
    await paused.waitFor();
    await paused.locator(".dl-note:has-text(\"Stopped when DCMM closed\")").waitFor();
    expect((await paused.locator(".dl-paused-line").innerText()).includes("Paused at 31%"), await paused.locator(".dl-paused-line").innerText());
    await page.click('button:has-text("Clear finished")');
    await page.waitForFunction(() => !document.querySelector(".dl-row.dl-done") && !document.querySelector(".dl-row.dl-failed"));
    expect((await page.locator(".dl-row.dl-paused").count()) === 1, "Clear finished must keep a paused download");
    await paused.locator('button:has-text("Cancel")').click();
    await page.locator(".dl-row.dl-cancelled").filter({ hasText: "Velvet Night Seven" }).waitFor();
  });
  await page.context().close();

  page = await openApp(browser, "?downloads&switched", problems);
  await check("downloads: a file in parts says so and names its server; a move to another server is explained", async () => {
    await nav(page, "Downloads");
    const row = page.locator(".dl-row.dl-downloading").filter({ hasText: "Gilded Showman Lash" });
    await row.waitFor();
    const line = await row.locator(".dl-progress-line").innerText();
    expect(line.includes("4 parts from filecache39.gamebanana.com"), `the progress line says: ${line}`);
    await row.locator('.dl-note:has-text("sent nothing for 20 seconds, so the rest of part 3 comes from filecache39.gamebanana.com")').waitFor();
  });

  await check("downloads: Faster downloads is a setting, off at first; a large file started with it on comes in parts", async () => {
    await settingsSection(page, "Mods");
    const toggle = page.locator('.toggle[aria-label="Faster downloads"]');
    expect((await toggle.getAttribute("aria-checked")) === "false", "off by default");
    await page.locator('.field:has-text("Faster downloads")').locator('text=4 parts at once').waitFor();
    await toggle.click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Faster downloads"]')?.getAttribute("aria-checked") === "true");
    // The queued 31 MB update starts once the running download is done.
    await nav(page, "Downloads");
    const next = page.locator(".dl-row.dl-downloading").filter({ hasText: "Noir Detective Haze" });
    await next.waitFor({ timeout: 30_000 });
    await page.waitForFunction(() => [...document.querySelectorAll(".dl-row.dl-downloading")].some((r) => r.textContent.includes("Noir Detective Haze") && r.querySelector(".dl-progress-line")?.textContent.includes("4 parts")));
  });
  await page.context().close();

  page = await openApp(browser, "?downloads&slow", problems);
  await check("downloads: a slow download says GameBanana is sending it slowly and at what speed; a paused one says nothing", async () => {
    await nav(page, "Downloads");
    const row = page.locator(".dl-row.dl-downloading").filter({ hasText: "Gilded Showman Lash" });
    const notice = row.locator('.dl-warn:has-text("GameBanana is sending this slowly")');
    await notice.waitFor();
    await page.waitForFunction(() => /slowly \(\d+(\.\d)? KB\/s\)/.test(document.querySelector(".dl-warn")?.textContent ?? ""));
    expect((await notice.innerText()).includes("The download keeps going"), await notice.innerText());
    await row.locator('button:has-text("Pause")').click();
    await page.locator(".dl-row.dl-paused").filter({ hasText: "Gilded Showman Lash" }).waitFor();
    expect((await page.locator(".dl-warn").count()) === 0, "a paused download has no notice");
  });
  await page.context().close();

  page = await openApp(browser, "?downloads&quiet", problems);
  await check("downloads: a silent server is named, with how long it has sent nothing and what happens next", async () => {
    await nav(page, "Downloads");
    const row = page.locator(".dl-row.dl-downloading").filter({ hasText: "Gilded Showman Lash" });
    const notice = row.locator('.dl-warn:has-text("Waiting for filecache39.gamebanana.com: nothing has arrived for 9 seconds")');
    await notice.waitFor();
    expect((await notice.innerText()).includes("another GameBanana server, from the same byte"), await notice.innerText());
    expect((await row.locator('.dl-warn:has-text("sending this slowly")').count()) === 0, "silence is told, not slowness");
  });
  await page.context().close();

  // ---- what's new ------------------------------------------------------------------
  await check("what's new: every version has notes, newest first, and this version is the newest", async () => {
    expect(RELEASES.length > 0 && RELEASES[0].version === VERSION, `changelog.json should start with ${VERSION}, starts with ${RELEASES[0]?.version}`);
    const seen = new Set();
    for (const [i, r] of RELEASES.entries()) {
      expect(/^\d+\.\d+\.\d+(\.[1-9]\d*)?$/.test(r.version) && !seen.has(r.version), `version ${r.version} should be unique and look like 1.2.3 or 1.2.3.4`);
      seen.add(r.version);
      expect(/^\d{4}-\d{2}-\d{2}$/.test(r.date), `${r.version} needs a date like 2026-12-17`);
      const lines = [...r.added, ...r.changed, ...r.fixed];
      expect(lines.length > 0 && lines.every((l) => typeof l === "string" && l.trim().length > 0), `${r.version} needs at least one line`);
      if (i > 0) expect(r.version.localeCompare(RELEASES[i - 1].version, undefined, { numeric: true }) < 0, `${r.version} should come after ${RELEASES[i - 1].version}`);
    }
  });

  page = await openApp(browser, "?updated", problems);
  await check("what's new: the first start after an update shows what the new version brought", async () => {
    const dialog = page.locator('[role="dialog"]:has-text("What\'s new in DCMM")');
    await dialog.waitFor();
    await dialog.locator(`text=DCMM was updated from ${PREVIOUS} to ${VERSION}.`).waitFor();
    expect((await dialog.locator(".release").count()) === 1, "only the version that was just installed should be listed");
    const current = dialog.locator(`.release[data-version="${VERSION}"]`);
    await current.locator(".release-current:has-text(\"Your version\")").waitFor();
    const expected = RELEASES[0];
    for (const [group, lines] of [["added", expected.added], ["changed", expected.changed], ["fixed", expected.fixed]]) {
      const shown = await current.locator(`.release-${group} li`).allInnerTexts();
      expect(JSON.stringify(shown) === JSON.stringify(lines), `${group}: ${JSON.stringify(shown)}`);
    }
    expect((await page.locator('.toast:has-text("DCMM was updated")').count()) === 0, "the window says it; no toast as well");
  });

  await check("what's new: one click closes it, and it does not come back for the same version", async () => {
    await page.click('[role="dialog"] button:has-text("Got it")');
    await page.waitForSelector('[role="dialog"]', { state: "detached" });
    expect((await page.evaluate(() => localStorage.getItem("dcmm.notes-seen"))) === VERSION, "the version should be remembered as seen");
    // The next start is an ordinary one (the update is no longer "just finished").
    await page.goto(page.url().replace(/\?.*$/, ""));
    await page.waitForSelector(".app");
    await page.waitForTimeout(800);
    expect((await page.locator('[role="dialog"]:has-text("What\'s new")').count()) === 0, "nothing new since the last start");
  });

  await check("what's new: Settings > Application shows every version, and Show all versions is not needed there", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("What\'s new")');
    const dialog = page.locator('[role="dialog"]:has-text("What\'s new in DCMM")');
    await dialog.locator("text=What every version of DCMM added, changed and fixed").waitFor();
    expect((await dialog.locator(".release").count()) === RELEASES.length, `all ${RELEASES.length} versions should be listed`);
    const order = await dialog.locator(".release").evaluateAll((els) => els.map((e) => e.getAttribute("data-version")));
    expect(order[0] === VERSION && order.at(-1) === "0.1.0", `newest first: ${order[0]} ... ${order.at(-1)}`);
    expect((await dialog.locator('button:has-text("Show all versions")').count()) === 0, "everything is already shown");
    await page.keyboard.press("Escape");
    await page.waitForSelector('[role="dialog"]', { state: "detached" });
  });
  await page.context().close();

  const older = versionBefore(3);
  page = await openApp(browser, `?updated=${older}`, problems);
  await check("what's new: after skipping versions, each one since is listed, newest first; Show all versions adds the rest", async () => {
    const dialog = page.locator('[role="dialog"]:has-text("What\'s new in DCMM")');
    await dialog.locator(`text=DCMM was updated from ${older} to ${VERSION}.`).waitFor();
    const order = await dialog.locator(".release").evaluateAll((els) => els.map((e) => e.getAttribute("data-version")));
    const wanted = RELEASES.map((r) => r.version).filter((v) => v.localeCompare(older, undefined, { numeric: true }) > 0);
    expect(JSON.stringify(order) === JSON.stringify(wanted), `listed ${JSON.stringify(order)}, expected ${JSON.stringify(wanted)}`);
    await dialog.locator('button:has-text("Show all versions")').click();
    await dialog.locator('.release[data-version="0.1.0"]').waitFor();
    expect((await dialog.locator(".release").count()) === RELEASES.length, "every version after Show all versions");
    await dialog.locator('button:has-text("Got it")').click();
    await page.waitForSelector('[role="dialog"]', { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("what's new: a newer version installed by hand shows what changed since the one used before", async () => {
    // As if the version before had been the last one opened (no update just finished).
    await page.evaluate((v) => localStorage.setItem("dcmm.notes-seen", v), PREVIOUS);
    await page.reload();
    const dialog = page.locator('[role="dialog"]:has-text("What\'s new in DCMM")');
    await dialog.locator(`text=You are now on DCMM ${VERSION}; the version you used before was ${PREVIOUS}.`).waitFor();
    expect((await dialog.locator(".release").count()) === 1, "one version since then");
    await page.keyboard.press("Escape");
    await page.waitForSelector('[role="dialog"]', { state: "detached" });
    expect((await page.evaluate(() => localStorage.getItem("dcmm.notes-seen"))) === VERSION, "closing with Escape counts as seen too");
  });

  await check("what's new: what a copy from before 1.0.0.30 had seen is known by its new number", async () => {
    await page.evaluate(() => {
      localStorage.removeItem("dcmm.notes-seen");
      localStorage.setItem("dcmm.whats-new-seen", "1.28.0");
    });
    await page.reload();
    const dialog = page.locator('[role="dialog"]:has-text("What\'s new in DCMM")');
    await dialog.locator("text=the version you used before was 1.0.0.28.").waitFor();
    const order = await dialog.locator(".release").evaluateAll((els) => els.map((e) => e.getAttribute("data-version")));
    expect(order[0] === VERSION && order.at(-1) === "1.0.0.29", `since then: ${order.join(", ")}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector('[role="dialog"]', { state: "detached" });
    await page.reload();
    await page.waitForSelector(".app");
    await page.waitForTimeout(800);
    expect((await page.locator('[role="dialog"]:has-text("What\'s new")').count()) === 0, "once is enough");
  });

  await check("what's new: a copy older than the newest notes seen shows nothing and keeps the newer mark", async () => {
    await page.evaluate((v) => localStorage.setItem("dcmm.notes-seen", v), NEXT);
    await page.reload();
    await page.waitForSelector(".app");
    await page.waitForTimeout(800);
    expect((await page.locator('[role="dialog"]:has-text("What\'s new")').count()) === 0, "nothing should open");
    expect((await page.evaluate(() => localStorage.getItem("dcmm.notes-seen"))) === NEXT, "the newer version stays remembered");
  });
  await page.context().close();
  page = await openApp(browser, "", problems, undefined, { locale: "fa-IR" });
  await check("dates: English like the rest of DCMM, also on a PC with another language and calendar", async () => {
    await page.evaluate((v) => localStorage.setItem("dcmm.notes-seen", v), PREVIOUS);
    await page.reload();
    const day = await page.locator('[role="dialog"] .release-date').first().innerText();
    expect(/^[A-Z][a-z]+ \d{1,2}, 20\d\d$/.test(day), day);
    await page.keyboard.press("Escape");
    for (const label of ["Mods Library", "Downloads", "Stats"]) {
      await nav(page, label);
      const foreign = (await page.locator("main").first().innerText()).match(/[\u0600-\u06FF]+/);
      expect(!foreign, `${label}: ${foreign}`);
    }
  });
  await page.context().close();
  const nameless = () => Object.defineProperty(navigator, "language", { get: () => "c" });
  page = await openApp(browser, "", problems, undefined, { before: nameless });
  await check("dates: a PC whose language is none has them as well (Linux without one calls it \"c\")", async () => {
    await page.evaluate((v) => localStorage.setItem("dcmm.notes-seen", v), PREVIOUS);
    await page.reload();
    const day = await page.locator('[role="dialog"] .release-date').first().innerText();
    expect(/^[A-Z][a-z]+ \d{1,2}, 20\d\d$/.test(day), day);
  });
  await page.context().close();

  // ---- a contrast theme of Windows --------------------------------------------
  page = await openApp(browser, "", problems, undefined, { forcedColors: "active" });
  await check("contrast theme: what is chosen, and whether a switch is on, can be seen", async () => {
    await nav(page, "Settings");
    const look = (e) => [getComputedStyle(e).backgroundColor, getComputedStyle(e).color];
    const [open, openText] = await page.locator('.nav-item:has-text("Settings")').evaluate(look);
    const [closed] = await page.locator('.nav-item:has-text("Mods Library")').evaluate(look);
    expect(open !== closed && open !== openText, `the page that is open: ${openText} on ${open}, another one is on ${closed}`);
    const [on, off] = [page.locator(".toggle.on").first(), page.locator(".toggle:not(.on)").first()];
    const parts = async (toggle) => [(await toggle.evaluate(look))[0], (await toggle.locator(".toggle-knob").evaluate(look))[0]];
    const [[isOn, knobOn], [isOff, knobOff]] = [await parts(on), await parts(off)];
    expect(isOn !== isOff && isOn !== knobOn && isOff !== knobOff, `on: ${knobOn} on ${isOn}, off: ${knobOff} on ${isOff}`);
    await settingsSection(page, "Themes");
    const colors = await page.locator(".theme-mini").evaluateAll((all) => new Set(all.map((e) => getComputedStyle(e).backgroundColor)).size);
    expect(colors > 5, `the themes show ${colors} color(s)`);
  });
  await page.context().close();

  // ---- notes on a mod ---------------------------------------------------------
  // The disk is slow here, so each time the window is opened again while they are still being saved.
  page = await openApp(browser, "?slowsave", problems);
  await check("a mod's notes are kept, however its window is closed", async () => {
    await nav(page, "Mods Library");
    const notes = page.locator('[role="dialog"] textarea[placeholder^="Anything you want"]');
    const open = async () => {
      await page.locator(".mod-card").first().click();
      await notes.waitFor();
    };
    const ways = {
      Escape: () => page.keyboard.press("Escape"),
      "a click beside it": () => page.mouse.click(8, 400),
      "its button": () => page.locator('[role="dialog"] button[aria-label="Close"]').click(),
    };
    for (const [way, close] of Object.entries(ways)) {
      await open();
      await notes.fill("");
      await notes.pressSequentially(`closed with ${way}`);
      await close();
      await notes.waitFor({ state: "detached" });
      await open();
      // At once, and still there when they are saved.
      for (const wait of [0, 1000]) {
        await page.waitForTimeout(wait);
        const there = await notes.inputValue();
        expect(there === `closed with ${way}`, `${wait} ms after ${way} the notes are "${there}"`);
      }
      await close();
      await notes.waitFor({ state: "detached" });
    }
  });
  await page.context().close();

  // ---- started as administrator -----------------------------------------------
  page = await openApp(browser, "?administrator", problems);
  await check("started as administrator: DCMM says once what that means", async () => {
    const said = page.locator('.toast:has-text("started as administrator")');
    await said.waitFor();
    await said.locator('button:has-text("OK")').click();
    await said.waitFor({ state: "detached" });
    await page.reload();
    await page.waitForSelector(".app");
    await page.waitForTimeout(700);
    expect((await said.count()) === 0, "it is said again at the next start");
  });
  await page.context().close();

  // ---- a window that cannot be drawn ------------------------------------------
  {
    const context = await browser.newContext({ viewport: { width: 1280, height: 760 } });
    await context.addInitScript(() => {
      window.__asked = [];
      window.__TAURI_INTERNALS__ = {
        invoke: async (command, given) => {
          window.__asked.push({ command, given });
          return command === "report_problem" ? { path: "C:\\Downloads\\dcmm-report.zip", short: { link: "https://github.com/ZHUM-REPO/dcmm/issues/new?title=x" } } : undefined;
        },
      };
      CSSStyleDeclaration.prototype.setProperty = () => {
        throw new Error("broken on purpose");
      };
    });
    const broken = await context.newPage();
    await broken.goto(`${base}/`);
    await check("start: a window that cannot be drawn says so, tells the log, and can be closed", async () => {
      const box = broken.locator(".undrawn");
      await box.waitFor();
      expect((await box.innerText()).includes("Error: broken on purpose"), await box.innerText());
      const colors = await box.evaluate((e) => [getComputedStyle(e).color, getComputedStyle(e).backgroundColor].join(" on "));
      expect(colors === "rgb(236, 236, 244) on rgb(20, 20, 28)", `it needs colors of its own: ${colors}`);
      await box.locator('button:has-text("Report it")').click();
      await box.locator('p:has-text("dcmm-report.zip")').waitFor();
      await box.locator('button:has-text("Close DCMM")').click();
      const asked = await broken.evaluate(() => window.__asked);
      const said = asked.find((a) => a.command === "ui_broken" && a.given.why.startsWith("Error: broken on purpose"));
      expect(said, `nothing in the log: ${JSON.stringify(asked).slice(0, 300)}`);
      const about = asked.find((a) => a.command === "report_problem")?.given.problem.error;
      expect(about?.message.endsWith("broken on purpose") && about.detail.includes("setProperty"), `the report is about ${JSON.stringify(about)}`);
      for (const command of ["show_bundle", "open_external", "plugin:window|close"]) expect(asked.some((a) => a.command === command), `${command} was not asked for`);
    });
    await context.close();
  }

  // ---- mods that arrive while Deadlock is running ------------------------------
  page = await openApp(browser, "?gamerunning", problems);
  await check("game running: a mod downloaded now is added switched off, with a note instead of a warning", async () => {
    await nav(page, "Mods Store");
    const name = await installPlainFile(page);
    await page.waitForSelector(`.toast:has-text("switched off because Deadlock is running")`, { timeout: 45_000 });
    expect((await page.locator(`.toast:has-text('Installed "${name}"')`).count()) === 0, "the usual Installed message should give way to the note");
    expect((await page.locator(".toast-warning, .toast-error").count()) === 0, "nothing here is a warning or an error");
    await nav(page, "Downloads");
    const row = page.locator(".dl-row.dl-done").filter({ hasText: name });
    await row.waitFor();
    expect((await row.locator('.dl-note:has-text("It is switched on when you close the game")').count()) === 1, "the download should say why the mod is off");
    await toLibraryList(page);
    const installed = page.locator(".mod-row").filter({ hasText: name });
    await installed.waitFor();
    expect((await installed.getAttribute("class")).includes("off"), "the new mod should be switched off");
    expect((await installed.locator('.badge:has-text("Waits for the game to close")').count()) === 1, "a held mod says what it waits for");
    // It is a normal mod otherwise: switching it on is one click, and then
    // it no longer waits for anything.
    await installed.locator(".toggle").click();
    // A skin for a hero that has one switched on already asks first (0.32.0).
    const question = page.locator('.modal:has-text("skins for")');
    if (await question.waitFor({ timeout: 1500 }).then(() => true, () => false)) {
      await question.locator('button:has-text("Use both"), button:has-text("Use all of them")').click();
    }
    await page.waitForFunction(
      (n) => {
        const found = [...document.querySelectorAll(".mod-row")].find((r) => r.textContent.includes(n));
        return found && !found.classList.contains("off") && !found.textContent.includes("Waits for the game to close");
      },
      name,
    );
  });

  await check("game running: a held mod is switched on by itself when Deadlock closes", async () => {
    // A mod added from a file is held like a downloaded one.
    await nav(page, "Mods Library");
    const name = "My Local Skin";
    await page.click('button:has-text("Add mod files")');
    await page.waitForSelector(`.toast:has-text("It is switched on when you close the game")`);
    await toLibraryList(page);
    const row = page.locator(".mod-row").filter({ hasText: name });
    await row.waitFor();
    expect((await row.getAttribute("class")).includes("off"), "held: switched off while the game runs");
    // The game closes: a moment later the mod is on, and DCMM says so.
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector(`.toast:has-text('Deadlock is closed: "${name}" is switched on now.')`);
    await page.waitForFunction(
      (n) => {
        const found = [...document.querySelectorAll(".mod-row")].find((r) => r.textContent.includes(n));
        return found && !found.classList.contains("off") && !found.textContent.includes("Waits for the game to close");
      },
      name,
    );
    // The setting for it sits under the one that holds mods back.
    await settingsSection(page, "Mods");
    const release = page.locator('.toggle[aria-label="Switch held mods on when Deadlock closes"]');
    expect((await release.getAttribute("aria-checked")) === "true", "switching held mods on is on by default");
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
  });

  await check("game running: an update waits, can be seen waiting, and installs once the game is closed", async () => {
    await toLibraryList(page);
    await page.click('button:has-text("Check for updates")');
    await page.waitForSelector('button:has-text("Update all")');
    await updateAllFromDialog(page);
    await page.waitForSelector('.toast:has-text("will be installed when you close Deadlock")', { timeout: 45_000 });
    await nav(page, "Downloads");
    const waiting = page.locator(".dl-row.dl-waiting");
    await waiting.waitFor();
    expect((await waiting.locator('.dl-note:has-text("Waiting for Deadlock to close")').count()) === 1, "the row should say what it waits for");
    expect((await waiting.locator('button:has-text("Cancel")').count()) === 1, "a waiting update can be cancelled");
    expect((await page.locator('.page-head:has-text("1 active")').count()) === 1, "a waiting update counts as active");
    // Still waiting a moment later: nothing was installed behind the game's back.
    await page.waitForTimeout(1200);
    expect((await page.locator(".dl-row.dl-waiting").count()) === 1, "the update should keep waiting while the game runs");
    await toLibraryList(page);
    expect((await page.locator('button:has-text("Update all")').count()) === 1, "the mod is not updated yet");
    // The game is closed.
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector('button:has-text("Update all")', { state: "detached", timeout: 15_000 });
    await nav(page, "Downloads");
    await page.waitForSelector(".dl-row.dl-waiting", { state: "detached" });
    expect((await page.locator(".dl-row.dl-done .dl-note").count()) === 1, "only the mod that was held carries a note");
  });

  await check("game running: with the setting off, a download is installed switched on as before", async () => {
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
    await settingsSection(page, "Mods");
    const hold = page.locator('.toggle[aria-label="Keep new mods out of a running game"]');
    expect((await hold.getAttribute("aria-checked")) === "true", "holding mods should be on by default");
    await hold.click();
    await page.waitForFunction(
      () => document.querySelector('.toggle[aria-label="Keep new mods out of a running game"]')?.getAttribute("aria-checked") === "false",
    );
    await nav(page, "Mods Store");
    const name = await installPlainFile(page);
    await page.waitForSelector(`.toast:has-text('Installed "${name}"')`, { timeout: 45_000 });
    await toLibraryList(page);
    const installed = page.locator(".mod-row").filter({ hasText: name });
    await installed.waitFor();
    expect(!(await installed.getAttribute("class")).includes("off"), "with the setting off the mod is switched on");
  });
  await page.context().close();

  // ---- giving a local mod its GameBanana page ------------------------------------
  page = await openApp(browser, "", problems);
  const openLocalMod = async () => {
    await toLibraryList(page);
    await page.click('.segmented button:has-text("Local")');
    await page.locator(".mod-row .row-open").first().click();
    await page.waitForSelector(".installed-head");
  };

  await check("link: a local mod is found by words from its file name and confirmed by comparing", async () => {
    await toLibraryList(page);
    await page.waitForSelector('.segmented button:has-text("Local (1)")');
    await openLocalMod();
    expect((await page.locator('.source-line:has-text("Local file: C:")').count()) === 1, "a local mod names its file");
    await page.click('.modal button:has-text("Find on GameBanana")');
    // The search ran by itself with words from "hit_sounds.vpk".
    await page.waitForSelector(".link-list .link-row");
    const words = await page.locator(".link-search input").inputValue();
    expect(words === "hit sounds", `searched for "${words}"`);
    expect((await page.locator(".installed-head").count()) === 0, "the finder takes the place of the mod's dialog");
    const first = page.locator(".link-row").first();
    const pageName = (await first.locator(".row-name").innerText()).trim();
    await first.locator('button:has-text("Compare")').click();
    await page.waitForSelector(".link-running");
    // Only one comparison at a time.
    expect(await page.locator(".link-row").nth(1).locator('button:has-text("Compare")').isDisabled(), "other pages wait while one is compared");
    await first.locator('.notice:has-text("Match.")').waitFor({ timeout: 15_000 });
    expect((await first.locator('button.btn-primary:has-text("Link")').count()) === 1, "after a match, Link is the main button");
    await first.locator('button:has-text("Link")').click();
    // A match needs no second question.
    await page.waitForSelector(`.toast:has-text('Linked to "${pageName}"')`);
    await page.waitForSelector(".installed-head");
    await page.waitForFunction((n) => document.querySelector(".modal-head h2")?.textContent === n, pageName);
    expect((await page.locator('.source-line:has-text("Local file hit_sounds.vpk, identical to")').count()) === 1, "the mod says what it was matched with");
    expect((await page.locator('.modal .badge:has-text("Update available")').count()) === 0, "an identical, newest file needs no update");
    expect((await page.locator('.modal button:has-text("GameBanana page")').count()) === 1, "the page can be opened from the mod now");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // No local mod is left to find.
    await page.waitForSelector('.segmented button:has-text("Local (0)")');
    await page.click('.segmented button:has-text("All")');
    await page.waitForSelector(`.mod-row:has-text("${pageName}")`);
  });

  await check("link: a page that does not match asks first, Escape closes only that question, and a link can be undone", async () => {
    await page.locator(".mod-row").filter({ hasText: "Vinyl Hit Sounds" }).first().locator(".row-open").click();
    await page.waitForSelector(".installed-head");
    await page.click('.modal button:has-text("Change")');
    await page.waitForSelector(".link-list .link-row");
    // In the preview data the third page replaces the same files with other contents.
    const other = page.locator(".link-row").nth(2);
    const otherName = (await other.locator(".row-name").innerText()).trim();
    await other.locator('button:has-text("Compare")').click();
    await other.locator('.notice:has-text("Not a match.")').waitFor({ timeout: 15_000 });
    expect((await other.locator('button.btn-primary:has-text("Link")').count()) === 0, "without a match, Link is not the main button");
    await other.locator('button:has-text("Link")').click();
    await page.waitForSelector('.modal h2:has-text("Link although the files do not match?")');
    await page.keyboard.press("Escape");
    await page.waitForSelector('.modal h2:has-text("Link although")', { state: "detached" });
    expect((await page.locator(".link-list").count()) === 1, "Escape should close only the question, not the finder behind it");
    await other.locator('button:has-text("Link")').click();
    await page.click('.modal button:has-text("Link anyway")');
    await page.waitForSelector(".installed-head");
    await page.waitForFunction((n) => document.querySelector(".modal-head h2")?.textContent === n, otherName);
    expect((await page.locator('.notice-warning:has-text("found no matching files")').count()) === 1, "an unconfirmed link is marked as such");
    expect((await page.locator('.modal .badge:has-text("Update available")').count()) === 1, "the page's newest file is offered");
    // Undo it.
    await page.click('.modal button:has-text("Unlink")');
    await page.waitForSelector('.modal h2:has-text("Remove the link to GameBanana?")');
    await page.click('.modal-sm button:has-text("Unlink")');
    await page.waitForFunction(() => document.querySelector(".modal-head h2")?.textContent === "hit_sounds");
    expect((await page.locator('.source-line:has-text("Local file: C:")').count()) === 1, "it is a plain local file again");
    expect((await page.locator('.modal button:has-text("Find on GameBanana")').count()) === 1, "and can be looked for again");
    expect((await page.locator('.modal .badge:has-text("Update available")').count()) === 0, "no update is offered for an unlinked mod");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("link: a pasted GameBanana address shows that page, a comparison can be cancelled, linking without one asks", async () => {
    await page.locator(".mod-row").filter({ hasText: "hit_sounds" }).first().locator(".row-open").click();
    await page.waitForSelector(".installed-head");
    await page.click('.modal button:has-text("Find on GameBanana")');
    await page.waitForSelector(".link-list .link-row");
    const field = page.locator(".link-search input");
    await field.fill("https://gamebanana.com/mods/5010?tab=files");
    await field.press("Enter");
    await page.waitForSelector('.link-results-head:has-text("The page at that address")');
    expect((await page.locator(".link-row").count()) === 1, "an address names exactly one page");
    const row = page.locator(".link-row").first();
    await row.locator('button:has-text("Compare")').click();
    await page.waitForSelector(".link-running");
    await page.click('.link-running button:has-text("Cancel")');
    await page.waitForSelector(".link-running", { state: "detached" });
    expect((await row.locator(".notice").count()) === 0, "a cancelled comparison says nothing about the page");
    expect(!(await row.locator('button:has-text("Compare")').isDisabled()), "it can be started again");
    // Linking a page that was never compared is possible, after a question.
    await row.locator('button:has-text("Link")').click();
    await page.waitForSelector('.modal h2:has-text("Link without comparing?")');
    await page.click('.modal-sm button:has-text("Cancel")');
    await page.waitForSelector('.modal h2:has-text("Link without comparing?")', { state: "detached" });
    // Words that find nothing say so and suggest what to try.
    await field.fill("zzzz nothing like this");
    await field.press("Enter");
    await page.waitForSelector('.notice:has-text("Nothing found.")');
    // Closing gives the mod's own dialog back, unchanged.
    await page.click('.modal-foot button:has-text("Close")');
    await page.waitForSelector(".installed-head");
    expect((await page.locator('.source-line:has-text("Local file: C:")').count()) === 1, "nothing was linked");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  // ---- the Mods Store keeps its filters, and they work together -------------------
  page = await openApp(browser, "", problems);
  const storeSearch = () => page.locator('input[aria-label="Search GameBanana"]');
  const storeSort = () => page.locator('select[aria-label="Sort order"]');
  const storeCategory = () => page.locator('select[aria-label="Category"]');
  /** One {name, by, likes} per card of the store, or null while a list loads. */
  const readCards = () =>
    page.evaluate(() => {
      if (document.querySelector(".mod-grid.loading") || document.querySelector(".page-inner .spinner")) return null;
      return [...document.querySelectorAll(".mod-grid .mod-card")].map((card) => ({
        name: card.querySelector(".mod-name")?.textContent?.trim() ?? "",
        by: card.querySelector(".mod-by")?.textContent?.trim() ?? "",
        likes: Number(card.querySelector('.mod-stats span[title="Likes"]')?.textContent?.trim()),
        tag: card.querySelector(".mod-card-tag")?.textContent?.trim() ?? null,
        updated: Number(card.querySelector(".mod-date")?.getAttribute("data-time")),
        added: Number(card.querySelector(".mod-date")?.getAttribute("data-added")),
      }));
    });
  /** Waits until the store shows a loaded list that `test` accepts. */
  // A click changes the list only a moment later (a search waits 350 ms
  // before it asks). Reading the list at once finds the old one, and a test
  // as weak as "24 cards" then passes on it; on a slow machine that happened
  // (CI, 0.15.0 commit). So every look at the list first lets that moment
  // pass and then waits until no request for the list is on its way.
  const storeSettled = async () => {
    await page.waitForTimeout(600);
    await page.waitForFunction(() => !document.querySelector(".mod-grid.loading") && !document.querySelector(".page-inner .spinner-box"), null, { timeout: 8000 }).catch(() => {});
  };
  const storeShows = async (what, test) => {
    await storeSettled();
    const deadline = Date.now() + 8000;
    for (;;) {
      const cards = await readCards();
      if (cards && test(cards)) return cards;
      if (Date.now() > deadline) {
        const seen = cards ? cards.slice(0, 5).map((c) => `${c.name} (${c.likes})`).join("; ") : "still loading";
        throw new Error(`the store never showed ${what}; it shows: ${seen}`);
      }
      await page.waitForTimeout(100);
    }
  };
  const byLikes = (cards) => cards.every((c, i) => i === 0 || cards[i - 1].likes >= c.likes);
  const named = (cards, pattern) => cards.every((c) => pattern.test(c.name));

  await check("store: Most liked orders a name search, and a category narrows it further", async () => {
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .mod-card");
    await storeSort().selectOption("likes");
    await storeShows("the most liked mods first", (cards) => cards.length === 24 && byLikes(cards) && cards[0].likes > cards[23].likes);
    // A search used to switch the order and the category off.
    await storeSearch().fill("en");
    await storeShows('names with "en", most liked first', (cards) => cards.length === 24 && named(cards, /en/i) && byLikes(cards));
    await storeCategory().selectOption("4"); // Skins
    await page.locator('select[aria-label="Skins sub-category"]').selectOption("103"); // Haze
    await storeShows('Haze skins with "en"', (cards) => cards.length > 0 && named(cards, /en/i) && named(cards, / Haze$/) && byLikes(cards));
    expect((await page.locator(".notice").count()) === 0, "a name search needs no notice");
  });

  await check("store: the filters are still there after leaving the store", async () => {
    await page.locator('select[aria-label="Skins sub-category"]').selectOption("");
    const first = await storeShows('skins with "en"', (cards) => cards.length === 24 && named(cards, /en/i) && byLikes(cards));
    await page.click('.pager button:has-text("Next")');
    await page.waitForSelector('.pager:has-text("Page 2 of")');
    const second = await storeShows("the second page", (cards) => cards.length > 0 && cards[0].name !== first[0].name && named(cards, /en/i) && byLikes(cards));
    expect(second[0].likes <= first[23].likes, "the second page continues below the first");
    const before = second.map((c) => c.name);
    await nav(page, "Mods Library");
    await page.waitForSelector('h1:has-text("Mods Library")');
    await nav(page, "Mods Store");
    await page.waitForSelector('.pager:has-text("Page 2 of")');
    expect((await storeSearch().inputValue()) === "en", "the search text is kept");
    expect((await storeSort().inputValue()) === "likes", "the sort order is kept");
    expect((await storeCategory().inputValue()) === "4", "the category is kept");
    const after = (await storeShows("the second page again", (cards) => cards.length === before.length)).map((c) => c.name);
    expect(JSON.stringify(after) === JSON.stringify(before), "the same page of results is shown again");
  });

  await check("store: section, order and category survive a restart; Reset brings the defaults back", async () => {
    await page.click('.tabs button:has-text("Sounds")');
    await page.waitForFunction(() => document.querySelector('.tabs button[aria-selected="true"]')?.textContent?.includes("Sounds"));
    await page.click('.tabs button:has-text("Mods")');
    await storeSort().selectOption("views");
    await storeCategory().selectOption("4");
    await page.reload();
    await page.waitForSelector(".app");
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .mod-card");
    expect((await storeSort().inputValue()) === "views", "the sort order is remembered");
    expect((await storeCategory().inputValue()) === "4", "the category is remembered");
    expect((await storeSearch().inputValue()) === "", "the search text is not kept across a restart");
    expect((await page.locator('.pager:has-text("Page 1 of")').count()) === 1, "a restart begins at the first page");
    await page.click('.toolbar button:has-text("Reset")');
    await page.waitForSelector('.toolbar button:has-text("Reset")', { state: "detached" });
    expect((await storeSort().inputValue()) === "default", "Reset returns to the usual order");
    expect((await storeCategory().inputValue()) === "", "Reset returns to all categories");
  });

  await check("store: Reset asks for the default list only, not once more for the old search", async () => {
    await storeSearch().fill("en");
    await storeCategory().selectOption("4");
    await storeShows('skins with "en"', (cards) => cards.length === 24 && named(cards, /en/i));
    const asked = await page.evaluate(() => window.__dcmmPreview.listQueries.length);
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the full first page", (cards) => cards.length === 24 && !named(cards, /en/i));
    await page.waitForTimeout(700); // longer than the pause typing waits for
    const since = await page.evaluate((from) => window.__dcmmPreview.listQueries.slice(from), asked);
    expect(since.length === 1, `Reset should ask once, it asked ${since.length} times: ${JSON.stringify(since)}`);
    expect(since[0].search === null && since[0].categoryId === null && since[0].sort === "default", `Reset asked for ${JSON.stringify(since[0])}`);
  });

  await check("store: when no name contains the text, full-text results stand in and say so", async () => {
    await storeSort().selectOption("likes");
    await storeSearch().fill("nightowl"); // an author, in no mod's name
    await page.waitForSelector('.notice:has-text("full-text results")');
    await storeShows("mods by nightowl", (cards) => cards.length > 5 && cards.every((c) => c.by === "By nightowl"));
    // Inside a category the name search stays strict and offers a way out.
    await storeSearch().fill("loading"); // "Art Deco Loading Screen" is not a skin
    await storeShows('names with "loading"', (cards) => cards.length > 0 && named(cards, /loading/i));
    expect((await page.locator('.notice:has-text("full-text results")').count()) === 0, "a name that exists needs no full-text results");
    await storeCategory().selectOption("4");
    await page.waitForSelector('.empty:has-text("No mod name in this category contains")');
    await page.click('.empty button:has-text("Search all categories")');
    await storeShows('names with "loading" again', (cards) => cards.length > 0 && named(cards, /loading/i));
    expect((await storeCategory().inputValue()) === "", "the category was cleared");
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the full first page", (cards) => cards.length === 24);
  });

  await check("favorites: the bookmark saves a mod, and the store can show only favorites", async () => {
    await storeShows("the full first page", (cards) => cards.length === 24);
    const all = await readCards();
    const picks = [all[0].name, all[3].name];
    for (const index of [0, 3]) {
      const card = page.locator(".mod-grid .mod-card").nth(index);
      await card.locator(".fav-button").click();
      expect((await card.locator(".fav-button").getAttribute("aria-pressed")) === "true", `"${all[index].name}" should be marked as a favorite`);
    }
    await page.waitForSelector('.toolbar button.favorites-filter:has-text("Favorites (2)")');
    await page.waitForFunction(() => window.__dcmmPreview.stored("favorites")?.length === 2); // both are saved
    // Only the favorites, most recently saved first; the store's search applies to them.
    await page.click(".toolbar button.favorites-filter");
    const shown = await storeShows("the two favorites", (cards) => cards.length === 2);
    expect(shown[0].name === picks[1] && shown[1].name === picks[0], `favorites shown: ${shown.map((c) => c.name).join(", ")}`);
    await page.waitForSelector('.pager:has-text("2 results")');
    await storeSearch().fill(picks[0].split(" ")[1]);
    await storeShows("the favorite that matches the search", (cards) => cards.length === 1 && cards[0].name === picks[0]);
    await storeSearch().fill("");
    await storeShows("both favorites again", (cards) => cards.length === 2);
    // The filter is still on after leaving the store.
    await nav(page, "Mods Library");
    await nav(page, "Mods Store");
    await storeShows("both favorites after coming back", (cards) => cards.length === 2);
    // Taking the bookmark off removes the mod from this view.
    await page.locator(".mod-grid .mod-card").first().locator(".fav-button").click();
    await storeShows("one favorite", (cards) => cards.length === 1 && cards[0].name === picks[0]);
    await page.waitForSelector('.toolbar button.favorites-filter:has-text("Favorites (1)")');
    // The mod's page has the same switch.
    await page.locator(".mod-grid .mod-card .mod-card-open").first().click(EDGE);
    await page.waitForSelector('.modal button:has-text("In favorites")');
    await page.click('.modal button:has-text("In favorites")');
    await page.waitForSelector('.modal button:has-text("Add to favorites")');
    await page.keyboard.press("Escape");
    await page.waitForSelector('.empty:has-text("No favorites yet")');
    await page.waitForFunction(() => window.__dcmmPreview.stored("favorites")?.length === 0); // the saved list is empty again
    await page.click('.empty button:has-text("Show the whole store")');
    await storeShows("the full first page", (cards) => cards.length === 24);
    expect((await page.locator('.toolbar button:has-text("Reset")').count()) === 0, "nothing is filtered any more");
  });

  await check("store: works in progress have their own tab, show their state, and say when there is no file", async () => {
    await page.click('.tabs button:has-text("Works in progress")');
    const wips = await storeShows("the works in progress", (cards) => cards.length === 14 && named(cards, /\(WIP\)$/));
    const flags = await page.locator(".mod-grid .mod-card .mod-card-flags").allInnerTexts();
    expect(flags.every((f) => /In Development · \d+%|On Hold · \d+%|Completed/.test(f)), `every card says how far along it is: ${flags.slice(0, 3).join(" / ")}`);
    expect((await page.locator('select[aria-label="Category"] option').allInnerTexts()).join("|").includes("Audio"), "the categories are those of works in progress");
    // Most have nothing to download yet, and the page says so.
    await page.locator(".mod-grid .mod-card").filter({ hasText: wips[1].name }).locator(".mod-card-open").click(EDGE);
    await page.waitForSelector('.modal:has-text("has no file to download yet")');
    expect((await page.locator(".modal .file-row").count()) === 0, "no file is offered");
    await page.keyboard.press("Escape");
    // One with a test build can be installed like a mod.
    await page.locator(".mod-grid .mod-card").filter({ hasText: wips[0].name }).locator(".mod-card-open").click(EDGE);
    await page.waitForSelector(".modal .file-row button.btn-primary");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // The tab is remembered like the other filters.
    await nav(page, "Mods Library");
    await nav(page, "Mods Store");
    await storeShows("the works in progress again", (cards) => cards.length === 14 && named(cards, /\(WIP\)$/));
  });

  await check("store: the Maps tab is switched on in Settings and lists only custom maps", async () => {
    expect((await page.locator('.tabs button:has-text("Maps")').count()) === 0, "there is no Maps tab unless it is switched on");
    await nav(page, "Settings");
    await page.locator('input[aria-label="Search settings"]').fill("maps");
    await page.click('.settings-nav-item:has-text("Mods Store")');
    await page.click('.toggle[aria-label="Maps tab in the Mods Store"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Maps tab in the Mods Store"]')?.getAttribute("aria-checked") === "true");
    await nav(page, "Mods Store");
    await page.click('.tabs button:has-text("Maps")');
    await storeShows("only maps", (cards) => cards.length > 0 && named(cards, /^Rooftop Practice Map/));
    expect((await page.locator('select[aria-label="Category"]').count()) === 0, "the Maps tab has no category to choose");
    expect((await page.locator('.toolbar button:has-text("Reset")').count()) === 0, "being on the Maps tab is not a filter to reset");
    // Search and order work inside it.
    await storeSort().selectOption("likes");
    await storeShows("maps by likes", (cards) => cards.length > 1 && named(cards, /^Rooftop Practice Map/) && byLikes(cards));
    await page.click('.toolbar button:has-text("Reset")');
    // Switched off again, the tab is gone and the store shows mods.
    await nav(page, "Settings");
    await page.click('.toggle[aria-label="Maps tab in the Mods Store"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Maps tab in the Mods Store"]')?.getAttribute("aria-checked") === "false");
    await nav(page, "Mods Store");
    await storeShows("the full first page of mods", (cards) => cards.length === 24);
    expect((await page.locator('.tabs button:has-text("Maps")').count()) === 0, "the Maps tab is gone");
    expect((await page.locator('.tabs button[aria-selected="true"]').innerText()).trim() === "Mods", "the Mods tab is selected");
  });

  await check("store: the list can also be ordered by name, age and comments", async () => {
    await storeSort().selectOption("name");
    const az = await storeShows("names from A", (cards) => cards.length === 24 && cards.every((c, i) => i === 0 || cards[i - 1].name.localeCompare(c.name) <= 0));
    await storeSort().selectOption("nameReverse");
    await storeShows("names from Z", (cards) => cards.length === 24 && cards[0].name !== az[0].name && cards.every((c, i) => i === 0 || cards[i - 1].name.localeCompare(c.name) >= 0));
    await storeSort().selectOption("oldest");
    await storeShows("the oldest first", (cards) => cards.length === 24 && cards.every((c, i) => i === 0 || cards[i - 1].added <= c.added));
    // Ordered by comments, the cards show how many each has.
    expect((await page.locator('.mod-card .mod-stats span[title="Comments"]').count()) === 0, "comments are not shown in other orders");
    await storeSort().selectOption("comments");
    await page.waitForFunction(() => {
      const counts = [...document.querySelectorAll('.mod-grid:not(.loading) .mod-card .mod-stats span[title="Comments"]')].map((s) => Number(s.textContent.trim()));
      return counts.length === 24 && counts[0] > counts[23] && counts.every((c, i) => i === 0 || counts[i - 1] >= c);
    });
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("store: list view, a default order from Settings, and continuous scrolling in place of pages", async () => {
    // List view: one mod per line, and still so after leaving the store.
    await page.click('.toolbar .view-toggle button[aria-label="List view"]');
    await page.waitForSelector(".mod-grid.as-list .mod-card");
    const lines = await page.locator(".mod-grid.as-list .mod-card").evaluateAll((cards) =>
      cards.slice(0, 3).map((c) => {
        const r = c.getBoundingClientRect();
        return { x: r.x, y: r.y, w: r.width, h: r.height };
      }),
    );
    expect(lines[0].x === lines[1].x && lines[1].y > lines[0].y && lines[0].w > lines[0].h * 4, `one mod per line: ${JSON.stringify(lines)}`);
    expect(lines.every((l) => l.h === lines[0].h) && lines[0].h < 90, `every line is equally tall: ${lines.map((l) => l.h).join(", ")}`);
    expect(/ · \S/.test(await page.locator(".mod-grid.as-list .mod-card .mod-meta").first().innerText()), "the line names the category beside the author");
    await nav(page, "Mods Library");
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid.as-list .mod-card");

    // A default order: the store shows it at once, and Reset goes back to it.
    await settingsSection(page, "Mods Store");
    await page.selectOption('select[aria-label="Default order"]', "likes");
    await page.click('.toggle[aria-label="Continuous scrolling in the Mods Store"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Continuous scrolling in the Mods Store"]')?.getAttribute("aria-checked") === "true");
    await nav(page, "Mods Store");
    await storeShows("the most liked first, as the default order says", (cards) => cards.length === 24 && byLikes(cards) && cards[0].likes > cards[23].likes);
    expect((await storeSort().inputValue()) === "likes", "the store's order is the default order");
    expect((await page.locator('.toolbar button:has-text("Reset")').count()) === 0, "the default order is not something to reset");
    await storeSort().selectOption("newest");
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the default order again after Reset", (cards) => cards.length === 24 && byLikes(cards));
    expect((await storeSort().inputValue()) === "likes", "Reset goes back to the default order");

    // Continuous scrolling: no page buttons; the end of the list brings the next mods.
    await page.waitForSelector('.pager:has-text("24 of 150 results shown")');
    expect((await page.locator('.pager button:has-text("Next")').count()) === 0, "there are no page buttons");
    await page.locator(".mod-grid .mod-card").last().scrollIntoViewIfNeeded();
    await storeShows("the next mods below the first ones", (cards) => cards.length >= 48 && byLikes(cards));
    // Nothing is listed twice where the pages meet.
    const keys = await page.locator(".mod-grid .mod-card .mod-name").evaluateAll((names) => names.map((n) => `${n.textContent}|${n.closest(".mod-card").querySelector(".mod-date").getAttribute("data-added")}`));
    expect(new Set(keys).size === keys.length, "no mod is listed twice");
    const asked = (await page.evaluate(() => window.__dcmmPreview.listQueries)).filter((q) => q.sort === "likes").map((q) => q.page);
    expect(asked.includes(2), `page 2 was asked for by scrolling: ${asked.join(", ")}`);

    // Back to how it was for the checks that follow.
    await page.click('.toolbar .view-toggle button[aria-label="Grid view"]');
    await settingsSection(page, "Mods Store");
    await page.selectOption('select[aria-label="Default order"]', "default");
    await page.click('.toggle[aria-label="Continuous scrolling in the Mods Store"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Continuous scrolling in the Mods Store"]')?.getAttribute("aria-checked") === "false");
    await nav(page, "Mods Store");
    await storeShows("the usual first page with page buttons", (cards) => cards.length === 24);
    await page.waitForSelector('.pager button:has-text("Next")');
    // Scrolling had reached the second page; switched off, the store is at page 1 again.
    await page.waitForSelector('.pager:has-text("Page 1 of")');
    expect((await page.locator(".mod-grid.as-list").count()) === 0, "the grid is back");
  });

  await check("mod page: requirements checked against the profile, video and support links, changelog, comments, licence", async () => {
    // Preview data: every fourth mod lists what it needs. Open cards until one does.
    let found = false;
    for (let i = 0; i < 12 && !found; i++) {
      await page.locator(".mod-grid .mod-card .mod-card-open").nth(i).click(EDGE);
      await page.waitForSelector(".gb-details");
      found = (await page.locator(".gb-details .requirement").count()) > 0;
      if (!found) {
        await page.keyboard.press("Escape");
        await page.waitForSelector(".gb-details", { state: "detached" });
      }
    }
    expect(found, "no mod with requirements among the first cards");
    const needs = (await page.locator(".gb-details .requirement").allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim());
    expect(needs.length === 3, `three requirements are listed: ${needs.join(" | ")}`);
    expect(/Brass Automaton Abrams.*Installed and on/.test(needs[0]), `an installed, enabled requirement says so: ${needs[0]}`);
    expect(/Not installed/.test(needs[1]) && /Show/.test(needs[1]), `a missing one says so and can be shown: ${needs[1]}`);
    expect(!/nstalled/.test(needs[2]) && /Open/.test(needs[2]), `one from elsewhere is not judged, only linked: ${needs[2]}`);
    expect((await page.locator(".gb-details .gb-thumbs .video-tile").count()) >= 1, "the video is in the gallery");
    expect((await page.locator('.gb-details button:has-text("Support the author: Ko-fi Profile")').count()) === 1, "supporting the author has a button");

    const tab = (name) => page.locator(".mod-page-tabs .tab").filter({ hasText: name });
    expect((await tab("Changelog").innerText()).includes("(2)"), "the Changelog tab says how many notes there are");
    await tab("Changelog").click();
    await page.waitForSelector('.note:has-text("Second release")');
    expect((await page.locator(".note").count()) === 2, "both update notes are listed");
    expect((await page.locator(".note").first().innerText()).includes("Bugfix"), "single changes show their kind");

    await tab("Comments").click();
    await page.waitForSelector(".post");
    expect((await page.locator(".post").count()) === 15, "the first 15 comments are listed");
    expect((await page.locator(".post script").count()) === 0 && (await page.evaluate(() => window.__hacked)) !== true, "a script inside a comment is removed and does not run");
    await page.click('.mod-page-tabs button:has-text("More comments")');
    await page.waitForFunction(() => document.querySelectorAll(".post").length === 30);
    await page.click('.mod-page-tabs button:has-text("More comments")');
    await page.waitForFunction(() => document.querySelectorAll(".post").length === 32);
    await page.waitForSelector('.mod-page-tabs:has-text("32 of 32 comments shown")');
    expect((await page.locator('.mod-page-tabs button:has-text("More comments")').count()) === 0, "after the last comment there is nothing more to load");

    await tab("License").click();
    await page.waitForSelector('.license-terms:has-text("Ask the author first")');
    expect((await page.locator(".license-terms").innerText()).includes("Share it unchanged"), "what is allowed is listed");

    // "Show" opens the needed mod in the same dialog, starting at its description.
    await page.locator(".gb-details .requirement").nth(1).locator('button:has-text("Show")').click();
    await page.waitForFunction(() => document.querySelectorAll(".gb-details .requirement").length === 0 && !!document.querySelector(".gb-details"));
    await page.waitForFunction(() => document.querySelector(".mod-page-tabs .tab.active")?.textContent?.trim() === "Description");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
  });

  await check("download counts: cards show them, asked once per mod and a page at a time, and they can be switched off", async () => {
    await storeShows("the first page", (cards) => cards.length === 24);
    await page.waitForFunction(() => document.querySelectorAll(".mod-grid .mod-card .mod-downloads").length >= 20);
    // Preview data: GameBanana has no count for one mod; its card simply shows none.
    const without = await page.locator(".mod-grid .mod-card").filter({ hasNot: page.locator(".mod-downloads") }).count();
    expect(without <= 1, `${without} cards of the first page show no download count`);
    const requests = await page.evaluate(() => window.__dcmmPreview.factQueries);
    const asked = requests.flatMap((r) => r.ids.map((id) => `${r.model}:${id}`));
    expect(new Set(asked).size === asked.length, "no mod's count was asked for twice");
    expect(requests.some((r) => r.ids.length >= 12) && requests.length < asked.length / 4, `the counts are asked for a page at a time: ${requests.map((r) => r.ids.length).join(", ")}`);
    // They are written down for the next start.
    await page.waitForFunction(() => Object.keys(window.__dcmmPreview.stored("counts") ?? {}).length >= 20, null, { timeout: 6000 });

    await settingsSection(page, "Mods Store");
    await page.click('.toggle[aria-label="Download counts on cards"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Download counts on cards"]')?.getAttribute("aria-checked") === "false");
    await nav(page, "Mods Store");
    await storeShows("the first page", (cards) => cards.length === 24);
    expect((await page.locator(".mod-grid .mod-card .mod-downloads").count()) === 0, "switched off, cards show no download count");
    await settingsSection(page, "Mods Store");
    await page.click('.toggle[aria-label="Download counts on cards"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Download counts on cards"]')?.getAttribute("aria-checked") === "true");
    await nav(page, "Mods Store");
    await page.waitForFunction(() => document.querySelectorAll(".mod-grid .mod-card .mod-downloads").length >= 20);
    const after = await page.evaluate(() => window.__dcmmPreview.factQueries.length);
    expect(after === requests.length, "switching them back on shows the remembered counts without asking again");
  });

  await check("store: coming back to the store puts the list where it was left", async () => {
    await storeShows("the first page", (cards) => cards.length === 24);
    await page.locator(".mod-grid .mod-card").nth(14).scrollIntoViewIfNeeded();
    await page.waitForTimeout(250);
    const left = await page.evaluate(() => document.querySelector("main.page").scrollTop);
    expect(left > 300, `the list was scrolled down before leaving (${left})`);
    await nav(page, "Mods Library");
    await nav(page, "Mods Store");
    await page.waitForFunction((top) => Math.abs(document.querySelector("main.page").scrollTop - top) <= 4, left).catch(() => {});
    const back = await page.evaluate(() => document.querySelector("main.page").scrollTop);
    expect(Math.abs(back - left) <= 4, `left at ${left}, came back to ${back}`);
    // Another list starts at its top: the position belongs to the list it was left in.
    await nav(page, "Dashboard");
    await page.locator(".hero-chip:not(.hero-chip-random)").first().click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    await storeShows("a hero's mods", (cards) => cards.length > 0);
    expect((await page.evaluate(() => document.querySelector("main.page").scrollTop)) === 0, "a different list opens at its top");
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("store: the next page starts at its top, and the way back from an author or a collection leads to the same place", async () => {
    const at = () => page.evaluate(() => Math.round(document.querySelector("main.page").scrollTop));
    const down = (top) => page.evaluate((y) => { document.querySelector("main.page").scrollTop = y; }, top);
    await storeShows("the first page", (cards) => cards.length === 24);
    await down(99999);
    await page.click('.pager button:has-text("Next")');
    await page.waitForSelector('.pager:has-text("Page 2 of")');
    await soon(async () => (await at()) === 0, "the second page is shown from its beginning");
    // An author's mods begin at the top; going back finds the second page where it was.
    await page.locator(".mod-grid .mod-card").nth(16).scrollIntoViewIfNeeded();
    await page.waitForTimeout(150);
    const left = await at();
    expect(left > 300, `the second page was scrolled down (${left})`);
    // Clicked in the page itself: the tool's own click may scroll first.
    await page.locator(".mod-grid .mod-card").nth(16).locator(".author-link").evaluate((link) => link.click());
    await page.waitForSelector(".author-header");
    await soon(async () => (await at()) === 0, "the author's mods are shown from their beginning");
    await down(500);
    await page.locator('.author-header button:has-text("Back to the store")').evaluate((button) => button.click());
    await page.waitForSelector('.pager:has-text("Page 2 of")');
    await soon(async () => Math.abs((await at()) - left) <= 4, `the second page is back at ${left}`);
    // The same with a collection.
    await down(0);
    await page.click('.tabs [role="tab"]:has-text("Collections")');
    await page.waitForSelector(".collection-grid:not(.loading) .collection-card");
    await page.locator(".collection-card").last().scrollIntoViewIfNeeded();
    await page.waitForTimeout(150);
    const list = await at();
    expect(list > 100, `the collections were scrolled down (${list})`);
    await page.locator(".collection-card").last().evaluate((card) => card.click());
    await page.waitForSelector(".collection-header");
    await soon(async () => (await at()) === 0, "a collection is shown from its beginning");
    await page.click('.collection-header button:has-text("Back to Collections")');
    await page.waitForSelector(".collection-grid:not(.loading) .collection-card");
    await soon(async () => Math.abs((await at()) - list) <= 4, `the collections are back at ${list}`);
    await down(0);
    await page.click('.tabs [role="tab"]:text-is("Mods")');
    await page.waitForSelector('.pager:has-text("Page 1 of")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("store: the ticks of the Filters panel stand side by side, as wide as their words", async () => {
    await page.click(".narrow-button");
    const boxes = await page.locator(".narrow-panel .pick").evaluateAll((list) => list.map((e) => e.getBoundingClientRect()).map((b) => ({ top: Math.round(b.top), width: Math.round(b.width) })));
    const widest = Math.max(...boxes.map((b) => b.width));
    const rows = new Set(boxes.map((b) => b.top)).size;
    expect(boxes.length > 15 && widest < 420, `${boxes.length} ticks, the widest ${widest} px`);
    expect(rows <= 8, `${boxes.length} ticks in ${rows} rows`);
    await page.click(".narrow-button");
    await page.waitForSelector(".narrow-panel", { state: "detached" });
  });

  await check("mod page: a video plays in the gallery only after a click, in a sandbox; comments link to GameBanana or say they are off", async () => {
    let found = false;
    for (let i = 0; i < 12 && !found; i++) {
      await page.locator(".mod-grid .mod-card .mod-card-open").nth(i).click(EDGE);
      await page.waitForSelector(".gb-details");
      found = (await page.locator(".gb-details .gb-thumbs .video-tile").count()) > 0;
      if (!found) {
        await page.keyboard.press("Escape");
        await page.waitForSelector(".gb-details", { state: "detached" });
      }
    }
    expect(found, "no mod with a video among the first cards");
    expect((await page.locator(".gb-details iframe").count()) === 0, "nothing is framed before a video is chosen");
    await page.locator(".gb-details .gb-thumbs .video-tile").first().click();
    await page.waitForSelector(".gb-details .video-start");
    expect((await page.locator(".gb-details iframe").count()) === 0, "choosing the video loads no player yet");
    await page.click(".gb-details .video-start");
    const frame = page.locator(".gb-details iframe.video-frame");
    await frame.waitFor();
    const src = await frame.getAttribute("src");
    expect(src.startsWith("https://www.youtube-nocookie.com/embed/preview0001?"), `the player is YouTube's privacy-enhanced one: ${src}`);
    const sandbox = (await frame.getAttribute("sandbox")).split(/\s+/).sort().join(" ");
    expect(sandbox === "allow-presentation allow-same-origin allow-scripts", `the player may not open windows or move DCMM: ${sandbox}`);
    // Back to a picture: the player is gone, so the video stops.
    await page.locator(".gb-details .gb-thumbs button").first().click();
    await page.waitForFunction(() => !document.querySelector(".gb-details iframe"));

    // Each comment links to its own page on GameBanana.
    await page.evaluate(() => {
      window.open = () => null;
    });
    await page.locator(".mod-page-tabs .tab").filter({ hasText: "Comments" }).click();
    await page.waitForSelector(".post .post-reply");
    const before = await page.evaluate(() => window.__dcmmPreview.openedLinks.length);
    await page.locator(".post").first().locator(".post-reply").click();
    await page.waitForFunction((n) => window.__dcmmPreview.openedLinks.length > n, before).catch(() => {});
    const opened = await page.evaluate(() => window.__dcmmPreview.openedLinks.at(-1));
    expect(/^https:\/\/gamebanana\.com\/posts\/\d+$/.test(opened ?? ""), `Reply on GameBanana opens the comment's page: ${opened}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });

    // An author turned comments off: the tab says so, and no list is asked for.
    await page.fill('input[aria-label="Search GameBanana"]', "Compact Kill Feed");
    await storeShows("Compact Kill Feed", (cards) => cards.some((c) => c.name === "Compact Kill Feed"));
    await page.locator(".mod-grid .mod-card").filter({ has: page.locator('.mod-name:text-is("Compact Kill Feed")') }).first().locator(".mod-card-open").click(EDGE);
    await page.waitForSelector(".gb-details");
    expect((await page.locator(".mod-page-tabs .tab").filter({ hasText: "Comments" }).innerText()).trim() === "Comments", "the tab gives no count");
    await page.locator(".mod-page-tabs .tab").filter({ hasText: "Comments" }).click();
    await page.waitForSelector('.comments-off:has-text("turned comments off")');
    expect((await page.locator(".post").count()) === 0, "no comments are listed");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("mod page: opening another mod never shows the previous mod's page, not even for a moment", async () => {
    const names = (await page.locator(".mod-grid .mod-card .mod-name").allInnerTexts()).map((n) => n.trim());
    await page.locator(".mod-grid .mod-card .mod-card-open").nth(0).click(EDGE);
    await page.waitForSelector(".gb-details");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    // Watch every change of the page while the second mod opens.
    await page.evaluate(() => {
      window.__seenTitles = [];
      window.__titleWatch = new MutationObserver(() => {
        if (document.querySelector(".gb-details")) window.__seenTitles.push(document.querySelector(".modal h2")?.textContent?.trim() ?? "");
      });
      window.__titleWatch.observe(document.body, { childList: true, subtree: true, characterData: true });
    });
    await page.locator(".mod-grid .mod-card .mod-card-open").nth(1).click(EDGE);
    await page.waitForSelector(".gb-details");
    await page.waitForTimeout(300);
    const seen = await page.evaluate(() => {
      window.__titleWatch.disconnect();
      return [...new Set(window.__seenTitles)];
    });
    expect(seen.length === 1 && seen[0] === names[1], `while "${names[1]}" opened, the page showed: ${seen.join(" | ")}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
  });

  await check("notices: cards flag obsolete and outdated mods, and a mod's page says what is wrong with it", async () => {
    const openUntil = async (kind, limit) => {
      for (let i = 0; i < limit; i++) {
        await page.locator(".mod-grid .mod-card .mod-card-open").nth(i).click(EDGE);
        await page.waitForSelector(".gb-details");
        const notice = page.locator(`.gb-details .mod-notice[data-kind="${kind}"]`);
        if ((await notice.count()) > 0) return (await notice.innerText()).trim();
        await page.keyboard.press("Escape");
        await page.waitForSelector(".gb-details", { state: "detached" });
      }
      throw new Error(`none of the first ${limit} mods has a "${kind}" notice`);
    };
    const closePage = async () => {
      await page.keyboard.press("Escape");
      await page.waitForSelector(".gb-details", { state: "detached" });
    };
    // The newest mods: nothing is outdated, one was updated a few days ago, one is withheld.
    await storeShows("the first page", (cards) => cards.length === 24);
    expect((await page.locator('.mod-grid .mod-card .flag-warning:has-text("Outdated")').count()) === 0, "recent mods are not flagged as outdated");
    const withheld = await openUntil("withheld", 6);
    expect(withheld.includes("withholding"), `the page says the staff are withholding it: ${withheld}`);
    await closePage();
    const recent = await openUntil("recent", 6);
    expect(/Updated (today|\d+ days? ago)\./.test(recent), `the page says when it was updated: ${recent}`);
    await closePage();

    // The oldest mods were last updated before the game's last big update.
    await storeSort().selectOption("oldest");
    await storeShows("the oldest first", (cards) => cards.length === 24 && cards.every((c, i) => i === 0 || cards[i - 1].added <= c.added));
    expect((await page.locator('.mod-grid .mod-card .flag-warning:has-text("Outdated")').count()) === 24, "every old mod is flagged as outdated");
    const obsoleteCards = page.locator(".mod-grid .mod-card").filter({ has: page.locator('.flag-warning:has-text("Obsolete")') });
    expect((await obsoleteCards.count()) >= 1, "a mod its author marked obsolete is flagged");
    await obsoleteCards.first().locator(".mod-card-open").click(EDGE);
    await page.waitForSelector('.gb-details .mod-notice[data-kind="obsolete"]');
    const kinds = await page.locator(".gb-details .mod-notice").evaluateAll((list) => list.map((n) => n.getAttribute("data-kind")));
    expect(kinds.join(",") === "obsolete,outdated", `the page lists both, the more serious first: ${kinds.join(",")}`);
    expect((await page.locator('.gb-details .mod-notice[data-kind="outdated"]').innerText()).includes("last big update"), "the outdated notice names the game update");
    await closePage();
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("author page: an author's name opens their mods with their details, and the store's tools still work there", async () => {
    await storeShows("the first page", (cards) => cards.length === 24 && new Set(cards.map((c) => c.by)).size > 1);
    await page.locator(".mod-grid .mod-card .author-link").first().click();
    await page.waitForSelector(".author-header");
    // Who it is is read from the page that opened, not from the card before the click.
    const who = (await page.locator(".author-header .author-name").innerText()).trim();
    await storeShows(`only mods by ${who}`, (cards) => cards.length === 24 && cards.every((c) => c.by === `By ${who}`));
    await page.waitForSelector('.author-header:has-text("Member since")');
    const header = (await page.locator(".author-header").innerText()).replace(/\s+/g, " ");
    expect(header.includes(who) && /\d+ GameBanana subscribers?/.test(header) && /30 mods for Deadlock in this section/.test(header), `the header tells who it is and how many mods they have: ${header}`);
    const asked = (await page.evaluate(() => window.__dcmmPreview.listQueries)).at(-1);
    expect(asked.authorId >= 900 && asked.page === 1, `the list was asked for with the author: ${JSON.stringify(asked)}`);
    // Where to find them: a page opens in the browser, a bare name is copied.
    const contacts = page.locator(".author-contacts li");
    expect((await contacts.allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim()).join("|") === `Discord ${who}|Twitter/X ${who}|Shop shop.example/maker`, (await contacts.allInnerTexts()).join("|"));
    await contacts.nth(1).locator("button").click();
    await page.waitForFunction((w) => window.__dcmmPreview.openedLinks.at(-1) === `https://twitter.com/${w}`, who);
    // Order and search work inside the author's page, and Reset stays on it.
    await storeSort().selectOption("likes");
    await storeShows("the author's mods by likes", (cards) => cards.length === 24 && byLikes(cards) && cards.every((c) => c.by === `By ${who}`));
    await page.fill('input[aria-label="Search GameBanana"]', "zzzz nothing");
    await page.waitForSelector('.empty:has-text("zzzz nothing")');
    expect((await page.locator(".notice:has-text(\"full-text\")").count()) === 0, "an author's page does not fall back to the full-text search");
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the author's mods again after Reset", (cards) => cards.length === 24 && cards.every((c) => c.by === `By ${who}`));
    expect((await page.locator(".author-header").count()) === 1, "Reset stays on the author's page");
    await page.click('.author-header button:has-text("Back to the store")');
    await storeShows("everyone's mods again", (cards) => cards.length === 24 && new Set(cards.map((c) => c.by)).size > 1);
    expect((await page.locator(".author-header").count()) === 0, "the author's header is gone");

    // The author's name on a mod's page leads there as well, and closes the page.
    await page.locator(".mod-grid .mod-card .mod-card-open").nth(2).click(EDGE);
    await page.waitForSelector(".gb-details");
    await page.locator(".gb-details .author-link").click();
    await page.waitForSelector(".gb-details", { state: "detached" });
    await page.waitForSelector(".author-header");
    const other = (await page.locator(".author-header .author-name").innerText()).trim();
    await storeShows(`only mods by ${other}`, (cards) => cards.length > 0 && cards.every((c) => c.by === `By ${other}`));
    await page.click('.author-header button:has-text("Back to the store")');
    await storeShows("the whole store", (cards) => cards.length === 24 && new Set(cards.map((c) => c.by)).size > 1);
  });

  await check("dashboard: latest mods, a Random hero, and See all opens the store with the row's category and order", async () => {
    await nav(page, "Dashboard");
    // Latest mods: the newest five, newest first; one opens its page.
    await page.waitForSelector(".latest-mods .latest-item");
    const latest = await page.locator(".latest-mods .latest-name").allInnerTexts();
    expect(latest.length === 5, `five of the newest mods are listed: ${latest.length}`);
    await page.locator(".latest-mods .latest-item").first().click();
    await page.waitForSelector(".gb-details");
    expect((await page.locator(".modal h2").first().innerText()).trim() === latest[0].trim(), "the first of them opens its page");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    await page.locator('.latest-mods button:has-text("See all")').click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    await page.waitForFunction(() => document.querySelector('select[aria-label="Sort order"]')?.value === "newest");
    const first = await storeShows("the newest first", (cards) => cards.length === 24 && cards.every((c, i) => i === 0 || cards[i - 1].added >= c.added));
    expect(first[0].name === latest[0].trim(), `the store starts with the same newest mod: ${first[0].name}`);

    // "Popular in Skins": See all opens Skins, most liked first.
    await nav(page, "Dashboard");
    const skins = page.locator(".shelf").filter({ has: page.locator('.shelf-title:has-text("Popular in")') }).filter({ hasText: "Skins" }).first();
    await skins.locator('button:has-text("See all")').click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    await storeShows("the most liked skins", (cards) => cards.length === 24 && byLikes(cards) && cards.every((c) => c.tag !== "Other/Misc" && c.tag !== "Maps"));
    expect((await storeSort().inputValue()) === "likes", "the order is the row's order");
    const root = await page.locator('select[aria-label="Category"]').evaluate((s) => s.selectedOptions[0]?.textContent?.trim() ?? "");
    expect(root.startsWith("Skins"), `the category is Skins: ${root}`);

    // Random: some hero's own category.
    await nav(page, "Dashboard");
    await page.locator(".hero-chip-random").click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    await page.waitForFunction(() => {
      const sub = document.querySelector('select[aria-label$="sub-category"]');
      return !!sub && sub.selectedIndex > 0;
    });
    const hero = await page.locator('select[aria-label$="sub-category"]').evaluate((s) => s.selectedOptions[0].textContent.trim());
    await storeShows(`skins for ${hero}`, (cards) => cards.length > 0 && cards.every((c) => c.tag === null || hero.startsWith(c.tag)));
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("store filters: categories and heroes can be left out, and the list fills up from further pages", async () => {
    await page.click(".toolbar button.narrow-button");
    await page.waitForSelector(".narrow-panel");
    const pick = (group, name) => page.locator(".narrow-group").filter({ hasText: group }).locator(".pick").filter({ hasText: new RegExp(`^\\s*${name}\\s*$`) });
    const heroes = (await page.locator(".narrow-group").filter({ hasText: "Leave out heroes" }).locator(".pick").allInnerTexts()).map((t) => t.trim());
    expect(heroes.includes("Abrams") && heroes.length > 10, `the heroes to leave out are listed: ${heroes.slice(0, 4).join(", ")}`);
    const noSkin = (cards) => cards.every((c) => !heroes.includes(c.tag));
    // Without skins, 37 mods are left of 150: more than one page of GameBanana's list has to be read.
    await pick("Leave out categories", "Skins").click();
    await storeShows("no skins", (cards) => cards.length === 24 && noSkin(cards));
    await page.waitForSelector('.pager:has-text("24 results shown · looked at")');
    await page.waitForSelector('.toolbar button.narrow-button:has-text("Filters (1)")');
    await page.click('.pager button:has-text("Load more")');
    await storeShows("all mods that are not skins", (cards) => cards.length === 37 && noSkin(cards));
    await page.waitForSelector('.pager:has-text("looked at 150 of 150 · that is all of them")');
    expect((await page.locator('.pager button:has-text("Load more")').count()) === 0, "nothing more to load at the end");
    // A hero instead: its skins are gone, everything else stays.
    await pick("Leave out categories", "Skins").click();
    await pick("Leave out heroes", "Abrams").click();
    const withoutAbrams = await storeShows("no Abrams skins", (cards) => cards.length === 24 && cards.every((c) => c.tag !== "Abrams"));
    expect(withoutAbrams.some((c) => c.tag === "Bebop"), "other heroes are still listed");
    // What is left out is remembered for the next start; Reset clears it.
    const savedNarrow = await page.evaluate(() => JSON.parse(localStorage.getItem("dcmm.store-filters")).narrow);
    expect(savedNarrow.heroes.join() === "Abrams" && savedNarrow.categories.length === 0 && savedNarrow.mode === "exclude", `saved: ${JSON.stringify(savedNarrow)}`);
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24 && cards.some((c) => c.tag === "Abrams"));
    await page.waitForSelector('.pager:has-text("Page 1 of")');
  });

  await check("store filters: \"Show only them\" shows just the ticked categories and heroes, asking GameBanana for one category when it can", async () => {
    if ((await page.locator(".narrow-panel").count()) === 0) await page.click(".toolbar button.narrow-button");
    await page.waitForSelector(".narrow-panel");
    const pick = (group, name) => page.locator(".narrow-group").filter({ hasText: group }).locator(".pick").filter({ hasText: new RegExp(`^\\s*${name}\\s*$`) });
    // A blurred (NSFW) card shows no category tag: it counts as any.
    const is = (...tags) => (c) => c.tag === null || tags.includes(c.tag);
    const lastFullPage = async () => (await page.evaluate(() => window.__dcmmPreview.listQueries)).filter((q) => q.perPage === 24 || q.perPage === 50).at(-1);
    await page.click('.pick-mode button:has-text("Show only them")');
    await page.waitForSelector('.narrow-group h3:has-text("Only these categories")');

    // One category: GameBanana's own category filter does it, with page numbers as usual.
    // (Preview data: "Other/Misc" holds a little more than one page.)
    await pick("Only these categories", "Other/Misc").click();
    await storeShows("only Other/Misc mods", (cards) => cards.length === 24 && cards.every(is("Other/Misc")));
    await page.waitForSelector('.pager:has-text("Page 1 of 2")');
    let asked = await lastFullPage();
    expect(asked.categoryId === 3 && asked.perPage === 24, `Other/Misc was asked for directly: ${JSON.stringify(asked)}`);

    // A category and a hero from another one: DCMM reads the list and keeps both kinds.
    await pick("Only these heroes", "Abrams").click();
    await storeShows("Other/Misc mods and Abrams skins", (cards) => cards.length === 24 && cards.every(is("Other/Misc", "Abrams")) && cards.some((c) => c.tag === "Abrams") && cards.some((c) => c.tag === "Other/Misc"));
    await page.waitForSelector('.pager:has-text("looked at")');

    // One hero alone: its own category on GameBanana.
    await pick("Only these categories", "Other/Misc").click();
    await storeShows("only Abrams skins", (cards) => cards.length > 0 && cards.every(is("Abrams")));
    asked = await lastFullPage();
    expect(asked.categoryId === 100 && asked.perPage === 24, `Abrams' category was asked for directly: ${JSON.stringify(asked)}`);

    // Two heroes: GameBanana is asked for Skins, DCMM keeps the two.
    await pick("Only these heroes", "Bebop").click();
    await storeShows("Abrams and Bebop skins", (cards) => cards.length > 0 && cards.every(is("Abrams", "Bebop")) && cards.some((c) => c.tag === "Bebop"));
    asked = await lastFullPage();
    expect(asked.categoryId === 4 && asked.perPage === 50, `Skins was read page by page: ${JSON.stringify(asked)}`);
    await page.waitForSelector('.toolbar button.narrow-button:has-text("Filters (2)")');

    // The same ticks, left out instead.
    await page.click('.pick-mode button:has-text("Leave them out")');
    await storeShows("everything but Abrams and Bebop skins", (cards) => cards.length === 24 && cards.every((c) => c.tag !== "Abrams" && c.tag !== "Bebop"));
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem("dcmm.store-filters")).narrow);
    expect(saved.mode === "exclude" && saved.heroes.join() === "Abrams,Bebop", `the ticks and the mode are remembered: ${JSON.stringify(saved)}`);

    // Works in progress have no heroes: ticked heroes do not empty that tab, even in "Show only them".
    await page.click('.pick-mode button:has-text("Show only them")');
    await page.click('.tabs[aria-label="Section"] .tab:has-text("Works in progress")');
    await storeShows("the works in progress", (cards) => cards.length > 0);
    await page.click('.tabs[aria-label="Section"] .tab:has-text("Mods")');
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24 && new Set(cards.map((c) => c.tag)).size > 2);
  });

  /** Chooses from the store's NSFW list. */
  const chooseNsfw = async (label) => {
    await page.click(".nsfw-list > button");
    await page.click(`.nsfw-list [role="menuitemradio"]:has-text("${label}")`);
    await page.waitForFunction((l) => document.querySelector(".nsfw-list > button")?.textContent?.trim() === l, label);
  };
  await check("store: NSFW Only lists the mature mods and nothing else, also after they were hidden", async () => {
    await chooseNsfw("NSFW Hidden");
    await page.waitForFunction(() => document.querySelectorAll(".mod-card-veil").length === 0);
    await chooseNsfw("NSFW Only");
    await storeShows("only mature mods", (cards) => cards.length > 0 && cards.length <= 24);
    const flags = await page.locator(".mod-grid .mod-card").evaluateAll((cards) => cards.map((c) => !!c.querySelector(".mod-card-veil, .flag-danger")));
    expect(flags.length > 0 && flags.every(Boolean), `every card is a mature mod: ${flags.join(",")}`);
    await page.waitForSelector('.pager:has-text("looked at")');
    expect(!/\(\d+\)/.test(await page.locator(".toolbar button.narrow-button").innerText()), "it is not counted as one of the Filters button's");
    // The list by keyboard: it opens on the choice in use, the arrows move, Escape leaves it.
    await page.locator(".nsfw-list > button").focus();
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.activeElement?.getAttribute("aria-checked") === "true" && document.activeElement.textContent.includes("NSFW Only"));
    await page.keyboard.press("ArrowUp");
    expect((await page.evaluate(() => document.activeElement.textContent)).includes("NSFW Hidden"), "one up");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".nsfw-list .menu", { state: "detached" });
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);
    expect((await page.locator(".nsfw-list > button").innerText()).trim() === "NSFW Shown", "Reset ends it");
  });

  await check("store filters: by the day a mod was added, and without outdated mods", async () => {
    const day = 86_400;
    const now = Math.floor(Date.now() / 1000);
    // Added in the last 7 days, newest first: the list stops at the first older mod.
    await storeSort().selectOption("newest");
    const asked = await page.evaluate(() => window.__dcmmPreview.listQueries.length);
    await page.selectOption("#date-added", "week");
    const recent = await storeShows("mods added this week", (cards) => cards.length > 0 && cards.length < 24 && cards.every((c) => c.added >= now - 7 * day - 60));
    await page.waitForSelector('.pager:has-text("that is all of them")');
    // Pages of 50 are how DCMM reads the list while it filters; the page of 24 before them is the plain list.
    const scans = (await page.evaluate((from) => window.__dcmmPreview.listQueries.slice(from), asked)).filter((q) => q.perPage === 50);
    expect(scans.length === 1 && scans[0].page === 1, `one page of 50 was enough: ${JSON.stringify(scans)}`);
    // Between two days: only the newest of those is left.
    const iso = (t) => new Date(t * 1000).toLocaleDateString("sv-SE");
    await page.selectOption("#date-added", "custom");
    await page.fill('input[aria-label="Added from"]', iso(recent[0].added));
    await storeShows("the mod added on that day or later", (cards) => cards.length >= 1 && cards.length <= recent.length && cards[0].name === recent[0].name);
    await page.click('.toolbar button:has-text("Reset")');
    await storeShows("the usual first page", (cards) => cards.length === 24);

    // Outdated: not updated since the day chosen in Settings > Mods Store.
    const cutoff = now - 30 * day;
    await nav(page, "Settings");
    await page.click('.settings-nav-item:has-text("Mods Store")');
    await page.fill('input[aria-label="Outdated means not updated since"]', iso(cutoff));
    await page.waitForFunction((value) => document.querySelector('input[aria-label="Outdated means not updated since"]')?.value === value, iso(cutoff));
    await nav(page, "Mods Store");
    await page.locator(".narrow-panel .pick").filter({ hasText: "Hide outdated" }).click();
    await storeShows("only mods updated since then", (cards) => cards.length === 24 && cards.every((c) => c.updated >= cutoff - day));
    await page.click('.pager button:has-text("Load more")');
    const fresh = await storeShows("all mods updated since then", (cards) => cards.length > 24 && cards.length < 40 && cards.every((c) => c.updated >= cutoff - day));
    await page.waitForSelector('.pager:has-text("that is all of them")');
    expect(fresh.length >= 30, `about a month of the preview's mods, got ${fresh.length}`);
    await page.click('.toolbar button:has-text("Reset")');
    await page.click(".toolbar button.narrow-button");
    await page.waitForSelector(".narrow-panel", { state: "detached" });
    await storeShows("the usual first page", (cards) => cards.length === 24);
  });

  await check("NSFW: the default is chosen in Settings > Privacy & Content, and the store has a list of its own", async () => {
    const nsfwButton = page.locator(".nsfw-list > button");
    const says = (label) => page.waitForFunction((l) => document.querySelector(".nsfw-list > button")?.textContent?.trim() === l, label);
    await storeShows("the full first page", (cards) => cards.length === 24);
    // Preview default: blurred.
    expect((await nsfwButton.innerText()).trim() === "NSFW Shown", `the store's list says "${await nsfwButton.innerText()}"`);
    const veiled = await page.locator(".mod-card-veil").count();
    expect(veiled > 0, "the first page of the preview has a blurred NSFW mod");
    await nsfwButton.click();
    const choices = await page.locator('.nsfw-list [role="menuitemradio"]').allInnerTexts();
    expect(choices.map((c) => c.split("\n")[0].trim()).join() === "NSFW Shown,NSFW Hidden,NSFW Only", `three choices: ${choices}`);
    expect(choices[0].includes("pictures blurred"), "what the settings do with their pictures is said");
    await page.click('.nsfw-list [role="menuitemradio"]:has-text("NSFW Hidden")');
    await says("NSFW Hidden");
    await page.waitForFunction(() => document.querySelectorAll(".mod-card-veil").length === 0);
    await page.waitForSelector('.pager:has-text("hidden (NSFW)")');
    // The store's own choice lasts while DCMM is open.
    await nav(page, "Dashboard");
    await nav(page, "Mods Store");
    await says("NSFW Hidden");
    await page.click('.toolbar button:has-text("Reset")');
    await says("NSFW Shown");

    // The setting is found by searching for "nsfw".
    await nav(page, "Settings");
    await page.locator('input[aria-label="Search settings"]').fill("nsfw");
    const found = await page.locator(".settings-nav-item").allInnerTexts();
    expect(found.length === 1 && found[0].trim() === "Privacy & Content", `searching settings for "nsfw" lists: ${found.join(", ")}`);
    await page.click('.settings-nav-item:has-text("Privacy & Content")');
    const choice = page.locator('.segmented[aria-label="NSFW mods"]');
    expect((await choice.locator('[aria-checked="true"]').innerText()).trim() === "Blurred", "the current choice is marked");
    await choice.locator('button:has-text("Shown")').click();
    await page.waitForFunction(
      () => document.querySelector('.segmented[aria-label="NSFW mods"] [aria-checked="true"]')?.textContent?.trim() === "Shown",
    );
    await nav(page, "Mods Store");
    await says("NSFW Shown");
    await page.waitForSelector(".mod-grid .mod-card");
    expect((await page.locator(".mod-card-veil").count()) === 0, "shown means not blurred");
    expect((await page.locator('.mod-card .flag:has-text("NSFW")').count()) === veiled, "shown NSFW mods carry a label");

    await nav(page, "Settings");
    await page.locator('.segmented[aria-label="NSFW mods"] button:has-text("Hidden")').click();
    await page.waitForFunction(
      () => document.querySelector('.segmented[aria-label="NSFW mods"] [aria-checked="true"]')?.textContent?.trim() === "Hidden",
    );
    await nav(page, "Mods Store");
    await says("NSFW Hidden");
    await page.waitForSelector('.pager:has-text("hidden (NSFW)")');
    expect((await page.locator('.mod-card .flag:has-text("NSFW")').count()) === 0, "hidden by default leaves NSFW mods out");
    // The store's list brings them back, blurred, without touching the setting.
    await nsfwButton.click();
    await page.click('.nsfw-list [role="menuitemradio"]:has-text("NSFW Shown")');
    await says("NSFW Shown");
    await page.waitForFunction((n) => document.querySelectorAll(".mod-card-veil").length === n, veiled);
  });
  await page.context().close();

  // ---- unrecognized files in the addons folder ---------------------------------------
  page = await openApp(browser, "?unmanaged=3", problems);
  await check("unrecognized files: the review lists what each holds; one is shown in its folder, one deleted after a question, one added", async () => {
    const notice = page.locator('.notice:has-text("unrecognized files")');
    await notice.waitFor();
    expect((await notice.innerText()).includes("3 unrecognized files in the addons folder (pak07_dir.vpk, pak08_dir.vpk, pak11_dir.vpk)"), await notice.innerText());
    await notice.locator('button:has-text("Review files")').click();
    const dialog = page.locator('.modal:has-text("Unrecognized files in the addons folder")');
    await dialog.locator(".unmanaged-row").nth(2).waitFor();
    const row = (name) => dialog.locator(".unmanaged-row").filter({ hasText: name });
    const skin = await row("pak07_dir.vpk").innerText();
    expect(skin.includes("Skin · Haze · 64 files") && skin.includes("17.5 MB"), skin);
    const sounds = await row("pak08_dir.vpk").innerText();
    expect(sounds.includes("+ 2 chunk files") && sounds.includes("Sound · 412 files"), sounds);
    const broken = await row("pak11_dir.vpk").innerText();
    expect(broken.includes("Unreadable") && broken.includes("Could not be read: this is not a VPK file"), broken);
    expect(await row("pak11_dir.vpk").locator('button:has-text("Add to library")').isDisabled(), "an unreadable file cannot be added");
    await dialog.locator('.modal-foot button:has-text("Add the 2 readable ones to the library")').waitFor();
    await dialog.locator('.modal-foot button:has-text("Delete all 3")').waitFor();

    await row("pak08_dir.vpk").locator('button:has-text("Show in folder")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.includes("pak08_dir.vpk"));

    await dialog.locator('button[aria-label="Delete pak11_dir.vpk"]').click();
    const ask = page.locator('.modal:has-text("Delete pak11_dir.vpk?")');
    await ask.waitFor();
    expect((await ask.innerText()).includes("cannot be undone"), await ask.innerText());
    await page.keyboard.press("Escape");
    await ask.waitFor({ state: "detached" });
    expect((await dialog.count()) === 1 && (await row("pak11_dir.vpk").count()) === 1, "Esc closed only the question");
    await dialog.locator('button[aria-label="Delete pak11_dir.vpk"]').click();
    await ask.waitFor();
    await ask.locator('button:has-text("Delete")').click();
    await row("pak11_dir.vpk").waitFor({ state: "detached" });
    await page.waitForSelector('.notice:has-text("2 unrecognized files")');

    await row("pak07_dir.vpk").locator('button:has-text("Add to library")').click();
    await row("pak07_dir.vpk").waitFor({ state: "detached" });
    expect((await dialog.locator(".unmanaged-row").count()) === 1, "one file is left");
    expect((await dialog.locator('.modal-foot button:has-text("Delete all")').count()) === 0, "no Delete all for one file");
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
    await toLibraryList(page);
    expect((await rowNames()).includes("pak07"), `the added file is a library mod: ${await rowNames()}`);
  });

  await check("unrecognized files: Hide keeps the notice away on every page while the files stay the same", async () => {
    const notice = page.locator('.notice:has-text("1 unrecognized file")');
    await notice.waitFor();
    expect((await notice.innerText()).includes("pak08_dir.vpk"), await notice.innerText());
    await notice.locator('button:has-text("Hide")').click();
    await notice.waitFor({ state: "detached" });
    await nav(page, "Dashboard");
    await page.waitForSelector('h1:has-text("Dashboard")');
    expect((await page.locator('.notice:has-text("unrecognized file")').count()) === 0, "hidden on the Dashboard as well");
  });
  await page.context().close();

  // ---- every file of a mod at once -----------------------------------------------------
  page = await openApp(browser, "?manyfiles", problems);
  await check("download all: in the library, every current file a mod does not have yet joins it; what is in use stays", async () => {
    await toLibraryList(page);
    await page.click('.mod-row:has-text("Noir Detective Haze") .row-open');
    const others = page.locator(".manage-files .other-files");
    await others.locator(".other-file-list li").first().waitFor();
    const missing = await others.locator('.badge:has-text("needs download")').count();
    expect(missing >= 4, `several files to fetch: ${missing}`);
    const all = others.locator('.other-files-head button:has-text("Download all")');
    expect(/Download all \([\d.]+ MB\)/.test(await all.innerText()), `the button says how much it is: ${await all.innerText()}`);
    await all.click();
    await page.locator(".toast").filter({ hasText: `Downloading ${missing} files of "Noir Detective Haze"` }).waitFor();
    await all.waitFor({ state: "detached" });
    const files = page.locator(".mod-file-list li");
    await page.waitForFunction((n) => document.querySelectorAll(".mod-file-list li").length === n, missing + 1, { timeout: 90_000 });
    await files.nth(0).locator('.badge:has-text("In use")').waitFor();
    // One message at the end, instead of one per file.
    const said = page.locator(".toast").filter({ hasText: `All ${missing} files of "Noir Detective Haze" are there. ${missing} change the same things as what is in use and are switched off.` });
    await said.waitFor();
    expect((await page.locator(".toast").filter({ hasText: "Added to the mod you already have" }).count()) === 0, "no message per file");
    expect((await page.locator('[role="dialog"]:has-text("Choose which files to use")').count()) === 0, "and no question per file");
    // Its update and the archived file are left alone.
    await others.locator('li:has-text("noir_haze_v2_d4e5f.zip") .badge:has-text("Update for noir detective haze")').waitFor();
    expect((await others.locator('.badge:has-text("needs download")').count()) === 0, "nothing is left to fetch");
    await others.locator('button:has-text("Show 1 archived file")').waitFor();
    await page.keyboard.press("Escape");
  });
  await check("download all: on a mod's page in the store, with nothing ticked; ticking some makes it those", async () => {
    await nav(page, "Mods Store");
    await page.locator(".mod-grid .mod-card .mod-card-open").nth(3).click(EDGE);
    const bar = page.locator(".file-pick-bar");
    await bar.waitFor();
    const title = (await page.locator(".modal-head h2").innerText()).trim();
    const choices = await page.locator(".file-row .file-pick:not(:disabled)").count();
    await page.locator(".file-row .file-pick:not(:disabled)").nth(1).click();
    await bar.locator('button:has-text("Download selected")').waitFor();
    await page.locator(".file-row .file-pick:not(:disabled)").nth(1).click();
    await bar.locator('button:has-text("Download all")').click();
    await page.waitForSelector(`.toast:has-text("Downloading ${choices} files of")`);
    await page.keyboard.press("Escape");
    await nav(page, "Downloads");
    await page.waitForFunction(([n, count]) => [...document.querySelectorAll(".dl-row")].filter((r) => r.textContent.includes(n)).length === count, [title, choices]);
  });
  await page.context().close();

  // ---- the update dialog -------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("update dialog: lists each update with both files and the author's notes since; a mod can be left out or its update skipped", async () => {
    await toLibraryList(page);
    await page.click('button:has-text("Update all (1)")');
    const dialog = page.locator('.modal:has-text("Update mods")');
    await dialog.waitFor();
    const row = dialog.locator(".update-row").filter({ hasText: "Noir Detective Haze" });
    const files = await row.locator(".update-files").innerText();
    expect(files.includes("noir_detective_haze_a1b2c.zip") && files.includes("noir_haze_v2_d4e5f.zip · v2.0"), files);
    expect((await dialog.locator(".modal-foot").innerText()).includes("kept as backups"), "the backup line");
    await row.locator('button:has-text("What\'s new")').click();
    await row.locator('.note:has-text("Second release")').waitFor();
    expect((await row.locator('.note:has-text("First release")').count()) === 0, "only notes posted after the installed file");
    await row.locator('input[aria-label="Update Noir Detective Haze"]').uncheck();
    expect(await dialog.locator('.modal-foot button:has-text("Update 0 mods")').isDisabled(), "nothing to update when every mod is left out");
    await row.locator('input[aria-label="Update Noir Detective Haze"]').check();
    await dialog.locator('.modal-foot button:has-text("Update 1 mod")').waitFor();
    await row.locator('button:has-text("Skip")').click();
    await page.waitForSelector('.toast:has-text("is skipped until a newer file comes out")');
    await dialog.locator('p:has-text("Every mod is up to date")').waitFor();
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
    expect((await page.locator('button:has-text("Update all")').count()) === 0, "a skipped update is not offered");
  });
  await page.context().close();

  // ---- snapshots before updates --------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("backups: a snapshot is taken before an update when the settings say so, and how much is kept can be chosen", async () => {
    await nav(page, "Settings");
    await settingsSection(page, "Backups");
    const part = page.locator(".settings-section");
    const when = part.locator('[role="radiogroup"][aria-label="Take a snapshot before updating"]');
    expect((await when.locator('[aria-checked="true"]').innerText()) === "Several mods at once", "the default");
    await when.locator('button:has-text("Every update")').click();
    await part.locator('select[aria-label="Snapshots kept"]').selectOption("10");
    await part.locator('select[aria-label="Versions kept of each mod"]').selectOption("5");
    await toLibraryList(page);
    await page.click('button:has-text("Update all (1)")');
    const dialog = page.locator('.modal:has-text("Update mods")');
    await dialog.waitFor();
    expect((await dialog.locator(".modal-foot").innerText()).includes("A snapshot of the addons folder is taken first"), await dialog.locator(".modal-foot").innerText());
    await dialog.locator('.modal-foot button:has-text("Update 1 mod")').click();
    await dialog.waitFor({ state: "detached" });
    await nav(page, "Settings");
    await settingsSection(page, "Backups");
    const taken = part.locator(".backup-list li").filter({ hasText: "Before updating Noir Detective Haze" });
    await taken.locator('.badge:has-text("automatic")').waitFor();
    expect((await part.locator('select[aria-label="Snapshots kept"]').inputValue()) === "10" && (await part.locator('select[aria-label="Versions kept of each mod"]').inputValue()) === "5", "both numbers are kept");
  });

  await check("backups: before a snapshot is put back, files somebody put into the folder by hand are kept in another one", async () => {
    const list = page.locator(".settings-section .backup-list").first();
    await list.locator('li:has-text("before tournament") button:has-text("Restore")').click();
    const question = page.locator('.modal:has-text("Restore this snapshot?")');
    expect((await question.innerText()).includes("If you put VPKs there by hand, DCMM keeps them in a snapshot first."), await question.innerText());
    await question.locator('.modal-foot button:has-text("Restore")').click();
    await page.waitForSelector('.toast:has-text("Snapshot restored")');
    const kept = list.locator('li:has-text("Before restoring \\"before tournament\\"")');
    await kept.locator('.badge:has-text("automatic")').waitFor();
    // It says that it has one, and does not go with a single click.
    expect((await kept.locator(".badge").allInnerTexts()).includes("1 file of yours"), `${await kept.locator(".badge").allInnerTexts()}`);
    const remove = async (button) => {
      await kept.locator('button[aria-label="Delete snapshot"]').click();
      const sure = page.locator('.modal:has-text("Delete this snapshot?")');
      expect((await sure.innerText()).includes("pak40_dir.vpk in it is not from DCMM."), await sure.innerText());
      await sure.locator(`.modal-foot button:has-text("${button}")`).click();
      await sure.waitFor({ state: "detached" });
    };
    await remove("Cancel");
    expect((await kept.count()) === 1, "it stays");
    await remove("Delete");
    await kept.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- storage --------------------------------------------------------------------------
  // Two folders that are refused log one error each; those lines are expected.
  const storageLogged = withRefusals();
  page = await openApp(browser, "", storageLogged);
  await check("storage: what takes up space is listed and can be cleared; the mods can be moved to another drive, stopped, and moved back", async () => {
    await settingsSection(page, "Storage");
    const part = page.locator(".settings-section");
    await part.locator('.storage-list li:has-text("Previous versions of mods")').waitFor();
    expect((await part.locator('.storage-list li:has-text("Previous versions of mods") .storage-size').innerText()) === "296 MB", "the size of the previous versions");
    await part.locator('button[aria-label="Delete: Previous versions of mods"]').click();
    await page.locator('.modal:has-text("Delete the previous versions of all mods?") button.btn-danger').click();
    await page.waitForSelector('.toast:has-text("Previous versions of mods deleted")');
    expect(await part.locator('button[aria-label="Delete: Previous versions of mods"]').isDisabled(), "nothing left to delete");
    await part.locator('button[aria-label="Clear: Cache"]').click();
    await page.locator('.modal:has-text("Clear the cache?") button:has-text("Clear")').click();
    await part.locator('.storage-list li:has-text("Cache"):has-text("the next time DCMM starts")').waitFor();

    // A folder of the game is refused; a full drive cannot be chosen.
    const move = part.locator('button:has-text("Move to another folder")');
    await nextPickGlobal(["D:\\Steam\\steamapps\\common\\Deadlock"]);
    await move.click();
    await page.waitForSelector('.toast:has-text("outside Deadlock\'s own")');
    await nextPickGlobal(["F:\\Small"]);
    await move.click();
    const dialog = page.locator('.modal:has-text("Move your mods?")');
    await dialog.locator('.notice:has-text("not enough space")').waitFor();
    expect(await dialog.locator('.modal-foot button:has-text("Move")').isDisabled(), "a drive that is too full");
    await dialog.locator('.modal-foot button:has-text("Cancel")').click();

    // Cancelled halfway, then moved for real.
    for (const stop of [true, false]) {
      await nextPickGlobal(["D:\\Games"]);
      await move.click();
      await dialog.waitFor();
      const said = await dialog.innerText();
      expect(said.includes("D:\\Games\\DCMM files") && said.includes("only once"), said);
      await dialog.locator('.modal-foot button:has-text("Move")').click();
      await page.locator('.modal .storage-moving:has-text("Copied")').waitFor();
      if (stop) {
        await page.locator('.modal .modal-foot button:has-text("Cancel")').click();
        await page.waitForSelector('.toast:has-text("The move was cancelled")');
        await dialog.locator('.modal-foot button:has-text("Cancel")').click();
      } else {
        await page.waitForSelector('.toast:has-text("Your mods are in D:")');
        await dialog.waitFor({ state: "detached" });
      }
    }
    await part.locator('.storage-place:has-text("on Deadlock\'s drive")').filter({ hasText: "D:\\Games\\DCMM files" }).waitFor();
    await part.locator('button:has-text("Move back to the data folder")').click();
    await page.locator('.modal:has-text("Move the files back?") .modal-foot button:has-text("Move")').click();
    await part.locator('.storage-place:has-text("DCMM\'s data folder")').waitFor();
    await part.locator('button:has-text("Place again")').click();
    await page.waitForSelector('.toast:has-text("placed into the game folder again")');
  });
  await page.context().close();

  page = await openApp(browser, "?unplugged", storageLogged);
  await check("storage: a drive that is not connected is named, and its folder can be found again or given up", async () => {
    const notice = page.locator('.notice:has-text("DCMM cannot reach your mods")');
    await notice.first().waitFor();
    expect((await notice.first().innerText()).includes("E:\\Mods\\DCMM files"), "the folder is named");
    await toLibraryList(page);
    expect((await page.locator('.notice:has-text("files missing")').count()) === 0, "the mods are not called missing one by one");
    await notice.locator('button:has-text("Try again")').click();
    await page.waitForSelector('.toast:has-text("still not there")');
    await nextPickGlobal(["G:\\Elsewhere"]);
    await notice.locator('button:has-text("somewhere else")').click();
    await page.waitForSelector('.toast:has-text("there are no mod files of DCMM")');
    await notice.locator('button:has-text("Storage settings")').click();
    await page.locator('.settings-section button:has-text("The drive is gone")').click();
    await page.locator('.modal:has-text("Go on without that folder?") button:has-text("Cancel")').click();
    await nextPickGlobal(["G:\\Mods\\DCMM files"]);
    await notice.locator('button:has-text("somewhere else")').click();
    await page.waitForSelector('.toast:has-text("Your mods are back")');
    await notice.waitFor({ state: "detached" });
    await page.locator(".storage-place").filter({ hasText: "G:\\Mods\\DCMM files" }).waitFor();
  });
  await page.context().close();

  page = await openApp(browser, "?gone", problems);
  await check("reinstall: every GameBanana mod can be downloaded again; one whose file or page is gone says so; waiting downloads can be cancelled together", async () => {
    await settingsSection(page, "Storage");
    await page.locator('.settings-section button:has-text("Reinstall...")').click();
    const dialog = page.locator('.modal:has-text("Reinstall your mods")');
    await dialog.locator(".update-row").first().waitFor();
    const rows = dialog.locator(".update-row");
    const count = await rows.count();
    expect((await rows.nth(0).innerText()).includes("You get the newest one instead"), await rows.nth(0).innerText());
    expect((await rows.nth(1).innerText()).includes("no longer has this mod") && (await rows.nth(1).locator("input").isDisabled()), await rows.nth(1).innerText());
    const foot = dialog.locator(".modal-foot");
    expect((await foot.innerText()).includes(`Reinstall ${count - 1} mods`) && (await foot.innerText()).includes("to download"), await foot.innerText());
    expect(/\d mods? you added from your own files stays? as/.test(await foot.innerText()), "the mods of one's own are named");
    await dialog.locator('button:has-text("Untick all")').click();
    expect(await foot.locator('button:has-text("Reinstall 0 mods")').isDisabled(), "nothing ticked");
    for (const n of [0, 2, 3, 4]) await rows.nth(n).locator("input").check();
    await foot.locator('button:has-text("Reinstall 4 mods")').click();
    await page.waitForSelector('h1:has-text("Downloads")');
    const cancel = page.locator('button:has-text("waiting")').filter({ hasText: /^\s*Cancel \d+ waiting/ });
    await cancel.waitFor();
    const before = Number((await cancel.innerText()).match(/\d+/)[0]);
    expect(before >= 4, `four more wait: ${before}`);
    await cancel.click();
    await cancel.waitFor({ state: "detached" });
    await settingsSection(page, "Backups");
    await page.locator('.backup-list li:has-text("Before reinstalling 4 mods"):has-text("automatic")').waitFor();
  });
  await page.context().close();
  const refused = (line) => line.startsWith("[console]") && /outside Deadlock's own|there are no mod files of DCMM/i.test(line);
  expect(storageLogged.filter(refused).length === 2, `the two refused folders should be logged once each: ${storageLogged.join(" / ")}`);
  problems.push(...storageLogged.filter((line) => !refused(line)));

  // ---- what the log holds ---------------------------------------------------------------
  const written = [];
  page = await openApp(browser, "?stuck=storage_state", [], (line) => written.push(line));
  await check("log: every command, action, page and message leaves a line, also a command that fails or never answers; less of it if somebody wants less", async () => {
    const line = (what) => soon(() => written.some((l) => what.test(l)), `a line like ${what}`).catch((e) => Promise.reject(new Error(`${e.message} after ${written.slice(-8).join(" / ")}`)));
    await line(/^\[ui\] command bootstrap ok \(\d+ ms\)$/);
    await nav(page, "Mods Library");
    await line(/page: library/);
    await page.locator(".mod-card .toggle, .mod-row .toggle").first().click();
    await line(/command set_mod_enabled ok/);
    await line(/action ".*" done/);
    // What is asked every few seconds stays out while all is well.
    await page.waitForTimeout(1500);
    expect(!written.some((l) => l.includes("command game_running")), "nothing about looking whether the game runs");
    // A slider that is dragged: a few lines, then how many more there were.
    await nav(page, "Crosshairs");
    await line(/page: crosshair/);
    const slider = page.locator('.page-inner input[type="range"]').first();
    await slider.focus();
    for (let i = 0; i < 12; i++) await slider.press("ArrowRight");
    await line(/command crosshair_code ok, and [4-9] more like it/);
    // One that never answers says so, once.
    await settingsSection(page, "Storage");
    await line(/command storage_state: no answer yet after 1[2-9]\d\d ms/);
    // Less: only what went wrong.
    await settingsSection(page, "Logging");
    await page.locator('label:has-text("Detail level") select').selectOption("error");
    await line(/command save_settings ok/);
    const before = written.length;
    await nav(page, "Mods Library");
    await page.locator(".mod-card .toggle, .mod-row .toggle").first().click();
    await page.waitForTimeout(600);
    expect(written.length === before, `no more lines: ${written.slice(before).join(" / ")}`);
    // One that fails says why.
    await page.context().close();
    page = await openApp(browser, "?launchfails", [], (l) => written.push(l));
    await page.click('.titlebar button:has-text("Launch without mods")');
    await line(/command launch_\w+ failed after \d+ ms: \w+$/);
  });
  await page.context().close();

  // ---- troubleshooting ------------------------------------------------------------------
  page = await openApp(browser, "?dumps", problems);
  await check("troubleshooting: a bundle is saved and says what it holds, with the game's crash report if ticked; the crash reports are counted and shown", async () => {
    await settingsSection(page, "Logging");
    const part = page.locator(".settings-section");
    await part.locator('span:has-text("2 crash reports in the game\'s folder")').waitFor();
    await part.locator('button:has-text("Show the newest")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.includes("newest crash report"));
    await nextPickGlobal(["C:\\Users\\zz\\Desktop"]);
    await part.locator('button:has-text("Save a bundle")').click();
    const saved = part.locator(".notice-success");
    await saved.waitFor();
    const first = await saved.innerText();
    expect(first.includes("dcmm-troubleshooting-") && first.includes("logs/dcmm.log") && !first.includes(".mdmp"), first);
    await part.locator('.check-line input').check();
    await nextPickGlobal(["C:\\Users\\zz\\Desktop"]);
    await part.locator('button:has-text("Save a bundle")').click();
    await part.locator('.notice-success:has-text("accessviolation.mdmp")').waitFor();
    await saved.locator('button:has-text("Show in folder")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.some((r) => r.startsWith("bundle:") && r.endsWith(".zip")));
    // The settings search finds it.
    await page.locator('input[aria-label="Search settings"]').fill("bundle");
    expect((await page.locator(".settings-nav-item").allInnerTexts()).join().trim() === "Logging", "found by searching for bundle");
  });
  await page.context().close();

  // ---- what others say about mods -----------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("shared lists: without a server there is nothing of them", async () => {
    expect((await page.locator('.notice:has-text("see how mods work for others")').count()) === 0, "no question");
    await page.click('nav button:has-text("Settings")');
    await page.locator('.settings-nav-item:has-text("Match data")').waitFor();
    expect((await page.locator('.settings-nav-item:has-text("Shared lists")').count()) === 0, "no settings");
    expect((await page.evaluate(() => window.__dcmmPreview.shared().questions.length)) === 0, "nothing asked");
    // DCMM's version file says where the server is while DCMM is open, and later that it is gone.
    const entry = page.locator('.settings-nav-item:has-text("Shared lists")');
    await page.evaluate(() => window.__dcmmPreview.moveServer("https://dcmm.example.workers.dev"));
    await entry.waitFor();
    await page.evaluate(() => window.__dcmmPreview.moveServer(null));
    await entry.waitFor({ state: "detached" });
  });
  page = await openApp(browser, "?shared", problems);
  const shared = () => page.evaluate(() => window.__dcmmPreview.shared());
  const libraryCard = (name) => page.locator(`.mod-card:has-text("${name}")`);
  await check("shared lists: DCMM asks once, says what is sent, and asks its server only after a yes", async () => {
    const question = page.locator('.notice:has-text("see how mods work for others")');
    await question.waitFor();
    await question.locator('button:has-text("What is sent?")').click();
    await page.locator('.settings-body h2:has-text("Shared lists")').waitFor();
    await page.locator('.shared-kept:has-text("There are no names, accounts, Steam IDs")').waitFor();
    expect((await shared()).questions.length === 0, "not before a yes");
    await page.click('nav button:has-text("Dashboard")');
    await question.locator('button:has-text("Switch on")').click();
    await question.waitFor({ state: "detached" });
    await page.waitForFunction(() => window.__dcmmPreview.shared().questions.length === 1);
    const [asked] = (await shared()).questions;
    // The files of the library and the updates that wait; none of a mod without a page.
    expect(asked.includes(9001) && asked.includes(9902) && !asked.includes(9008), asked.join());
  });
  await check("shared lists: a mod others call broken is marked in the library, and its window says what they say", async () => {
    await page.click('nav button:has-text("Mods Library")');
    const mark = libraryCard("Brass Automaton Abrams").locator('.flag:has-text("Reported")');
    await mark.waitFor();
    expect((await mark.getAttribute("title")) === "5 people say it crashes the game, 2 say it works, 1 says it looks wrong. Open the mod to see more.", await mark.getAttribute("title"));
    // One voice is no mark, and neither are four that say it works.
    for (const name of ["Midnight Haze", "Neon Infernus"]) expect((await libraryCard(name).locator('.flag:has-text("Reported")').count()) === 0, name);
    await libraryCard("Brass Automaton Abrams").locator(".mod-card-title, .mod-name, h3, strong").first().click();
    const part = page.locator('[role=dialog] .mod-reports-part.warns');
    await part.locator('.mod-reports:has-text("5 people say it crashes the game")').waitFor();
  });
  await check("shared lists: somebody says how a file works, changes it and takes it back", async () => {
    const part = page.locator("[role=dialog] .mod-reports-part");
    await part.locator('button:has-text("How does it work?")').click();
    const tell = page.locator(`[role=dialog]:has(h2:text-is('How does "Brass Automaton Abrams" work?'))`);
    const send = tell.locator('button:has-text("Tell others")');
    expect(await send.isDisabled(), "nothing chosen yet");
    await tell.locator('p:has-text("No name, no account")').waitFor();
    await tell.locator('label:has-text("It works")').click();
    await send.click();
    await tell.waitFor({ state: "detached" });
    await part.locator('.mod-reports:has-text("3 say it works")').waitFor();
    await part.locator('button:has-text("You said it works")').click();
    expect(await send.isDisabled(), "that was said already");
    await tell.locator('label:has-text("Deadlock crashes with it")').click();
    await send.click();
    await part.locator('.mod-reports:has-text("6 people say it crashes the game")').waitFor();
    await part.locator('button:has-text("You said it crashes the game")').click();
    await tell.locator('button:has-text("Take back")').click();
    await part.locator('button:has-text("How does it work?")').waitFor();
    expect(JSON.stringify((await shared()).answers) === JSON.stringify([{ file: 9003, kind: "works" }, { file: 9003, kind: "crash" }, { file: 9003, kind: null }]), JSON.stringify((await shared()).answers));
    await page.keyboard.press("Escape");
  });
  await check("shared lists: the page of a mod and the window with updates say it, before a file is taken", async () => {
    await page.click('.library-toolbar button:has-text("Update all"), button:has-text("Update all")');
    const updates = page.locator('[role=dialog]:has(h2:text-is("Update mods"))');
    await updates.locator('.update-row:has-text("Noir Detective Haze") .mod-reports.warns:has-text("3 people say it crashes the game")').waitFor();
    expect((await updates.locator('button:has-text("How does it work?")').count()) === 0, "nobody knows yet how an update works");
    await page.keyboard.press("Escape");
    await updates.waitFor({ state: "detached" });
    await page.click('nav button:has-text("Mods Store")');
    await page.locator(".store-grid .mod-card, .mod-grid .mod-card").first().click();
    const row = page.locator("[role=dialog] .file-row").first();
    await row.locator('button:has-text("How does it work?")').click();
    const tell = page.locator('[role=dialog]:has(h2:has-text("How does"))');
    await tell.locator('label:has-text("It looks wrong")').click();
    await tell.locator('button:has-text("Tell others")').click();
    await tell.waitFor({ state: "detached" });
    await row.locator('.mod-reports:has-text("looks wrong")').waitFor();
    await row.locator('button:has-text("You said it looks wrong")').waitFor();
    await page.keyboard.press("Escape");
  });
  await check("shared lists: the settings list what was said, take everything back, and switch it off", async () => {
    await page.click('nav button:has-text("Settings")');
    await page.click('.settings-nav-item:has-text("Shared lists")');
    const said = page.locator(".said-list li");
    await said.first().waitFor();
    expect((await said.count()) === 1 && (await said.first().innerText()).includes("it looks wrong"), await said.allInnerTexts().then((t) => t.join("|")));
    await page.click('button:has-text("Take back everything")');
    await page.click('.modal-foot button:has-text("Take back")');
    await said.first().waitFor({ state: "detached" });
    await page.click('[role=switch][aria-label="How mods work for others"]');
    await page.click('nav button:has-text("Mods Library")');
    await libraryCard("Brass Automaton Abrams").waitFor();
    await page.waitForFunction(() => document.querySelectorAll('.mod-card .flag').length > 0 && ![...document.querySelectorAll(".flag")].some((f) => f.textContent.includes("Reported")));
  });
  page = await openApp(browser, "?shared=on&shareddown", problems);
  await check("shared lists: a server that does not answer is no trouble, except for what somebody wants to say", async () => {
    await page.click('nav button:has-text("Mods Library")');
    await libraryCard("Brass Automaton Abrams").waitFor();
    await page.waitForFunction(() => window.__dcmmPreview.shared().questions.length > 0);
    await page.waitForTimeout(200);
    expect((await page.locator(".toast").count()) === 0, "nobody is bothered");
    await libraryCard("Brass Automaton Abrams").locator(".mod-card-title, .mod-name, h3, strong").first().click();
    await page.locator('[role=dialog] .mod-reports-part button:has-text("How does it work?")').click();
    const tell = page.locator('[role=dialog]:has(h2:has-text("How does"))');
    await tell.locator('label:has-text("It works")').click();
    await tell.locator('button:has-text("Tell others")').click();
    await page.locator('.toast:has-text("could not be reached. Everything else works without it")').waitFor();
    expect(await tell.isVisible(), "the answer is still there to be sent");
  });

  // ---- reports of a problem ---------------------------------------------------------------
  page = await openApp(browser, "", problems);
  const reportWindow = () => page.locator('[role=dialog]:has(h2:text-is("Report a problem"))');
  const reportReady = () => page.locator('[role=dialog]:has(h2:text-is("The report is ready"))');
  const madeReports = () => page.evaluate(() => window.__dcmmPreview.reports);
  await check("report: an error that is a fault has a button; the file says what was done, the error and the last steps, and GitHub opens filled in", async () => {
    await page.click('nav button:has-text("Mods Library")');
    // No connection is no fault: nothing to repair in DCMM.
    await page.evaluate(() => window.__dcmmPreview.tell("error", "gamebanana.com could not be reached.", "network"));
    const refused = page.locator('.toast:has-text("could not be reached")');
    await refused.waitFor();
    expect((await refused.locator('button:has-text("Report")').count()) === 0, "a refusal is not reported");
    await page.evaluate(() => window.__dcmmPreview.tell("error", "\"Haze in blue\" could not be written: the disk is full.", "io"));
    await page.click('.toast:has-text("the disk is full") button:has-text("Report")');
    const dialog = reportWindow();
    await dialog.locator('.report-error:has-text("the disk is full")').waitFor();
    expect((await page.locator('.toast:has-text("the disk is full")').count()) === 0, "the message has done its part");
    await dialog.locator("textarea").fill("I clicked Update all.");
    await dialog.locator("summary").click();
    await dialog.locator('li:has-text("problem.txt")').waitFor();
    await dialog.locator('button:has-text("Save the file and open GitHub")').click();
    const ready = reportReady();
    await ready.locator('.notice-success:has-text("dcmm-report-2026-12-23_14-00-00.zip")').waitFor();
    await ready.locator('li:has-text("Everybody can read the page")').waitFor();
    // The window says that the file is there, then the folder and the page open.
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.length > 0 && window.__dcmmPreview.revealed.length > 0);
    const [{ problem, folder, withDump }] = await madeReports();
    expect(problem.wrote === "I clicked Update all." && folder === null && withDump === false, JSON.stringify({ wrote: problem.wrote, folder, withDump }));
    expect(problem.error.code === "io" && problem.error.page === "Mods Library" && Math.abs(problem.error.at - Date.now() / 1000) < 60, JSON.stringify(problem.error));
    expect(problem.steps.some((s) => /^\d\d:\d\d:\d\d page: library$/.test(s)) && problem.steps.some((s) => s.includes("the disk is full")), problem.steps.join("\n"));
    expect(/^Window: \d+x\d+ at \d+ %, zoom 100 %, theme /.test(problem.window[0]) && problem.window[1].startsWith("Graphics: "), problem.window.join("\n"));
    const { links, shown } = await page.evaluate(() => ({ links: window.__dcmmPreview.openedLinks, shown: window.__dcmmPreview.revealed }));
    expect(links.length === 1 && links[0].startsWith("https://github.com/ZHUM-REPO/dcmm/issues/new?title=") && links[0].includes("disk%20is%20full"), links.join());
    expect(shown.some((r) => r.startsWith("bundle:") && r.includes("dcmm-report-")), shown.join());
    await page.evaluate(() => {
      navigator.clipboard.writeText = async (text) => {
        window.__copied = text;
      };
    });
    await ready.locator('button:has-text("Copy the text for a chat")').click();
    await ready.locator('button:has-text("Copied")').waitFor();
    expect((await page.evaluate(() => window.__copied)).includes("I clicked Update all."), "the text for a chat");
    await ready.locator('button:has-text("Done")').click();
    await ready.waitFor({ state: "detached" });
  });
  await check("report: from the status bar the last error is offered and can be left out; the file alone is enough, and GitHub can follow", async () => {
    await page.click('.statusbar button:has-text("Report a problem")');
    const dialog = reportWindow();
    const about = dialog.locator('.check-line:has-text("It is about the last error") input');
    expect(await about.isChecked(), "offered");
    await about.uncheck();
    await dialog.locator('button:has-text("Only save the file")').click();
    const ready = reportReady();
    await ready.locator('p:has-text("Send the file to whoever helps you")').waitFor();
    const all = await madeReports();
    expect(all.length === 2 && all[1].problem.error === null && all[1].problem.wrote === "", JSON.stringify(all[1]?.problem.error));
    expect((await page.evaluate(() => window.__dcmmPreview.openedLinks.length)) === 1, "no page was opened");
    await ready.locator('button:has-text("Report it on GitHub instead")').click();
    await ready.locator('li:has-text("GitHub is open in your browser")').waitFor();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.length === 2);
    await page.keyboard.press("Escape");
    await ready.waitFor({ state: "detached" });
    // It is in the settings, too, and found by what somebody would call it.
    await settingsSection(page, "Logging");
    await page.locator('.settings-section button:has-text("Report a problem...")').click();
    await reportWindow().waitFor();
    await page.keyboard.press("Escape");
    await page.locator('input[aria-label="Search settings"]').fill("bug");
    expect((await page.locator(".settings-nav-item").allInnerTexts()).some((t) => t.trim() === "Logging"), "found by searching for bug");
  });
  await page.context().close();
  page = await openApp(browser, "?dumps", problems);
  await check("report: with the game's crash report the file can be too large for GitHub, and it says so", async () => {
    await page.click('.statusbar button:has-text("Report a problem")');
    const dialog = reportWindow();
    await dialog.locator('.check-line:has-text("Deadlock crashed") input').check();
    await dialog.locator('button:has-text("Only save the file")').click();
    await reportReady().locator('.notice-warning:has-text("GitHub takes files of up to 25 MB")').waitFor();
    expect((await madeReports())[0].withDump === true, "asked for");
  });
  await page.context().close();
  page = await openApp(browser, "?noreport", []);
  await check("report: when the file cannot be made, what is known can be copied as text", async () => {
    await page.click('.statusbar button:has-text("Report a problem")');
    const dialog = reportWindow();
    await dialog.locator("textarea").fill("Nothing works.");
    await dialog.locator('button:has-text("Save the file and open GitHub")').click();
    const failed = dialog.locator('.notice-danger:has-text("the disk is full")');
    await failed.waitFor();
    await page.evaluate(() => {
      navigator.clipboard.writeText = async (text) => {
        window.__copied = text;
      };
    });
    await failed.locator('button:has-text("Copy it as text")').click();
    await failed.locator('button:has-text("Copied")').waitFor();
    const text = await page.evaluate(() => window.__copied);
    expect(text.startsWith("Nothing works.") && text.includes("Window: ") && text.includes("command bootstrap ok"), text.slice(0, 400));
    expect((await page.evaluate(() => window.__dcmmPreview.openedLinks.length)) === 0, "no page without a file");
  });
  await page.context().close();
  const broken = [];
  page = await openApp(browser, "?brokenpage", broken);
  await check("report: a page that breaks says so and can be reported; the rest of DCMM goes on", async () => {
    await page.click('nav button:has-text("Server Picker")');
    const crash = page.locator('.crash:has-text("Something went wrong in the interface")');
    await crash.waitFor();
    await crash.locator('button:has-text("Report it")').click();
    await reportWindow().locator('.report-error:has-text("The interface broke")').waitFor();
    await reportWindow().locator('button:has-text("Only save the file")').click();
    await reportReady().waitFor();
    const [{ problem }] = await madeReports();
    expect(problem.error.code === "window" && problem.error.detail.includes("Error"), JSON.stringify(problem.error).slice(0, 300));
    await page.keyboard.press("Escape");
    await page.click('nav button:has-text("Mods Library")');
    await page.waitForSelector(".mod-card, .mod-row");
  });
  await check("report: an error in the window that nobody caught is told once, not again and again", async () => {
    for (let i = 0; i < 3; i++) await page.evaluate((n) => setTimeout(() => { throw new Error(`made up ${n}`); }), i);
    const told = page.locator('.toast:has-text("Something in DCMM\'s window went wrong")');
    await told.locator('button:has-text("Report")').waitFor();
    await page.waitForTimeout(300);
    expect((await told.count()) === 1, "one message");
    expect(broken.filter((b) => b.startsWith("[page error] made up")).length === 3, broken.join("\n"));
  });
  await page.context().close();
  page = await openApp(browser, "?ended=crash", problems);
  await check("report: after DCMM crashed, a bar offers a report about it, and is gone when it is made", async () => {
    const bar = page.locator('.game-update-bar:has-text("DCMM crashed")');
    await bar.locator('button:has-text("Report it")').click();
    await reportWindow().locator('.report-error:has-text("the tree has no end")').waitFor();
    await reportWindow().locator('button:has-text("Only save the file")').click();
    await reportReady().waitFor();
    expect((await madeReports())[0].problem.error.detail.includes("dcmm::main"), "with the place in the program");
    await bar.waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    // Something breaks while DCMM goes on: the bar comes by itself.
    await page.evaluate(() => window.__dcmmPreview.breakNow());
    const again = page.locator('.game-update-bar:has-text("DCMM goes on")');
    await again.locator('button:has-text("Not now")').click();
    await again.waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "?ended", problems);
  await check("report: when it is not known why DCMM ended, the bar asks", async () => {
    const bar = page.locator('.game-update-bar:has-text("did not close as it should the last time")');
    await bar.locator('button:has-text("Not now")').click();
    await bar.waitFor({ state: "detached" });
    expect((await madeReports()).length === 0, "nothing was made");
  });
  await page.context().close();
  page = await openApp(browser, "?ended=page", problems);
  await check("report: after only the window crashed, the bar says that it is open again and nothing is lost", async () => {
    const bar = page.locator('.game-update-bar:has-text("DCMM\'s window crashed")');
    await bar.locator(':text("was opened again")').waitFor();
    await bar.locator('button:has-text("Report it")').click();
    await reportWindow().locator('.report-error:has-text("found no more memory")').waitFor();
    await page.keyboard.press("Escape");
    await bar.locator('button:has-text("Not now")').click();
    await bar.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- Discord ------------------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  // A button of this part by exactly its words: there is "Save" and "Save as a preset".
  const discordButton = (words) => page.locator(".discord-texts").getByRole("button", { name: words, exact: true });
  await check("discord: off until it is switched on; then it says who shows it and what, and offers the console log", async () => {
    await settingsSection(page, "Discord");
    const main = page.locator('.toggle[aria-label="Show what you play in Discord"]');
    expect((await main.getAttribute("aria-checked")) === "false", "nobody is shown anything unasked");
    expect((await page.locator(".discord-state").count()) === 0, "and nothing is said about it");
    await main.click();
    await page.locator('.discord-state:has-text("Connected as velvetfox.")').waitFor();
    await page.locator('.discord-state:has-text(\'Right now it says "Choosing mods".\')').waitFor();
    // Without the console log only "Playing Deadlock" is known.
    const notice = page.locator('.notice:has-text("read from Deadlock\'s console log")');
    await notice.locator('button:has-text("Switch it on")').click();
    await notice.waitFor({ state: "detached" });
    await settingsSection(page, "Launch options");
    await page.locator('.toggle[aria-label="Write a console log"][aria-checked="true"]').waitFor();
    // Only while the game runs.
    await settingsSection(page, "Discord");
    await page.locator('.toggle[aria-label="Also while only DCMM is open"]').click();
    await page.locator('.discord-state:has-text("Nothing is shown right now.")').waitFor();
  });
  await check("discord: the lines of each part of the game can be the player's own, and are seen before they are saved", async () => {
    const card = page.locator(".discord-card");
    await page.selectOption('select[aria-label="When"]', "match");
    await card.filter({ hasText: "In a match as Haze" }).waitFor();
    await page.locator('.toggle[aria-label="Say which hero you play"]').click();
    await page.waitForFunction(() => /In a match(?! as)/.test(document.querySelector(".discord-card")?.textContent ?? ""));
    await page.locator('.discord-picture > [data-picture="logo"]').waitFor();
    await page.locator('.toggle[aria-label="Say which hero you play"]').click();
    const top = page.locator('input[aria-label="Upper line"]');
    await soon(async () => (await top.getAttribute("placeholder")) === "In a match as {hero}", "the usual text is there in gray");
    await top.fill("Carrying");
    await page.locator('.discord-lines .chip:text-is("{hero}")').click();
    await card.filter({ hasText: "Carrying Haze" }).waitFor();
    expect((await top.inputValue()) === "Carrying {hero}", `a placeholder goes where the text was typed: ${await top.inputValue()}`);
    await discordButton("Save").click();
    await discordButton("Save").waitFor({ state: "detached" });
    await page.locator('.discord-lines option:has-text("In a match (yours)")').waitFor({ state: "attached" });
    // Placeholders without a value in a part of the game are not offered there.
    await page.selectOption('select[aria-label="When"]', "hideout");
    await card.filter({ hasText: "In the hideout with a party of 3" }).waitFor();
    const chips = (await page.locator(".discord-lines .chip").allInnerTexts()).join();
    expect(chips === "{party},{mods},{profile},{this|that}", `no hero and no map in the hideout: ${chips}`);
    await page.locator('.toggle[aria-label="Say how large your party is"]').click();
    await page.waitForFunction(() => /In the hideout(?! with)/.test(document.querySelector(".discord-card")?.textContent ?? ""));
    await page.click('button:has-text("Back to the usual")');
    await page.selectOption('select[aria-label="When"]', "match");
    await card.filter({ hasText: "In a match as Haze" }).waitFor();
  });
  await check("discord: a hero goes before the part of the game, and that before what is set everywhere", async () => {
    const card = page.locator(".discord-card");
    const top = page.locator('input[aria-label="Upper line"]');
    await page.selectOption('select[aria-label="When"]', "all");
    await top.fill("Everywhere the same");
    await card.filter({ hasText: "Everywhere the same" }).waitFor();
    await page.selectOption('select[aria-label="When"]', "match");
    expect((await top.getAttribute("placeholder")) === "Everywhere the same", "what is taken when the line stays empty is there in gray");
    await top.fill("In a {long|short} one");
    await card.filter({ hasText: "In a long one" }).waitFor();
    await page.selectOption('select[aria-label="When"]', "hero:Vindicta");
    await top.fill("{hero} time");
    await card.filter({ hasText: "Vindicta time" }).waitFor();
    await page.selectOption('select[aria-label="When"]', "queue");
    await card.filter({ hasText: "Everywhere the same" }).waitFor();
    await discordButton("Discard").click();
    await card.filter({ hasText: "Looking for a match" }).waitFor();
  });
  await check("discord: pictures and buttons of one's own, and what the list of members says", async () => {
    await page.selectOption('select[aria-label="When"]', "match");
    await page.locator('.discord-picture > [data-picture="hero"]').waitFor();
    await page.locator('.discord-small [data-picture="logo"]').waitFor();
    const save = discordButton("Save");
    await page.selectOption('select[aria-label="Large picture"]', "link");
    const address = page.locator('input[aria-label="Address of the large picture"]');
    for (const bad of ["", "http://example.com/a.png", "https://nowhere", "https://me@example.com/a.png", "https://example.com/a b.png"]) {
      await address.fill(bad);
      await page.locator('.discord-texts [role="alert"]:has-text("In a match: a picture needs an address")').waitFor();
      expect(await save.isDisabled(), `not saved with "${bad}"`);
    }
    await address.fill("https://example.com/me.png");
    await page.locator('.discord-texts [role="alert"]').waitFor({ state: "detached" });
    await page.locator('.discord-picture > [data-picture="link"]').waitFor();
    await page.fill('input[aria-label="Text on the large picture"]', "That is {hero}");
    await page.locator('.discord-picture > [data-picture="link"][title="That is Haze"]').waitFor();
    await page.selectOption('select[aria-label="Small picture"]', "none");
    await page.locator(".discord-small").waitFor({ state: "detached" });
    // A button is a text and an address.
    await page.fill('input[aria-label="Text of button 1"]', "My mods");
    await page.locator('.discord-texts [role="alert"]:has-text("A button needs a text and an address")').waitFor();
    await page.fill('input[aria-label="Address of button 1"]', "https://gamebanana.com/members/1");
    await page.locator('.discord-button:text-is("My mods")').waitFor();
    await page.locator('.discord-member:has-text("Playing Deadlock Custom Mod Manager")').waitFor();
    await page.click('.discord-lines .segmented button:has-text("Upper line")');
    await page.locator('.discord-member:has-text("Playing In a match as Haze")').waitFor();
    await save.click();
    await save.waitFor({ state: "detached" });
    // An own one for one hero: the picture of the part of the game goes on.
    await page.selectOption('select[aria-label="When"]', "hero:Ivy");
    await page.selectOption('select[aria-label="Small picture"]', "game");
    await page.locator('.discord-picture > [data-picture="link"][title="That is Ivy"]').waitFor();
    await page.locator('.discord-small [data-picture="game"][title="Deadlock"]').waitFor();
    await discordButton("Discard").click();
  });
  await check("discord: a setup is kept as a preset, used again, renamed, given away and deleted", async () => {
    const row = (name) => page.locator(`.discord-presets li:has-text("${name}")`);
    await page.fill('input[aria-label="Name of a new preset"]', "With my picture");
    await page.click('button:has-text("Save as a preset")');
    await row("With my picture").locator('.badge:text-is("In use")').waitFor();
    await page.click('button:has-text("Back to the usual")');
    await page.locator('.discord-picture > [data-picture="hero"]').waitFor();
    await row("With my picture").getByRole("button", { name: "Use", exact: true }).click();
    await page.locator('.discord-picture > [data-picture="link"]').waitFor();
    await page.locator('.discord-button:text-is("My mods")').waitFor();
    // What was typed and not saved is not lost without a question.
    await page.click('button:has-text("Back to the usual")');
    await page.selectOption('select[aria-label="When"]', "match");
    await page.fill('input[aria-label="Lower line"]', "Not saved");
    await row("With my picture").getByRole("button", { name: "Use", exact: true }).click();
    await page.locator('.modal:has-text("did not save is lost") button:has-text("Cancel")').click();
    expect((await page.inputValue('input[aria-label="Lower line"]')) === "Not saved", "still there");
    // The same name again replaces it, with what stands above.
    await page.fill('input[aria-label="Name of a new preset"]', "With my picture");
    await page.locator('button:has-text("Replace it")').waitFor();
    await page.fill('input[aria-label="Name of a new preset"]', "");
    await discordButton("Discard").click();
    await row("With my picture").locator('button[aria-label^="Rename"]').click();
    await page.fill('input[aria-label="New name of the preset"]', "Mine");
    await page.keyboard.press("Enter");
    await row("Mine").locator('button[aria-label^="Copy the code"]').click();
    await page.locator('.toast:has-text(\'Code of "Mine" copied\')').waitFor();
    await row("Mine").locator('button[aria-label^="Delete"]').click();
    await page.locator(".modal").getByRole("button", { name: "Delete", exact: true }).click();
    await row("Mine").waitFor({ state: "detached" });
  });
  await page.context().close();
  // Text that is no code logs one error; that line is expected.
  const presetLog = [];
  page = await openApp(browser, "", presetLog);
  await check("discord: somebody else's preset shows its addresses before it is added, and loads nothing until then", async () => {
    await settingsSection(page, "Discord");
    const asked = [];
    page.on("request", (request) => asked.push(request.url()));
    const own = (more) => ({ top: "", bottom: "", large: { kind: "usual" }, largeText: "", small: { kind: "usual" }, smallText: "", ...more });
    const theirs = { name: "From a friend", texts: { "hero:Haze": own({ top: "Haze again" }), all: own({ large: { kind: "link", link: "https://pictures.example/them.png" } }) }, buttons: [{ label: "Free skins", link: "https://skins.example/free" }], inList: "bottom" };
    await page.click('button:has-text("Add one from a code...")');
    const dialog = page.locator(".modal");
    await dialog.locator("textarea").fill("hello");
    await dialog.locator('button:has-text("Look at it")').click();
    await page.locator('.toast:has-text("one starts with DCMMD1.")').waitFor();
    await dialog.locator("textarea").fill(`DCMMD1.${Buffer.from(encodeURIComponent(JSON.stringify(theirs))).toString("base64")}`);
    await dialog.locator('button:has-text("Look at it")').click();
    await dialog.locator('.notice:has-text("these 2 addresses lead")').waitFor();
    for (const link of ["https://pictures.example/them.png", "https://skins.example/free"]) await dialog.locator(`dd:text-is("${link}")`).waitFor();
    await dialog.locator('dd:text-is("Haze again")').waitFor();
    expect(!asked.some((url) => url.includes("pictures.example")), "the picture is not loaded before it is added");
    await dialog.locator('button:has-text("Add and use")').click();
    await dialog.waitFor({ state: "detached" });
    await page.locator('.discord-presets li:has-text("From a friend") .badge:text-is("In use")').waitFor();
    await page.locator('.discord-card:has-text("Haze again")').waitFor();
    await page.locator('.discord-button:text-is("Free skins")').waitFor();
  });
  problems.push(...presetLog.filter((line) => !line.includes("this is not a preset code")));
  await page.context().close();
  page = await openApp(browser, "?discord&nodiscord", problems);
  await check("discord: without the Discord app it says that it waits for it", async () => {
    await settingsSection(page, "Discord");
    await page.locator('.discord-state:has-text("Waiting for the Discord app.")').waitFor();
    await page.locator('.discord-card:has-text("Losing as Haze")').waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?discord&refused", problems);
  await check("discord: what Discord does not take is said, in its own words", async () => {
    await settingsSection(page, "Discord");
    await page.locator('.notice:has-text("Discord did not take the last change"):has-text("is not a valid address")').waitFor();
  });
  await page.context().close();

  // ---- match data -------------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("match data: nothing is shared until it is switched on; then it is looked at once, and what was shared is said", async () => {
    await settingsSection(page, "Match data");
    const toggle = page.locator('.toggle[aria-label="Share match data"]');
    expect((await toggle.getAttribute("aria-checked")) === "false", "nothing goes out unasked");
    expect((await page.locator('button:has-text("Look now")').count()) === 0, "and nothing can be looked for");
    await toggle.click();
    await page.locator('[role="status"]:has-text("12 matches shared so far, the last just now.")').waitFor();
    await page.click('button:has-text("Look now")');
    await page.locator('button:has-text("Look now"):not([aria-busy="true"])').waitFor();
    await page.locator('[role="status"]:has-text("12 matches")').waitFor();
    await toggle.click();
    await page.locator('button:has-text("Look now")').waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "?nocache", problems);
  await check("match data: without anything in Steam's cache it says where a key comes from", async () => {
    await settingsSection(page, "Match data");
    await page.locator('.toggle[aria-label="Share match data"]').click();
    await page.locator('[role="status"]:has-text("Steam has not kept anything of the game on this PC yet.")').waitFor();
  });
  await page.context().close();
  // The service cannot be reached: that is one error, and it is expected.
  const shareLog = [];
  page = await openApp(browser, "?sharefail", shareLog);
  await check("match data: when the service is away the switch stays on, and it is tried again later", async () => {
    await settingsSection(page, "Match data");
    await page.locator('.toggle[aria-label="Share match data"]').click();
    await page.locator('.toast:has-text("Could not connect to deadlock-api.com")').waitFor();
    await page.locator('.toggle[aria-label="Share match data"][aria-checked="true"]').waitFor();
    await page.locator('[role="status"]:has-text("Not looked yet.")').waitFor();
  });
  problems.push(...shareLog.filter((line) => !line.includes("Could not connect to deadlock-api.com")));
  await page.context().close();
  page = await openApp(browser, "", problems);
  await check("steam account: what it means is said first; then a code is shown, allowed on the phone, and the login can be ended", async () => {
    await settingsSection(page, "Match data");
    expect((await page.locator('button:has-text("Sign in...")').count()) === 0, "no login is offered while nothing is shared");
    await page.locator('.toggle[aria-label="Share match data"]').click();
    await page.click('button:has-text("Sign in...")');
    const dialog = page.locator(".modal");
    for (const said of ["could do what Steam on your PC can", "at most 40 matches a day", "shows you as playing Deadlock", "Valve has no official way for this", "Authorized Devices"]) await dialog.locator(`li:has-text("${said}")`).waitFor();
    expect((await dialog.locator(".steam-code-picture").count()) === 0, "no code before that was read");
    await dialog.locator('button:has-text("Show the code")').click();
    await dialog.locator('.steam-code-picture[aria-label="QR code for the Steam app"]').waitFor();
    const first = await dialog.locator(".steam-code-picture path").getAttribute("d");
    // A phone reads dark on white, whatever the theme.
    expect((await dialog.locator(".steam-code-picture rect").getAttribute("fill")) === "#fff" && (await dialog.locator(".steam-code-picture path").getAttribute("fill")) === "#000", "dark on white");
    await soon(async () => (await dialog.locator(".steam-code-picture path").getAttribute("d")) !== first, "a new code of Steam takes the place of the old one");
    await dialog.locator('text="Now allow it on your phone."').waitFor();
    await dialog.waitFor({ state: "detached" });
    await page.locator('.toast:has-text("Signed in as velvetfox")').waitFor();
    await page.locator('.steam-account:has-text("Signed in as velvetfox, until")').waitFor();
    await page.locator('.steam-account:has-text("28 matches can still be asked for today.")').waitFor();
    await page.click('button:has-text("Sign out")');
    await page.locator(".modal").getByRole("button", { name: "Sign out", exact: true }).click();
    await page.locator('.toast:has-text("Signed out, and Steam has ended the login")').waitFor();
    await page.locator('button:has-text("Sign in...")').waitFor();
    expect((await page.locator(".steam-account").count()) === 0, "nobody is signed in any more");
  });
  await check("steam account: closing the window stops it, and it can be started again", async () => {
    await page.click('button:has-text("Sign in...")');
    const dialog = page.locator(".modal");
    await dialog.locator('button:has-text("Show the code")').click();
    await dialog.locator(".steam-code-picture").waitFor();
    await dialog.locator('button:has-text("Cancel")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForTimeout(900);
    expect((await page.locator('.toast:has-text("cancelled")').count()) === 0 && (await page.locator(".steam-account").count()) === 0, "nobody is signed in, and nothing is complained about");
    await page.click('button:has-text("Sign in...")');
    await dialog.locator('button:has-text("Show the code")').waitFor();
    await page.keyboard.press("Escape");
  });
  await page.context().close();
  page = await openApp(browser, "?nophone&steambusy", problems);
  await check("steam account: a code nobody scans is said, and so is why nothing was asked", async () => {
    await settingsSection(page, "Match data");
    await page.locator('.toggle[aria-label="Share match data"]').click();
    await page.locator('.notice:has-text("Your Steam account plays something right now.")').waitFor();
    await page.click('button:has-text("Sign in...")');
    await page.locator('.modal button:has-text("Show the code")').click();
    await page.locator('.toast:has-text("Nobody scanned the code.")').waitFor();
    // Back at the first page of the window, to try again.
    await page.locator('.modal button:has-text("Show the code")').waitFor();
  });
  await page.context().close();

  page = await openApp(browser, "?steamaccount&steambusy", problems);
  await check("steam account: a login that is there can be ended while nothing is shared, and when Steam does not confirm it that is said", async () => {
    await settingsSection(page, "Match data");
    await page.locator('.steam-account:has-text("Signed in as")').waitFor();
    expect((await page.locator('button:has-text("Look now")').count()) === 0, "nothing is shared");
    await page.click('button:has-text("Sign out")');
    await page.locator(".modal").getByRole("button", { name: "Sign out", exact: true }).click();
    await page.locator('.toast:has-text("Steam did not confirm that the login has ended"):has-text("Authorized Devices")').waitFor();
    await page.locator(".steam-account").waitFor({ state: "detached" });
    expect((await page.locator('button:has-text("Sign in...")').count()) === 0, "and nothing more is offered");
  });
  await page.context().close();

  // ---- the library by hero ----------------------------------------------------------------
  page = await openApp(browser, "?heronames", problems);
  await check("library: the hero filter goes by the category and by the name, so effects of a hero are found as well", async () => {
    await toLibraryList(page);
    const select = page.locator('.toolbar select[aria-label="Hero"]');
    const options = (await select.locator("option").allInnerTexts()).map((t) => t.trim());
    expect(options[0] === "All heroes" && options.at(-1) === "No hero (5)", `the first and the last: ${options}`);
    expect(options.slice(1, -1).join() === "Abrams (1),Haze (3),Infernus (2),Lady Geist (2),Seven (1)", `heroes with a mod, counted: ${options}`);
    const names = async () => (await page.locator(".mod-row .row-name").allInnerTexts()).map((t) => t.trim()).sort();
    const shows = async (option, expected) => {
      await select.selectOption({ label: option });
      const now = await names();
      expect(now.join() === [...expected].sort().join(), `${option}: ${now}`);
    };
    // The whole name, and a part of it where nothing else names a hero.
    await shows("Lady Geist (2)", ["Lady Geist's Candle Smoke", "PurpleGeist_v2"]);
    await page.locator('.library-note:has-text("Showing 2 of 13.")').waitFor();
    await shows("Haze (3)", ["Noir Detective Haze", "Midnight Haze", "Haze & Infernus: matching smoke"]);
    await page.locator('.toolbar select[aria-label="Kind"]').selectOption({ label: "Effects" });
    expect((await names()).join() === "Haze & Infernus: matching smoke", "together with the kind");
    await page.locator('.toolbar select[aria-label="Kind"]').selectOption({ label: "All kinds" });
    await shows("Infernus (2)", ["Neon Infernus", "Haze & Infernus: matching smoke"]);
    // "Lady" alone is no hero.
    await shows("No hero (5)", ["Minimal Health Bars", "Jazz Club Menu Music", "hit_sounds", "Clean Minimap", "Lady in Red Tracers"]);
    await shows("Seven (1)", ["Seven: Storm Chaser"]);
    // With the last mod of the chosen hero gone, every mod is listed again.
    await page.locator(".mod-row").first().locator("button.mini.danger").click();
    await page.locator('.modal button:has-text("Remove")').last().click();
    await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 12);
    expect((await select.inputValue()) === "", "back to all heroes");
  });
  await page.context().close();

  // ---- NSFW mods in the library -----------------------------------------------------------
  page = await openApp(browser, "?nsfwmods&downloads", problems);
  await check("library: NSFW mods are listed with the others, alone, or left out, and a name can say it as well", async () => {
    await nav(page, "Mods Library");
    const names = async () => (await page.locator(".mod-card .mod-name").allInnerTexts()).map((t) => t.trim());
    const list = page.locator(".toolbar .nsfw-list");
    const button = list.locator("> button");
    const choice = (label) => list.locator(`[role="menuitemradio"]:has-text("${label}")`);
    const choose = async (label) => {
      await button.click();
      await choice(label).click();
      expect((await button.innerText()).trim() === label, `the list says "${await button.innerText()}"`);
    };
    const all = await names();
    expect((await button.innerText()).trim() === "NSFW Shown" && all.length === 10, `with the others at first: ${all}`);
    await button.click();
    const about = (await choice("NSFW Only").innerText()).replace(/\s+/g, " ");
    expect(about.includes("2 mods, nothing else, pictures blurred"), `it says how many there are: ${about}`);
    await choice("NSFW Only").click();
    const nsfw = ["Midnight Haze", "Velvet Vindicta NSFW"];
    expect((await names()).join() === nsfw.join(), `alone: ${await names()}`);
    // One of them is switched off, which is no reason to show its picture.
    const blurs = await page.locator(".mod-card .thumb-blur img").evaluateAll((all) => all.map((img) => getComputedStyle(img).filter));
    expect(blurs.length === 2 && blurs.every((f) => f.includes("blur(")) && (await page.locator(".mod-card.off").count()) === 1, `both pictures are blurred, as in the store: ${blurs}`);
    await page.locator('.library-note:has-text("Showing 2 of 10.")').waitFor();
    // It goes together with the other filters, and stays while DCMM is open.
    await page.locator('.toolbar select[aria-label="Hero"]').selectOption({ label: "Vindicta (1)" });
    expect((await names()).join() === nsfw[1], `with a hero: ${await names()}`);
    await page.locator('.toolbar select[aria-label="Hero"]').selectOption({ label: "All heroes" });
    await nav(page, "Dashboard");
    await nav(page, "Mods Library");
    expect((await names()).join() === nsfw.join() && (await button.innerText()).trim() === "NSFW Only", "still alone after a look at another page");
    // The window of a mod says which of the two it is.
    for (const [name, badge] of [[nsfw[0], "NSFW"], [nsfw[1], "NSFW?"]]) {
      await page.locator(`.mod-card .mod-name:has-text("${name}")`).click();
      const badges = (await page.locator("[role=dialog] .installed-head .badge").allInnerTexts()).map((t) => t.trim());
      expect(badges.filter((t) => t.startsWith("NSFW")).join() === badge, `${name}: ${badges}`);
      await page.keyboard.press("Escape");
      await page.locator("[role=dialog]").waitFor({ state: "detached" });
    }
    // A download has a picture as well.
    await nav(page, "Downloads");
    const row = (name) => page.locator(`.dl-row:has-text("${name}") .thumb`).first().getAttribute("class");
    expect((await row("Velvet Night Seven")).includes("thumb-blur") && !(await row("Gilded Showman Lash")).includes("thumb-blur"), `${await row("Velvet Night Seven")}, ${await row("Gilded Showman Lash")}`);
    await nav(page, "Mods Library");
    // Left out of the list only: every mod stays on.
    const enabled = async () => (await page.locator(".page-head").innerText()).match(/(\d+) mods?, (\d+) enabled/)?.[0];
    const before = await enabled();
    await choose("NSFW Hidden");
    expect((await names()).join() === all.filter((n) => !nsfw.includes(n)).join(), `left out: ${await names()}`);
    expect(!!before && (await enabled()) === before, `${before}, then ${await enabled()}`);
    await page.click('.toolbar button:has-text("Reset")');
    expect((await names()).join() === all.join() && (await button.innerText()).trim() === "NSFW Shown", "Reset lists them again");
    // Names count as the settings say.
    await settingsSection(page, "Privacy & Content");
    await page.click('[role=switch][aria-label="Treat mods that are NSFW by their name the same way"]');
    await nav(page, "Mods Library");
    await choose("NSFW Only");
    expect((await names()).join() === nsfw[0], `only the marked one: ${await names()}`);
  });
  await page.context().close();
  page = await openApp(browser, "", problems);
  await check("library: without NSFW mods there is no list for them", async () => {
    await nav(page, "Mods Library");
    await page.locator(".mod-card").first().waitFor();
    expect((await page.locator(".toolbar .nsfw-list").count()) === 0, "nothing to choose");
  });
  await page.context().close();

  // ---- a hero's other mods ----------------------------------------------------------------
  page = await openApp(browser, "?heromods", problems);
  await check("hero skins: a hero's mods that are no skins are listed with it and switched on their own; a hero with only such mods has a card", async () => {
    await nav(page, "Hero Skins");
    const haze = page.locator('.hero-card:has-text("Haze")');
    expect((await haze.innerText()).includes("1 other mod"), await haze.innerText());
    await haze.click();
    const modal = page.locator(".modal");
    const voice = modal.locator('.hero-others li:has-text("Haze Noir Voice Lines")');
    expect((await voice.innerText()).includes("Sounds"), "says what kind of mod it is");
    const before = (await modal.locator(".skin-options button.active").innerText()).trim();
    await voice.locator('.toggle[aria-label="Use Haze Noir Voice Lines"]').click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Use Haze Noir Voice Lines"]')?.getAttribute("aria-checked") === "false");
    expect((await modal.locator(".skin-options button.active").innerText()).trim() === before, "the skin stays as it was");
    // Picking another skin leaves the voice lines alone.
    await modal.locator(".skin-options button:not(.active, .preview-open)").filter({ hasNotText: "Default look" }).first().click();
    await page.click('.modal button:has-text("Only the new one")');
    await page.waitForFunction((b) => document.querySelector(".skin-options button.active")?.textContent?.trim() !== b, before);
    expect((await voice.locator(".toggle").getAttribute("aria-checked")) === "false", "still off");
    await modal.locator('button:has-text("Done")').click();
    const lash = page.locator('.hero-card:has-text("Lash")');
    expect((await lash.innerText()).includes("Default look") && !(await lash.innerText()).includes("skin"), await lash.innerText());
    await lash.click();
    await modal.locator('p:has-text("No skin for Lash is installed")').waitFor();
    expect(await modal.locator(".skin-options").isHidden(), "no list of skins without skins");
    await modal.locator('.hero-others li:has-text("Lash Ground Slam Sparks"):has-text("Effects")').waitFor();
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("hero skins: each skin is a switch; a second one asks first, and what clashes is said and can be turned round", async () => {
    await nav(page, "Hero Skins");
    const card = page.locator('.hero-card:has-text("Haze")');
    expect((await card.locator('.badge:has-text("clash")').count()) === 0, "one skin is on");
    await card.click();
    const modal = page.locator('.modal:has(h2:text-is("Haze · skins"))');
    const first = (await modal.locator('.skin-options button[aria-pressed="true"] strong').innerText()).trim();
    const off = modal.locator('.skin-options button[aria-pressed="false"]').first();
    const second = (await off.locator("strong").innerText()).trim();
    await off.click();
    const question = page.locator('.modal:has(h2:text-is("Two skins for Haze"))');
    await question.locator('button:has-text("Use both")').click();
    await page.waitForFunction(() => document.querySelectorAll('.skin-options button[aria-pressed="true"]').length === 2);
    const clash = modal.locator(".notice");
    await clash.filter({ hasText: `"${second}" and "${first}" both change 27 files. There the game shows "${second}".` }).waitFor();
    await clash.locator('button:has-text("Show the other one")').click();
    await clash.filter({ hasText: `There the game shows "${first}".` }).waitFor();
    await modal.locator('button:has-text("Done")').click();
    expect((await card.innerText()).includes("+ 1 more"), "the card names both");
    await card.locator('.badge:has-text("clash")').waitFor();
    // One off again: no question for that, and nothing clashes any more.
    await card.click();
    await modal.locator(`.skin-options button[aria-pressed="true"]:has-text("${second}")`).click();
    await page.waitForFunction(() => document.querySelectorAll('.skin-options button[aria-pressed="true"]').length === 1);
    expect((await clash.count()) === 0 && (await question.count()) === 0, "nothing to say");
    // The default look switches all of them off.
    await modal.locator('.skin-options button:has-text("Default look")').click();
    await page.waitForFunction(() => document.querySelectorAll('.skin-options button[aria-pressed="true"]').length === 0);
    await modal.locator('button:has-text("Done")').click();
  });
  await check("hero skins: with several skins per hero switched off, picking a skin replaces the one before without a question", async () => {
    await settingsSection(page, "Mods");
    const allow = page.locator('.toggle[aria-label="Allow several skins per hero"]');
    expect((await allow.getAttribute("aria-checked")) === "true", "on unless told otherwise");
    await allow.click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Allow several skins per hero"]')?.getAttribute("aria-checked") === "false");
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    const modal = page.locator('.modal:has(h2:text-is("Haze · choose a skin"))');
    const skins = modal.locator(".skin-options button:not(.preview-open)").filter({ hasNotText: "Default look" });
    for (const at of [0, 1]) {
      const name = (await skins.nth(at).locator("strong").innerText()).trim();
      await skins.nth(at).click();
      await page.waitForFunction((n) => document.querySelector(".skin-options button.active")?.textContent?.includes(n), name);
      expect((await modal.locator(".skin-options button.active").count()) === 1, "one at a time");
    }
    expect((await page.locator('.modal:has-text("Only the new one")').count()) === 0, "nothing asks");
  });
  await page.context().close();

  page = await openApp(browser, "?skinparts", problems);
  await check("two skins: when they change different files, that is said, and nothing has to be chosen", async () => {
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    await page.locator('.skin-options button[aria-pressed="false"]').first().click();
    const question = page.locator('.modal:has(h2:text-is("Two skins for Haze"))');
    await question.locator('.notice-info:has-text("change different files, so nothing should get lost")').waitFor();
    expect((await question.locator('[role="radio"]').count()) === 0, "nothing to choose");
    await question.locator('button:has-text("Use both")').click();
    await page.waitForFunction(() => document.querySelectorAll('.skin-options button[aria-pressed="true"]').length === 2);
  });
  await page.context().close();

  page = await openApp(browser, "?skininside", problems);
  await check("two skins: a skin of which nothing would be left to see is named", async () => {
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    const first = (await page.locator('.skin-options button[aria-pressed="true"] strong').innerText()).trim();
    await page.locator('.skin-options button[aria-pressed="false"]').first().click();
    const question = page.locator('.modal:has(h2:text-is("Two skins for Haze"))');
    await question.locator(".skin-covered").filter({ hasText: `Nothing of "${first}" would be left to see then` }).waitFor();
    await question.locator('[role="radio"]').filter({ hasText: first }).click();
    await question.locator(".skin-covered").waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await question.waitFor({ state: "detached" });
    expect((await page.locator('.skin-options button[aria-pressed="true"]').count()) === 1, "Escape changes nothing");
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("hero skins: a shuffle puts another of the ticked skins on at every modded launch, and ends when one skin is left", async () => {
    await nav(page, "Hero Skins");
    const card = page.locator('.hero-card:has-text("Haze")');
    await card.click();
    const modal = page.locator(".modal");
    const before = (await modal.locator(".skin-options button.active strong").innerText()).trim();
    await modal.locator('.toggle[aria-label="Shuffle the skins of Haze at every launch"]').click();
    await page.waitForFunction(() => document.querySelectorAll(".shuffle-tick input:checked").length === 2);
    await modal.locator('button:has-text("Done")').click();
    expect((await card.innerText()).includes("shuffle"), "the card says so");
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.launch-step[data-step="apply"][data-state="done"]');
    const detail = await page.locator('.launch-step[data-step="apply"] .launch-detail').innerText();
    expect(detail.includes("shuffled Haze: ") && !detail.includes(before), `the apply step says "${detail}"`);
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 20_000 });
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector('.titlebar button:has-text("Launch modded")');
    await card.click();
    const after = (await modal.locator(".skin-options button.active strong").innerText()).trim();
    expect(after !== before, `another skin is on: ${after}`);
    // One skin is no shuffle.
    await modal.locator(".shuffle-tick input:checked").first().click();
    await page.waitForSelector('.toast:has-text("A shuffle needs two looks to choose from")');
    await page.waitForFunction(() => document.querySelectorAll(".shuffle-tick").length === 0);
    expect((await modal.locator('.toggle[aria-label="Shuffle the skins of Haze at every launch"]').getAttribute("aria-checked")) === "false", "the switch is off again");
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("hero skins: all heroes shuffle with one button, and Deadlock's own look can take its turn", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Shuffle")');
    const all = page.locator('.modal:has-text("Shuffle skins")');
    const row = (hero) => all.locator(".shuffle-heroes li").filter({ hasText: hero });
    const isShuffled = async (hero) => (await row(hero).locator(".toggle").getAttribute("aria-checked")) === "true";
    expect(await row("Seven").locator(".toggle").isDisabled(), "one skin alone cannot take turns");
    await all.locator('button:has-text("All heroes")').click();
    await row("Haze").locator(':text("2 skins take turns")').waitFor();
    expect(!(await isShuffled("Seven")), "a hero with one skin is left out");
    // With the own look every hero with a skin can take part.
    await all.locator('.confirm-tick:has-text("own look") input').check();
    await row("Haze").locator(':text("2 skins and the own look take turns")').waitFor();
    await row("Seven").locator(".toggle").click();
    await row("Seven").locator(':text("1 skin and the own look take turns")').waitFor();
    await all.locator('button:has-text("None")').click();
    await page.waitForFunction(() => document.querySelectorAll('.shuffle-heroes .toggle[aria-checked="true"]').length === 0);
    await row("Seven").locator(".toggle").click();
    await row("Seven").locator(':text("and the own look")').waitFor();
    await all.locator('button:has-text("Done")').click();
    await all.waitFor({ state: "detached" });
    // The hero's window has the same: the default look is ticked, and the switch ends it.
    const card = page.locator('.hero-card:has-text("Seven")');
    expect((await card.innerText()).includes("shuffle"), "the card says so");
    await card.click();
    const modal = page.locator(".modal");
    expect(await modal.locator('.shuffle-tick input[aria-label="The default look takes part in the shuffle"]').isChecked(), "the default look takes part");
    await modal.locator('button:has-text("Done")').click();
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.launch-step[data-step="apply"][data-state="done"]');
    const detail = await page.locator('.launch-step[data-step="apply"] .launch-detail').innerText();
    expect(detail.includes("shuffled Seven: Deadlock's own look"), `the apply step says "${detail}"`);
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 20_000 });
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector('.titlebar button:has-text("Launch modded")');
    await card.click();
    expect((await modal.locator(".skin-options button.active strong").innerText()).trim() === "Default look", "the own look is on now");
    await modal.locator('.toggle[aria-label="Shuffle the skins of Seven at every launch"]').click();
    await page.waitForFunction(() => document.querySelectorAll(".shuffle-tick").length === 0);
  });
  await page.context().close();

  // ---- what a mod needs -------------------------------------------------------------------
  page = await openApp(browser, "?needs", problems);
  const stateOf = (name) => page.locator(".mod-row").filter({ hasText: name }).locator(".toggle").getAttribute("aria-checked");
  const switchOn = (name) => page.locator(`.toggle[aria-label="Enable ${name}"]`).click();
  await check("needs: switching a mod on asks about one it needs that is off: both, only this one, or neither", async () => {
    await toLibraryList(page);
    await switchOn("Minimal Health Bars");
    const question = page.locator(".modal").filter({ hasText: '"Minimal Health Bars" needs another mod' });
    await question.getByText('"Clean Minimap" is in your library, but switched off.').waitFor();
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    expect((await stateOf("Minimal Health Bars")) === "false", "Cancel changes nothing");
    await switchOn("Minimal Health Bars");
    await question.locator('button:has-text("Only this one")').click();
    await page.waitForSelector('.toggle[aria-label="Disable Minimal Health Bars"]');
    expect((await stateOf("Clean Minimap")) === "false", "the other one stays off");
    await page.click('.toggle[aria-label="Disable Minimal Health Bars"]');
    await page.waitForSelector('.toggle[aria-label="Enable Minimal Health Bars"]');
    await switchOn("Minimal Health Bars");
    await question.locator('button:has-text("Enable both")').click();
    await page.waitForSelector('.toggle[aria-label="Disable Minimal Health Bars"]');
    expect((await stateOf("Clean Minimap")) === "true", "both are on");
  });
  await check("needs: a mod's window lists what it needs, with a button to switch it on or to look at it", async () => {
    await page.click('.toggle[aria-label="Disable Clean Minimap"]');
    await page.waitForSelector('.toggle[aria-label="Enable Clean Minimap"]');
    await page.locator(".mod-row").filter({ hasText: "Minimal Health Bars" }).locator(".row-name").click();
    const list = page.locator('section[aria-label="Other mods it needs"]');
    await list.locator('.badge:has-text("Switched off")').waitFor();
    await list.locator('button:has-text("Enable")').click();
    await list.locator('.badge:has-text("On")').waitFor();
    await page.keyboard.press("Escape");
    await list.waitFor({ state: "detached" });
    // One that is not in the library opens its page in the store.
    await switchOn("Jazz Club Menu Music");
    const question = page.locator(".modal").filter({ hasText: '"Jazz Club Menu Music" needs another mod' });
    await question.getByText('"A mod that is not installed" is not in your library.').waitFor();
    await question.locator('button:has-text("Look at it")').click();
    await page.waitForSelector(".gb-details");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    expect((await stateOf("Jazz Club Menu Music")) === "false", "looking at the other one leaves it off");
  });
  await check("needs: the question can be turned off where it is asked, and is a setting", async () => {
    await switchOn("Jazz Club Menu Music");
    const question = page.locator(".modal").filter({ hasText: '"Jazz Club Menu Music" needs another mod' });
    await question.locator(".confirm-tick input").check();
    await question.locator('button:has-text("Enable anyway")').click();
    await page.waitForSelector('.toggle[aria-label="Disable Jazz Club Menu Music"]');
    await page.click('.toggle[aria-label="Disable Jazz Club Menu Music"]');
    await page.waitForSelector('.toggle[aria-label="Enable Jazz Club Menu Music"]');
    await switchOn("Jazz Club Menu Music");
    await page.waitForSelector('.toggle[aria-label="Disable Jazz Club Menu Music"]');
    await settingsSection(page, "Mods");
    const setting = page.locator('.toggle[aria-label="Say when a mod needs another one"]');
    expect((await setting.getAttribute("aria-checked")) === "false", "the setting is off now");
    await setting.click();
  });
  await check("needs: a mod from the store that needs another one says so when it is there", async () => {
    await nav(page, "Mods Store");
    await storeCards(page);
    // Every fourth page of the preview needs two others, one of which is there.
    await page.fill('input[aria-label="Search GameBanana"]', "gamebanana.com/mods/5012");
    await page.press('input[aria-label="Search GameBanana"]', "Enter");
    await page.locator(PLAIN_FILE_INSTALL).first().click();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    const message = page.locator(".toast").filter({ hasText: 'needs "A mod that is not installed", which you do not have.' });
    await message.waitFor({ timeout: 40_000 });
    await message.locator('button:has-text("Look at it")').click();
    await page.waitForSelector(".gb-details");
    await page.keyboard.press("Escape");
  });
  await page.context().close();

  // ---- a mod by its number or address ------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("search: a mod is found by its number or address on GameBanana, in the library and in the store", async () => {
    await toLibraryList(page);
    const field = page.locator('input[aria-label="Search installed mods"]');
    for (const text of ["7003", "https://gamebanana.com/mods/7003", "gamebanana.com/mods/7003?tab=1"]) {
      await field.fill(text);
      await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 1);
      expect((await rowNames())[0] === "Brass Automaton Abrams", `"${text}" finds the mod`);
    }
    await field.fill("https://gamebanana.com/sounds/7003");
    await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 0);
    await field.fill("");
    await nav(page, "Mods Store");
    await storeCards(page);
    const store = page.locator('input[aria-label="Search GameBanana"]');
    await store.fill("https://gamebanana.com/mods/5012");
    const notice = page.locator('.notice:has-text("That names one page on GameBanana: mod 5012.")');
    await notice.waitFor();
    await notice.locator('button:has-text("Open it")').click();
    await page.waitForSelector(".gb-details");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".gb-details", { state: "detached" });
    await store.press("Enter");
    await page.waitForSelector(".gb-details");
    await page.keyboard.press("Escape");
    // GameBanana has mods for other games, and an address can name any of them.
    await store.fill("https://gamebanana.com/mods/999001");
    await page.locator('.notice:has-text("mod 999001") button:has-text("Open it")').click();
    await page.waitForSelector('.mod-notice[data-kind="otherGame"]:has-text("This is for Another Game, not for Deadlock.")');
    const other = page.locator(".gb-details");
    expect((await other.locator(".mod-notice").count()) === 1 && (await other.locator(".file-row").count()) > 0, "that is all there is to say, and the files are listed");
    expect((await other.locator('.file-row button, .file-pick-bar, button:has-text("favorites")').count()) === 0, "nothing to install, tick or keep");
    await page.keyboard.press("Escape");
    await store.fill("");
    await notice.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- listening to sounds ----------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("listen: a sound mod's clip plays from its card, one at a time, with the time that has passed", async () => {
    await nav(page, "Mods Store");
    await storeCards(page);
    await page.fill('input[aria-label="Search GameBanana"]', "Hit Sounds");
    await page.waitForFunction(() => document.querySelectorAll(".mod-grid .mod-card .listen").length >= 2 && [...document.querySelectorAll(".mod-grid .mod-card")].every((c) => c.textContent?.includes("Hit Sounds")));
    const buttons = page.locator(".mod-grid .mod-card .listen");
    await buttons.nth(0).click();
    await page.waitForFunction(() => /^0:0[1-3] \/ 0:03$/.test(document.querySelector(".listen.on .listen-time")?.textContent ?? ""));
    expect((await buttons.nth(0).getAttribute("aria-label")).startsWith("Pause "), "the button pauses now");
    await buttons.nth(0).click();
    await page.waitForSelector('.listen.on[aria-label^="Listen to "]');
    const paused = await page.locator(".listen.on .listen-time").innerText();
    await buttons.nth(1).click();
    await page.waitForSelector('.listen.on[aria-label^="Pause "]');
    expect((await page.locator(".listen.on").count()) === 1 && (await buttons.nth(0).innerText()).trim() === "", `the first one (at ${paused}) ends when another starts`);
    // It ends by itself, and a card that goes away takes its sound along.
    await page.waitForFunction(() => document.querySelectorAll(".listen.on").length === 0, null, { timeout: 15_000 });
    await buttons.nth(0).click();
    await page.waitForSelector('.listen.on[aria-label^="Pause "]');
    await nav(page, "Mods Library");
    await nav(page, "Mods Store");
    await buttons.first().waitFor();
    expect((await page.locator(".listen.on").count()) === 0, "nothing plays any more");
  });
  await check("listen: a sound mod of the library plays the clip of its page, in the grid and in the list", async () => {
    await nav(page, "Mods Library");
    await page.click('.view-toggle button[aria-label="Grid view"]');
    const listen = page.locator('.listen[aria-label="Listen to Jazz Club Menu Music"]');
    await listen.click();
    await page.waitForSelector('.listen[aria-label="Pause Jazz Club Menu Music"]');
    await toLibraryList(page);
    await listen.waitFor();
    expect((await page.locator(".listen").count()) === 1, "only the sound mod with a page has the button");
    await listen.click();
    await page.click('.listen[aria-label="Pause Jazz Club Menu Music"]');
    await listen.waitFor();
  });
  await page.context().close();

  // ---- sharing a profile ----------------------------------------------------------------
  // Text that is no profile code logs one error; that line is expected.
  const shareLogged = withRefusals();
  page = await openApp(browser, "", shareLogged);
  await check("share: a profile's code can be copied or saved as a file; a shared profile is previewed and imported as a new profile, and what is missing is looked up", async () => {
    await page.click(".profile-button");
    await page.click('.menu button:has-text("Share")');
    const share = page.locator('.modal:has-text("Share")');
    await share.locator("textarea.share-code").waitFor();
    expect((await share.locator("textarea.share-code").inputValue()).startsWith("DCMM1."), "a code is shown");
    expect((await share.innerText()).includes("not come from GameBanana"), "mods that cannot be shared are named");
    await nextPickGlobal(["C:\\Exports"]);
    await share.locator('button:has-text("Save as a file")').click();
    await page.waitForSelector('.toast:has-text(".dcmm-profile.json")');
    await share.locator('button:has-text("Copy the code")').click();
    await page.waitForSelector('.toast:has-text("Profile code copied")');
    await page.keyboard.press("Escape");
    await share.waitFor({ state: "detached" });

    await page.click(".profile-button");
    await page.click('.menu button:has-text("Import a shared profile")');
    const dialog = page.locator('.modal:has-text("Import a shared profile")');
    await dialog.locator("textarea").fill("just some words");
    await dialog.locator('button:has-text("Continue")').click();
    await page.waitForSelector('.toast:has-text("not a profile code")');
    await dialog.locator("textarea").fill("DCMM1.abc");
    await dialog.locator('button:has-text("Continue")').click();
    await dialog.locator(".share-mods li").first().waitFor();
    const rows = await dialog.locator(".share-mods li").allInnerTexts();
    expect(rows.length === 3 && rows.filter((r) => r.includes("in your library")).length === 1 && rows.filter((r) => r.includes("to download")).length === 2, rows.join(" | "));
    expect((await dialog.locator('input[aria-label="Name of the new profile"]').inputValue()) === "Friday night", "the shared name is suggested");
    await dialog.locator('input[aria-label="Name of the new profile"]').fill("Friday");
    await dialog.locator('button:has-text("Import")').click();
    const done = page.locator('.modal:has-text("Profile imported")');
    await done.waitFor({ timeout: 15_000 });
    const said = await done.innerText();
    expect(said.includes("Friday") && said.includes("1 mod was in your library already"), said);
    // Each missing mod is either downloading or listed to look at.
    const toOpen = await done.locator(".backup-list li").count();
    const downloading = Number(said.match(/(\d+) mods? (?:is|are) downloading/)?.[1] ?? 0);
    expect(toOpen + downloading === 2, `${downloading} downloading and ${toOpen} to look at: ${said}`);
    await done.locator('button:has-text("Done")').click();
    expect((await page.locator(".profile-button").innerText()).includes("Friday"), "the new profile is the active one");
  });
  await page.context().close();
  const noCode = (line) => line.startsWith("[console]") && line.includes("not a profile code");
  expect(shareLogged.filter(noCode).length === 1, `the refused text should be logged once: ${shareLogged.join(" / ")}`);
  problems.push(...shareLogged.filter((line) => !noCode(line)));

  // ---- the command library of the autoexec editor ---------------------------------------
  page = await openApp(browser, "", problems);
  await check("autoexec: the command library adds a command with a value, shows what the file sets, and changes or removes that line", async () => {
    await nav(page, "Autoexec Config");
    const library = page.locator(".command-library");
    await library.locator(".command-row").first().waitFor();
    const editor = () => page.inputValue("textarea.editor");
    const row = (name) => library.locator(`.command-row[data-command="${name}"]`);
    await page.waitForFunction(() => /checked against your game, version 6942/.test(document.querySelector(".command-head")?.textContent ?? ""));
    const head = await library.locator(".command-head").innerText();
    const total = Number(head.match(/(\d+) commands/)?.[1] ?? 0);
    expect(total >= 70 && (await library.locator(".command-row").count()) === total, `the head counts ${total} commands: ${head}`);
    // The file's own few commands are asked about by themselves.
    const asked = (await page.evaluate(() => window.__dcmmPreview.consoleQueries)).filter((names) => names.length > 20);
    expect(asked.length === 1 && asked[0].length === total, `the game is asked once about every command: ${asked.map((a) => a.length)}`);

    // The file sets fps_max already: the row shows its value, and changing it rewrites that line.
    expect((await row("fps_max").getAttribute("class")).includes("in-file") && (await row("fps_max").locator("input").inputValue()) === "240", "the row shows the file's value");
    expect((await row("fps_max").innerText()).includes("Also in the game's settings") && (await row("rate").innerText()).includes("console only"), "a row says whether the game's own settings have it");
    await row("fps_max").locator("input").fill("165");
    expect((await editor()) === '// my settings\nfps_max 165\nbind "F5" "toggleconsole"', `the line is changed in place: ${await editor()}`);
    await page.locator(".unsaved").waitFor();

    // Search, choose a value, add: a new line at the end; changing it again changes that line.
    await library.locator('input[type="search"]').fill("ping hud");
    await row("cl_hud_telemetry_ping_show").waitFor();
    expect((await row("fps_max").count()) === 0, "the search narrows the list");
    await row("cl_hud_telemetry_ping_show").locator("select").selectOption("1");
    expect(!(await editor()).includes("cl_hud_telemetry_ping_show"), "choosing a value adds nothing yet");
    await row("cl_hud_telemetry_ping_show").locator('button:has-text("Add")').click();
    expect((await editor()).endsWith("\ncl_hud_telemetry_ping_show 1"), `Add puts the line at the end: ${await editor()}`);
    await row("cl_hud_telemetry_ping_show").locator("select").selectOption("2");
    expect((await editor()).endsWith("\ncl_hud_telemetry_ping_show 2") && (await editor()).split("cl_hud_telemetry_ping_show").length === 2, "a second choice changes the same line");

    // A kind of command; a switch.
    await library.locator('input[type="search"]').fill("");
    await library.locator('.command-cats .chip:has-text("Sound and voice")').click();
    const sound = await library.locator(".command-row").count();
    expect(sound > 3 && sound < 12 && (await row("snd_musicvolume").count()) === 1 && (await row("fps_max").count()) === 0, `${sound} sound commands`);
    await row("snd_mute_losefocus").locator('button:has-text("Add")').click();
    expect((await editor()).endsWith("\nsnd_mute_losefocus 0"), "a switch that starts off is written as 0");
    await row("snd_mute_losefocus").locator(".toggle").click();
    expect((await editor()).endsWith("\nsnd_mute_losefocus 1"), "switching it on rewrites the line");

    // Only what the game's settings screen lacks.
    await library.locator('.command-cats .chip:has-text("Console only")').click();
    const consoleOnly = await library.locator(".command-row").count();
    expect(consoleOnly >= 10 && consoleOnly === (await library.locator('.command-row:has-text("console only")').count()) && (await row("fps_max").count()) === 0, `${consoleOnly} console-only commands`);

    // What is in the file; taking one out leaves the other lines alone.
    await library.locator('.command-cats .chip:has-text("In your file (3)")').click();
    expect((await library.locator(".command-row").count()) === 3, "three of the library's commands are in the text");
    await row("fps_max").locator('button[aria-label="Remove fps_max from your file"]').click();
    expect((await editor()) === '// my settings\nbind "F5" "toggleconsole"\ncl_hud_telemetry_ping_show 2\nsnd_mute_losefocus 1', `only its line is gone: ${await editor()}`);
    await library.locator('.command-cats .chip:has-text("In your file (2)")').waitFor();

    // Saved like anything typed.
    await page.click(".page-head button.btn-primary");
    // The button is also disabled while it saves: wait for the note to go.
    await page.locator(".unsaved").waitFor({ state: "detached" });
    expect(await page.locator(".page-head button.btn-primary").isDisabled(), "nothing is left to save");
    await nav(page, "Dashboard");
    await nav(page, "Autoexec Config");
    expect((await editor()).endsWith("snd_mute_losefocus 1"), "the saved text came back");
  });
  await page.context().close();

  page = await openApp(browser, "?oldgame", problems);
  await check("autoexec: a line shared with other commands is left alone, a value DCMM does not know is named, and commands the installed game lacks are marked", async () => {
    await nav(page, "Autoexec Config");
    const library = page.locator(".command-library");
    const editor = () => page.inputValue("textarea.editor");
    const row = (name) => library.locator(`.command-row[data-command="${name}"]`);
    await page.waitForFunction(() => /version 6916: 2 not in it/.test(document.querySelector(".command-head")?.textContent ?? ""));
    expect((await row("zoom_sensitivity_ratio").innerText()).includes("not in your game") && !(await row("sensitivity").innerText()).includes("not in your game"), "only the missing commands are marked");

    await page.fill("textarea.editor", 'fps_max 144; rate 786432 // both\n  cl_hud_telemetry_ping_show 7 // my card\nSENSITIVITY "2.5"\nfps_max_ui');
    // Two commands on one line: the line stays, the new value goes below it, where it wins.
    expect((await row("rate").locator("input").inputValue()) === "786432", "a value on a shared line is read");
    await row("rate").locator("input").fill("1000000");
    expect((await editor()).startsWith("fps_max 144; rate 786432 // both\n") && (await editor()).endsWith("\nrate 1000000"), `the shared line is left alone: ${await editor()}`);
    expect((await row("rate").locator("input").inputValue()) === "1000000", "the row shows the value that wins");
    // A value that is none of the choices is named; choosing one replaces it, comment and indentation kept.
    expect((await row("cl_hud_telemetry_ping_show").innerText()).includes("Your file sets it to 7"), "the unknown value is named");
    await row("cl_hud_telemetry_ping_show").locator("select").selectOption("2");
    expect((await editor()).includes("\n  cl_hud_telemetry_ping_show 2 // my card\n"), `the line keeps its comment: ${await editor()}`);
    // Upper case and quotes are understood; a bare name sets nothing.
    expect((await row("sensitivity").locator("input").inputValue()) === "2.5", "a quoted value under another spelling is read");
    expect(!(await row("fps_max_ui").getAttribute("class")).includes("in-file"), "a name without a value is not a setting");
    // Half-typed numbers wait; a number outside the game's range is said.
    await row("sensitivity").locator("input").fill("");
    expect((await editor()).includes('SENSITIVITY "2.5"'), "an empty field changes nothing");
    await row("sensitivity").locator("input").fill("9");
    expect((await editor()).includes("\nsensitivity 9\n") && (await row("sensitivity").innerText()).includes("The game's range is 0.05 to 8"), "outside the range is written and said");
    // Taking out one of two commands keeps the other and the comment.
    await row("fps_max").locator('button[aria-label="Remove fps_max from your file"]').click();
    expect((await editor()).startsWith("rate 786432 // both\n"), `the other command stays: ${await editor()}`);
  });
  await page.context().close();

  page = await openApp(browser, "?nodlls", problems);
  await check("autoexec: when the game's files cannot be read the library is offered without the check", async () => {
    await nav(page, "Autoexec Config");
    const library = page.locator(".command-library");
    await library.locator(".command-row").first().waitFor();
    await page.waitForFunction(() => window.__dcmmPreview.consoleQueries.some((names) => names.length > 20));
    await page.waitForTimeout(300);
    const head = await library.locator(".command-head").innerText();
    expect(/\d+ commands/.test(head) && !head.includes("checked") && (await library.locator(".badge-warning").count()) === 0, `nothing is claimed: ${head}`);
  });
  await page.context().close();

  // ---- a background picture -------------------------------------------------------------
  // A refused link logs one error each; those lines are expected.
  const backdropLogged = withRefusals();
  page = await openApp(browser, "", backdropLogged);
  await check("themes: a picture of your own goes behind the pages; strength, blur and the bars can be set; a link is fetched once; it can be removed", async () => {
    await nav(page, "Themes");
    const part = page.locator(".backdrop-settings");
    await part.waitFor();
    const state = () =>
      page.evaluate(() => {
        const layer = document.querySelector(".app-backdrop .backdrop-picture");
        const style = layer ? getComputedStyle(layer) : null;
        return {
          mark: document.documentElement.dataset.backdrop,
          image: style ? style.backgroundImage.slice(0, 32) : null,
          opacity: style ? Number(style.opacity) : null,
          filter: style ? style.filter : null,
          pattern: getComputedStyle(document.querySelector(".app-body"), "::before").display,
          sidebar: getComputedStyle(document.querySelector(".sidebar")).backgroundColor,
          saved: window.__dcmmPreview.backdrop(),
        };
      });
    const size = (dataUrl) =>
      page.evaluate(
        (src) =>
          new Promise((resolve) => {
            const image = new Image();
            image.onload = () => resolve([image.naturalWidth, image.naturalHeight]);
            image.onerror = () => resolve(null);
            image.src = src;
          }),
        dataUrl,
      );
    let now = await state();
    expect(now.mark === "off" && now.image === null && now.pattern !== "none" && now.saved === null, `no picture at first: ${JSON.stringify(now).slice(0, 200)}`);
    expect((await part.locator('input[type="range"]').count()) === 0, "no options without a picture");

    // A picked file: drawn as a JPEG no larger than 2560 pixels, kept, and shown behind the pages.
    const big = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      canvas.width = 3840;
      canvas.height = 1080;
      const context = canvas.getContext("2d");
      context.fillStyle = "#2a6f4f";
      context.fillRect(0, 0, 3840, 1080);
      return canvas.toDataURL("image/png").split(",")[1];
    });
    await part.locator('input[type="file"]').setInputFiles({ name: "valley.png", mimeType: "image/png", buffer: Buffer.from(big, "base64") });
    await page.waitForSelector('.toast:has-text("Background picture set")');
    now = await state();
    expect(now.mark === "page" && now.image.startsWith('url("data:image/jpeg;base64,') && now.pattern === "none", `the picture is shown and the pattern hidden: ${JSON.stringify({ ...now, saved: null })}`);
    expect(now.saved?.startsWith("data:image/jpeg;base64,") && JSON.stringify(await size(now.saved)) === "[2560,720]", `kept as a smaller JPEG: ${JSON.stringify(await size(now.saved))}`);
    expect(now.opacity === 0.35 && now.filter === "blur(4px)" && !now.sidebar.includes("/") && !now.sidebar.startsWith("rgba"), `the defaults: ${now.opacity} ${now.filter} ${now.sidebar}`);
    expect((await part.locator(".backdrop-preview .backdrop-picture").count()) === 1, "the preview shows it");

    // Strength, blur, and the bars.
    await part.locator('input[aria-label="Strength of the background picture"]').fill("80");
    await part.locator('input[aria-label="Blur of the background picture"]').fill("0");
    await part.locator('.field:has-text("Also behind the sidebar and the bars") .toggle').click();
    now = await state();
    expect(now.opacity === 0.8 && now.filter === "none" && now.mark === "all", `the options apply at once: ${now.opacity} ${now.filter} ${now.mark}`);
    expect(/rgba|\/ 0\.|color\(/.test(now.sidebar), `the sidebar lets the picture through: ${now.sidebar}`);
    const kept = await page.evaluate(() => JSON.parse(window.localStorage.getItem(Object.keys(window.localStorage).find((k) => k.endsWith("backdrop")))));
    expect(kept.strength === 80 && kept.blur === 0 && kept.bars === true, `the options are remembered: ${JSON.stringify(kept)}`);

    // From a link: refused ones say why and change nothing; a good one replaces the picture.
    const before = now.saved;
    await part.locator('button:has-text("From a link")').click();
    const linkBox = part.locator('input[aria-label="Link to a picture"]');
    for (const [link, says] of [
      ["http://pictures.example.org/sky.png", "has to start with https://"],
      ["https://pictures.example.org/gallery/sky", "does not lead to a picture"],
      ["https://down.example.org/sky.png", "the site did not answer"],
    ]) {
      await linkBox.fill(link);
      await part.locator('button:has-text("Fetch")').click();
      await page.waitForSelector(`.toast:has-text("${says}")`);
    }
    expect((await state()).saved === before && (await linkBox.count()) === 1, "a refused link changes nothing and can be corrected");
    await linkBox.fill("https://pictures.example.org/sky.png");
    await part.locator('button:has-text("Fetch")').click();
    await linkBox.waitFor({ state: "detached" });
    now = await state();
    expect(now.saved !== before && JSON.stringify(await size(now.saved)) === "[2560,32]", `the fetched picture is kept, made smaller: ${JSON.stringify(await size(now.saved))}`);

    // Away and back: still there. Removed: the pattern is back.
    await nav(page, "Dashboard");
    expect((await state()).mark === "all", "the picture stays on other pages");
    await nav(page, "Themes");
    await part.locator('button:has-text("Remove")').click();
    await page.waitForSelector('.toast:has-text("Background picture removed")');
    now = await state();
    expect(now.mark === "off" && now.image === null && now.saved === null && now.pattern !== "none", `removed: ${JSON.stringify(now).slice(0, 200)}`);
    expect((await part.locator('input[type="range"]').count()) === 0 && (await part.locator(".backdrop-preview").innerText()).includes("No picture"), "the options are gone with it");

    // A file that is no picture is refused.
    await part.locator('input[type="file"]').setInputFiles({ name: "notes.png", mimeType: "image/png", buffer: Buffer.from("these are words, not a picture") });
    await page.waitForSelector('.toast:has-text("not a picture DCMM can read")');
    expect((await state()).mark === "off", "nothing is shown for it");
  });
  await page.context().close();
  const refusedPicture = (line) => line.startsWith("[console]") && /backdrop-(fetch|set)/.test(line);
  expect(backdropLogged.filter(refusedPicture).length === 4, `four refusals should be logged: ${backdropLogged.join(" / ")}`);
  problems.push(...backdropLogged.filter((line) => !refusedPicture(line)));

  page = await openApp(browser, "?backdrop", problems);
  await check("themes: a saved background picture is shown from the start, with the options as they were left", async () => {
    await page.waitForSelector(".app-backdrop .backdrop-picture");
    const mark = await page.evaluate(() => document.documentElement.dataset.backdrop);
    expect(mark === "page", `shown behind the pages: ${mark}`);
    await nav(page, "Themes");
    expect((await page.locator(".backdrop-settings .backdrop-preview .backdrop-picture").count()) === 1 && (await page.locator('.backdrop-settings button:has-text("Choose another picture")').count()) === 1, "the settings show the saved picture");
  });
  await page.context().close();

  // ---- keyboard shortcuts and zoom ------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("shortcuts: keys open the pages, zoom the window and start the game; while a dialog is open only the window's keys work", async () => {
    const active = async () => (await page.locator(".nav-item.active").innerText()).trim();
    const zoom = () => page.evaluate(() => document.documentElement.style.zoom || "1");
    for (const [keys, name] of [
      ["Control+3", "Mods Library"],
      ["Control+4", "Mods Store"],
      ["Control+8", "Stats"],
      ["Control+Comma", "Settings"],
      ["Control+1", "Dashboard"],
    ]) {
      await page.keyboard.press(keys);
      await page.waitForFunction((n) => document.querySelector(".nav-item.active")?.textContent?.includes(n), name);
    }
    // A key alone, or with Shift, is typing: nothing happens.
    await page.keyboard.press("3");
    await page.keyboard.press("Shift+L");
    expect((await active()).startsWith("Dashboard"), "plain keys change nothing");
    await page.keyboard.press("Control+Slash");
    await page.waitForSelector(".shortcut-settings");
    expect((await page.locator(".settings-section h2").innerText()) === "Shortcuts", "Ctrl+/ opens the shortcuts");

    // Zoom: in steps, inside its limits, shown and kept in the settings.
    await page.keyboard.press("Control+Equal");
    await page.waitForFunction(() => document.querySelector(".zoom-value")?.textContent?.trim() === "110 %");
    expect((await zoom()) === "1.1", `the page is drawn larger: ${await zoom()}`);
    await page.keyboard.press("Control+Minus");
    await page.keyboard.press("Control+Minus");
    await page.waitForFunction(() => document.querySelector(".zoom-value")?.textContent?.trim() === "90 %");
    await page.keyboard.press("Control+0");
    await page.waitForFunction(() => document.querySelector(".zoom-value")?.textContent?.trim() === "100 %");
    // One step after the other: the button moves with every one of them.
    for (const step of [110, 120, 130, 140, 150, 160]) {
      await page.locator('.zoom-row button[aria-label="Larger"]').click();
      await page.waitForFunction((value) => document.querySelector(".zoom-value")?.textContent?.trim() === `${value} %`, step);
    }
    expect(await page.locator('.zoom-row button[aria-label="Larger"]').isDisabled(), "160 % is the limit");
    await page.locator('.zoom-row button:has-text("Normal size")').click();
    await page.waitForFunction(() => document.querySelector(".zoom-value")?.textContent?.trim() === "100 %");
    expect((await zoom()) === "1", "normal size again");

    // Launch modded: the launch dialog; under it the pages stay put, the zoom still works.
    await page.keyboard.press("Control+Shift+L");
    await page.waitForSelector(".launch-steps");
    await page.keyboard.press("Control+3");
    await page.keyboard.press("Control+Equal");
    await page.waitForFunction(() => document.documentElement.style.zoom === "1.1");
    expect((await active()).startsWith("Settings"), "no page change under a dialog");
    await page.keyboard.press("Control+0");
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 20_000 });
    // Deadlock runs now: the shortcut says so and starts nothing.
    await page.keyboard.press("Control+Shift+L");
    await page.waitForSelector('.toast:has-text("Deadlock is running already")');
    expect((await page.locator(".launch-steps").count()) === 0, "no second launch");
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("shortcuts: keys can be changed, taken over from another action, removed and reset; keys that cannot be used say why; changes are kept", async () => {
    await settingsSection(page, "Shortcuts");
    const row = (id) => page.locator(`.shortcut-row[data-shortcut="${id}"]`);
    const keysOf = async (id) => (await row(id).locator(".shortcut-keys").innerText()).trim();
    const stored = () => page.evaluate(() => JSON.stringify(window.__dcmmPreview.stored("shortcuts")));
    expect((await keysOf("page.library")) === "Ctrl+3" && (await keysOf("game.vanilla")) === "None" && (await keysOf("window.maximize")) === "F11", "the keys they start with");
    expect(await page.locator('.shortcut-head button:has-text("Reset all")').isDisabled(), "nothing is changed yet");

    // New keys for one action: the old ones stop working, the new ones work.
    await row("page.library").locator(".shortcut-keys").click();
    expect((await keysOf("page.library")) === "Press keys...", "it waits for keys");
    await page.keyboard.press("Alt+L");
    expect((await keysOf("page.library")) === "Alt+L", "the new keys are shown");
    await page.waitForFunction(() => JSON.stringify(window.__dcmmPreview.stored("shortcuts")) === '{"page.library":"Alt+L"}');
    await page.keyboard.press("Control+3");
    expect((await page.locator(".nav-item.active").innerText()).includes("Settings"), "Ctrl+3 does nothing now");
    await page.keyboard.press("Alt+L");
    await page.waitForFunction(() => document.querySelector(".nav-item.active")?.textContent?.includes("Mods Library"));
    await settingsSection(page, "Shortcuts");

    // Keys that cannot be used: the reason is said and the shortcut still waits; Esc leaves it as it was.
    await row("page.stats").locator(".shortcut-keys").click();
    await page.keyboard.press("A");
    expect((await row("page.stats").innerText()).includes("Use Ctrl or Alt together with a key"), "a key alone is refused");
    await page.keyboard.press("Control+C");
    expect((await row("page.stats").innerText()).includes("Ctrl+C is kept for copying"), "what the window uses is refused");
    await page.keyboard.press("Tab");
    expect((await row("page.stats").innerText()).includes("cannot be part of a shortcut"), "Tab cannot be bound");
    await page.keyboard.press("Escape");
    expect((await keysOf("page.stats")) === "Ctrl+8" && (await page.locator(".nav-item.active").innerText()).includes("Settings"), "Esc changes nothing, and no shortcut ran meanwhile");

    // Keys another action has: that one loses them, and it is said.
    await row("page.stats").locator(".shortcut-keys").click();
    await page.keyboard.press("Control+1");
    await page.waitForSelector('.toast:has-text("Ctrl+1 was the shortcut for")');
    expect((await keysOf("page.stats")) === "Ctrl+1" && (await keysOf("page.dashboard")) === "None", "the keys moved");
    // A function key with Shift, and a key of the number pad.
    await row("game.vanilla").locator(".shortcut-keys").click();
    await page.keyboard.press("Shift+F9");
    await row("folder.addons").locator(".shortcut-keys").click();
    await page.keyboard.press("Control+NumpadAdd");
    expect((await keysOf("game.vanilla")) === "Shift+F9" && (await keysOf("folder.addons")) === "Ctrl+Num+", "function and number pad keys");

    // No shortcut at all for one action.
    await row("game.modded").locator('button[aria-label="Remove the shortcut for Launch modded"]').click();
    expect((await keysOf("game.modded")) === "None", "removed");
    await page.keyboard.press("Control+Shift+L");
    await page.waitForTimeout(300);
    expect((await page.locator(".launch-steps").count()) === 0, "the removed shortcut starts nothing");

    // One action back to its own keys: whoever holds them gives them up. Then everything.
    await row("page.dashboard").locator('button[aria-label="Give Dashboard its original keys again"]').click();
    expect((await keysOf("page.dashboard")) === "Ctrl+1" && (await keysOf("page.stats")) === "None", "Dashboard has Ctrl+1 again");
    // Only what differs from the defaults is stored: Dashboard is not in it any more.
    await page.waitForFunction(() => !("page.dashboard" in (window.__dcmmPreview.stored("shortcuts") ?? { "page.dashboard": 0 })));
    const kept = JSON.parse(await stored());
    expect(kept["page.stats"] === null && kept["game.modded"] === null && kept["page.library"] === "Alt+L" && kept["folder.addons"] === "Ctrl+Num+", `what is stored: ${await stored()}`);
    await page.locator('.shortcut-head button:has-text("Reset all")').click();
    await page.waitForFunction(() => JSON.stringify(window.__dcmmPreview.stored("shortcuts")) === "{}");
    expect((await keysOf("page.library")) === "Ctrl+3" && (await keysOf("page.stats")) === "Ctrl+8" && (await keysOf("game.modded")) === "Ctrl+Shift+L" && (await keysOf("game.vanilla")) === "None", "everything as at the start");
  });
  await page.context().close();

  // ---- preview volume and movement ------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("settings: sound previews start at the chosen volume, and the player's own volume changes the setting", async () => {
    await settingsSection(page, "Mods Store");
    const slider = page.locator('input[aria-label="Volume of sound previews"]');
    expect((await slider.inputValue()) === "70", `previews start at 70 %: ${await slider.inputValue()}`);
    await slider.fill("30");
    await nav(page, "Mods Store");
    await page.fill('input[aria-label="Search GameBanana"]', "Vinyl Hit Sounds");
    const sound = page.locator(".mod-grid .mod-card").filter({ hasText: "Vinyl Hit Sounds" }).first();
    await sound.waitFor();
    await sound.locator(".mod-card-open").click(EDGE);
    await page.waitForSelector(".modal .gb-audio");
    const volume = () => page.locator(".modal .gb-audio").evaluate((player) => player.volume);
    expect((await volume()) === 0.3, `the preview starts at 30 %: ${await volume()}`);
    // The player's own volume control.
    await page.locator(".modal .gb-audio").evaluate((player) => {
      player.volume = 0.55;
    });
    await page.waitForFunction(() => Object.entries(window.localStorage).some(([key, value]) => key.endsWith("preview-volume") && value === "55"));
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await settingsSection(page, "Mods Store");
    expect((await slider.inputValue()) === "55", `the setting follows the player: ${await slider.inputValue()}`);
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("settings: movement can be reduced, or kept whatever Windows says; with less movement the banner waits for its arrows", async () => {
    // Every timer the page starts from now on is noted.
    await page.evaluate(() => {
      window.__timers = [];
      const start = window.setInterval.bind(window);
      window.setInterval = (handler, delay, ...rest) => {
        window.__timers.push(delay);
        return start(handler, delay, ...rest);
      };
    });
    const moving = () => page.evaluate(() => parseFloat(getComputedStyle(document.querySelector(".btn")).transitionDuration));
    const mark = () => page.evaluate(() => document.documentElement.dataset.motion);
    const bannerTimers = async () => {
      await page.evaluate(() => {
        window.__timers.length = 0;
      });
      await nav(page, "Dashboard");
      await page.waitForSelector(".featured-title");
      return page.evaluate(() => window.__timers.filter((delay) => delay >= 5000).length);
    };
    await settingsSection(page, "Application");
    const usual = await moving();
    expect((await mark()) === "system" && usual > 0.05, `the interface moves as usual at first: ${await mark()} ${usual}`);
    expect((await bannerTimers()) === 1, "the banner moves on by itself");

    await settingsSection(page, "Application");
    await page.click('.segmented[aria-label="Movement"] button:has-text("Reduced")');
    expect((await mark()) === "reduced" && (await moving()) < 0.001, `transitions are cut short: ${await moving()}`);
    expect((await bannerTimers()) === 0, "the banner waits for its arrows");
    const first = await page.locator(".featured-title").innerText();
    await page.click(".featured-arrow.next");
    await page.waitForFunction((title) => document.querySelector(".featured-title")?.textContent !== title, first);

    // Windows asks for less movement, DCMM is told "Full": it moves.
    await page.emulateMedia({ reducedMotion: "reduce" });
    await settingsSection(page, "Application");
    expect((await moving()) < 0.001, "reduced stays reduced");
    await page.click('.segmented[aria-label="Movement"] button:has-text("As in Windows")');
    expect((await mark()) === "system" && (await moving()) < 0.001 && (await bannerTimers()) === 0, "as in Windows: less movement");
    await settingsSection(page, "Application");
    await page.click('.segmented[aria-label="Movement"] button:has-text("Full")');
    expect((await mark()) === "full" && (await moving()) === usual && (await bannerTimers()) === 1, `Full moves whatever Windows says: ${await moving()}`);
    const kept = await page.evaluate(() => Object.entries(window.localStorage).find(([key]) => key.endsWith("motion"))?.[1]);
    expect(kept === "full", `the choice is kept: ${kept}`);
    await page.emulateMedia({ reducedMotion: null });
  });
  await page.context().close();

  // ---- about ----------------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("about: says what DCMM relies on, shows its license, and lists the packages it ships with their license texts", async () => {
    await settingsSection(page, "About");
    const part = page.locator(".settings-section");
    expect((await part.locator(".credit-list li").count()) >= 4, "the credits");
    await part.locator('button[aria-label="Open the page of GameBanana"]').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.some((l) => l.includes("gamebanana.com")));
    await part.locator('button:has-text("DCMM\'s license")').click();
    await page.locator('.modal .license-text:has-text("MIT License")').waitFor();
    await page.keyboard.press("Escape");
    await part.locator('button:has-text("Third-party notices")').click();
    const modal = page.locator('.modal:has-text("Third-party notices")');
    await modal.locator(".package-row").first().waitFor();
    expect((await modal.locator(".package-row").count()) > 300, "hundreds of packages are listed");
    await modal.locator('input[aria-label="Search packages"]').fill("unrar_sys");
    await page.waitForFunction(() => document.querySelectorAll(".package-row").length === 1);
    await modal.locator(".package-row").click();
    await modal.locator('.package-text pre:has-text("UnRAR")').waitFor();
    await modal.locator('input[aria-label="Search packages"]').fill("OFL");
    await page.waitForFunction(() => document.querySelectorAll(".package-row").length === 2);
    expect((await modal.locator(".package-row").allInnerTexts()).every((t) => t.includes("fontsource")), "the two fonts");
    await page.keyboard.press("Escape");
    await part.locator('button:has-text("Source code")').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.some((l) => l.includes("github.com/ZHUM-REPO/dcmm")));
  });
  await page.context().close();

  // ---- NSFW options ---------------------------------------------------------------------
  page = await openApp(browser, "?likely", problems);
  await check("NSFW options: a mod that is NSFW by its name is veiled too; Show and Hide on one mod are remembered and can be cleared; the blur strength is a setting", async () => {
    await nav(page, "Mods Store");
    const likely = page.locator(".mod-card").filter({ has: page.locator('.flag:text-is("NSFW?")') });
    await likely.locator(".mod-card-veil").waitFor();
    const before = await page.locator(".mod-card-veil").count();
    await likely.locator(".veil-show").click();
    await page.waitForFunction((n) => document.querySelectorAll(".mod-card-veil").length === n - 1, before);
    await page.waitForFunction(() => JSON.stringify(window.__dcmmPreview.stored("nsfw-choices")) === '{"Mod:5002":"show"}');
    // Its page is not veiled either, and says why it is marked.
    await likely.locator(".mod-card-open").click(EDGE);
    const modal = page.locator(".modal");
    await modal.locator('.badge:text-is("NSFW?")').waitFor();
    expect((await modal.locator(".reveal").count()) === 0, "shown on its page, too");
    await page.keyboard.press("Escape");
    // Hidden again from the card: nothing is left to remember.
    await likely.locator(".veil-hide").click();
    await likely.locator(".mod-card-veil").waitFor();
    await page.waitForFunction(() => JSON.stringify(window.__dcmmPreview.stored("nsfw-choices")) === "{}");
    await likely.locator(".veil-show").click();

    await settingsSection(page, "Privacy & Content");
    const part = page.locator(".settings-section");
    await part.locator('span:has-text("1 mod with a choice of its own")').waitFor();
    await part.locator('input[aria-label="Blur strength"]').fill("30");
    await part.locator('input[aria-label="Blur strength"]').dispatchEvent("pointerup");
    await page.waitForFunction(() => getComputedStyle(document.documentElement).getPropertyValue("--nsfw-blur").trim() === "30px");
    await page.waitForFunction(() => window.__dcmmPreview.settings().nsfwBlur === 30);
    await part.getByRole("button", { name: "Clear", exact: true }).click();
    await part.locator('span:has-text("No choices for single mods")').waitFor();
    await nav(page, "Mods Store");
    await likely.locator(".mod-card-veil").waitFor();
    // With the switch off the name alone does nothing.
    await settingsSection(page, "Privacy & Content");
    await part.locator('.toggle[aria-label="Treat mods that are NSFW by their name the same way"]').click();
    await nav(page, "Mods Store");
    await page.waitForFunction((n) => document.querySelectorAll(".mod-card-veil").length === n - 1, before);
    expect((await page.locator('.flag:text-is("NSFW?")').count()) === 0, "no label without the switch");
  });
  await page.context().close();

  // ---- network --------------------------------------------------------------------------
  page = await openApp(browser, "?blocked", problems);
  await check("network: the connection check names what cannot be reached and says what to do; servers are compared; a proxy is tested, saved and undone", async () => {
    await settingsSection(page, "Network");
    const part = page.locator(".settings-section");
    await part.locator('button:has-text("Check the connection")').click();
    await part.locator('.net-list li:has-text("GameBanana"):has-text("Access was refused (HTTP 403)")').waitFor();
    await part.locator('.net-list li:has-text("Files from GameBanana"):has-text("did not answer in time")').waitFor();
    await part.locator('.net-list li:has-text("Deadlock statistics"):has-text("3.4 s")').waitFor();
    await part.locator('.net-list li:has-text("Windows network settings"):has-text("autotuninglevel=normal")').waitFor();
    await part.locator('p:has-text("4 checks need attention")').waitFor();
    expect((await part.locator(".net-list li.net-ok").count()) === 4, "four are fine");

    await part.locator('button:has-text("Compare the servers")').click();
    await part.locator('span:has-text("filecache41 answers first (48 ms)")').waitFor();
    await part.locator('button:has-text("Use it")').click();
    const server = part.locator('select[aria-label="Download server"]');
    await page.waitForFunction(() => document.querySelector('select[aria-label="Download server"]')?.value === "filecache41");
    expect((await server.locator('option[value="filecache20"]').innerText()).includes("no answer"), "a server that is down says so");

    await part.locator('[role="radiogroup"][aria-label="Proxy"] button:has-text("My own")').click();
    const save = part.getByRole("button", { name: "Save", exact: true });
    const test = part.getByRole("button", { name: "Test", exact: true });
    expect(await test.isDisabled(), "nothing to test without a host");
    await part.locator('input[aria-label="Proxy host"]').fill("proxy.example.com");
    await part.locator('input[aria-label="Proxy port"]').fill("9");
    expect(await part.locator('input[aria-label="Proxy password"]').isDisabled(), "no password without a name");
    await test.click();
    await part.locator('.notice-danger:has-text("Could not connect")').waitFor();
    await part.locator('input[aria-label="Proxy port"]').fill("3128");
    await part.locator('select[aria-label="Proxy kind"]').selectOption("socks5");
    await part.locator('input[aria-label="Proxy user name"]').fill("zz");
    await part.locator('input[aria-label="Proxy password"]').fill("hunter2");
    await test.click();
    await part.locator('.notice-success:has-text("in 143 ms")').waitFor();
    await save.click();
    await page.waitForSelector('.toast:has-text("Network settings saved")');
    await page.waitForFunction(() => document.querySelector('input[aria-label="Proxy password"]')?.getAttribute("placeholder") === "saved");
    expect((await part.locator('input[aria-label="Proxy password"]').inputValue()) === "", "the password is not shown again");
    expect(await save.isDisabled(), "nothing to save");
    await part.locator('input[aria-label="Proxy host"]').fill("other");
    await part.getByRole("button", { name: "Undo", exact: true }).click();
    expect((await part.locator('input[aria-label="Proxy host"]').inputValue()) === "proxy.example.com", "undone");
    // The names are looked up by the proxy now.
    await part.locator('button:has-text("Check again")').click();
    await part.locator('p:has-text("checks need attention")').waitFor();
    expect((await part.locator('.net-list li:has-text("Looking up names")').count()) === 0, "no check of names with a proxy");
  });
  await page.context().close();

  page = await openApp(browser, "?proxylogin", problems);
  await check("network: a proxy that refuses the password is named, not the connection", async () => {
    await settingsSection(page, "Network");
    await page.click('button:has-text("Check the connection")');
    await page.locator('.net-list li:has-text("DCMM updates"):has-text("The proxy wants a user name and password, or refused the ones entered")').waitFor();
    expect((await page.locator('.net-list li:has-text("cannot be reached")').count()) === 0, "nothing else is blamed");
  });
  await page.context().close();

  // ---- lists that are not there yet, or cannot be read ----------------------------------
  page = await openApp(browser, "?slowstore", problems);
  await check("lists: before a list was read nothing can be added to it, so nothing takes its place", async () => {
    await page.click('.nav-item:has-text("Server Browser")');
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
    const add = page.getByRole("button", { name: "Add server", exact: true });
    expect(await add.isDisabled(), "no server is added to a list that is not there yet");
    await page.locator(".server-row").nth(2).waitFor();
    expect(await add.isEnabled(), "now it can be");
    await page.click('.nav-item:has-text("Crosshairs")');
    await page.fill('input[placeholder="Name this crosshair…"]', "Too early");
    expect(await page.getByRole("button", { name: "Save preset", exact: true }).isDisabled(), "nor a crosshair");
    await soon(() => page.getByRole("button", { name: "Save preset", exact: true }).isEnabled(), "the list of crosshairs");
  });
  await page.context().close();
  // What cannot be read is an error each time, and expected here.
  const unreadLog = [];
  page = await openApp(browser, "?unread=favorites,servers", unreadLog);
  await check("lists: one that cannot be read is said, is not written over, and can be read again", async () => {
    await page.locator('.toast:has-text("The list of your favorites could not be read. Nothing is saved over it")').waitFor();
    await nav(page, "Server Browser");
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
    await page.locator('.empty:has-text("Your list of servers could not be read"):has-text("Access is denied")').waitFor();
    expect(await page.getByRole("button", { name: "Add server", exact: true }).isDisabled(), "nothing is added to it");
    await page.click('.empty button:has-text("Try again")');
    await page.locator(".server-row").nth(2).waitFor();
    await nav(page, "Mods Store");
    await page.locator('button[aria-label^="Add "][aria-label$=" to favorites"]').first().click();
    await page.locator('.toast:has-text("saving would replace it")').waitFor();
  });
  problems.push(...unreadLog.filter((line) => !/could not be (read|saved)/.test(line)));
  await page.context().close();

  // ---- typing while something is being saved --------------------------------------------
  page = await openApp(browser, "?slowsave", problems);
  await check("forms: what is typed while an earlier change is still being saved stays", async () => {
    // Longer than saving takes there.
    const saved = () => page.waitForTimeout(1200);
    await nav(page, "Autoexec Config");
    const editor = page.locator("textarea.editor");
    await editor.click();
    await page.keyboard.press("Control+End");
    await page.keyboard.type("\ncl_first 1");
    await page.keyboard.press("Control+S");
    await page.keyboard.type("\ncl_second 1");
    await page.locator('.toast:has-text("autoexec.cfg saved")').waitFor();
    await saved();
    expect((await editor.inputValue()).endsWith("cl_first 1\ncl_second 1"), "the autoexec editor keeps the second line");
    expect(await page.locator(".page-head button.btn-primary").isEnabled(), "and it can be saved");

    // Another setting of the same page is saved while the proxy is not yet.
    await settingsSection(page, "Network");
    await page.locator('[role="radiogroup"][aria-label="Proxy"] button:has-text("My own")').click();
    await page.fill('input[aria-label="Proxy host"]', "proxy.example.com");
    await page.selectOption('select[aria-label="Download server"]', { index: 1 });
    await saved();
    expect((await page.inputValue('input[aria-label="Proxy host"]')) === "proxy.example.com", "the proxy's host stays");

    await settingsSection(page, "Discord");
    await page.fill('input[aria-label="Upper line"]', "One");
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await page.fill('input[aria-label="Lower line"]', "Two");
    await saved();
    const lines = async () => [await page.inputValue('input[aria-label="Upper line"]'), await page.inputValue('input[aria-label="Lower line"]')].join();
    expect((await lines()) === "One,Two", `both lines are there: ${await lines()}`);
    await page.getByRole("button", { name: "Discard", exact: true }).click();
    expect((await lines()) === "One,", `the first was saved, the second not: ${await lines()}`);
    // "Back to the usual" empties the fields at once.
    await page.getByRole("button", { name: "Back to the usual", exact: true }).click();
    await page.fill('input[aria-label="Lower line"]', "Three");
    await saved();
    expect((await lines()) === ",Three", `the usual, and what was typed since: ${await lines()}`);
  });
  await page.context().close();

  // ---- the player profile --------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("player profile: signing in through Steam can be cancelled, connects the account and shows its matches", async () => {
    await page.click('.titlebar button[aria-label="Your player profile"]');
    await page.locator('h1:has-text("Your player profile")').waitFor();
    await page.locator(".account-list li").nth(1).waitFor();
    expect((await page.locator(".account-list li").count()) === 2, "the accounts of this PC are offered");
    await page.locator('.player-connect p:has-text("not your password")').waitFor();
    await page.click('button:has-text("Sign in through Steam")');
    await page.locator('.player-connect:has-text("Finish signing in in your browser")').waitFor();
    await page.click('.player-connect button:has-text("Cancel")');
    await page.locator('.player-connect button:has-text("Sign in through Steam")').waitFor();
    expect((await page.locator(".toast").count()) === 0, "cancelling is not an error");
    await page.click('.player-connect button:has-text("Sign in through Steam")');
    await page.locator('.player-head h1:has-text("Preview Player")').waitFor();
    await page.locator('.player-rank:has-text("Oracle 4")').waitFor();
    // Won and lost add up for each kind of match.
    const kinds = page.locator('.segmented[aria-label="Kind of match"], [aria-label="Kind of match"]').first();
    for (const label of ["Standard", "Ranked", "Street Brawl", "All"]) {
      const button = kinds.locator(`button:has-text("${label}")`);
      await button.click();
      const count = Number(((await button.innerText()).match(/\((\d+)\)/) ?? [])[1]);
      const [, wins, losses] = (await page.locator(".win-ring strong").innerText()).match(/(\d+) W · (\d+) L/) ?? [];
      expect(count > 0 && Number(wins) + Number(losses) === count, `${label}: ${count} matches, ${wins} W and ${losses} L`);
      if (label === "Street Brawl") {
        const rows = await page.locator(".player-matches li").allInnerTexts();
        expect(rows.length > 0 && rows.every((r) => r.includes("Street Brawl")), "the list shows that kind only");
      }
    }
    expect((await page.locator(".player-matches li").count()) === 10, "ten matches at first");
    await page.click('.player-matches button:has-text("Show more")');
    expect((await page.locator(".player-matches li").count()) === 30, "then more");
    expect((await page.locator(".activity span").count()) === 91, "a square per day");
  });

  await check("player profile: the title bar menu leads to the profile and disconnects; another account is found by name or picked from this PC", async () => {
    await nav(page, "Dashboard");
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    const menu = page.locator(".player-menu");
    await menu.locator("text=Account 1234567").waitFor();
    await menu.locator('button:has-text("Steam page")').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.at(-1) === "https://steamcommunity.com/profiles/76561197961500295");
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await menu.locator('button:has-text("Your profile")').click();
    await page.locator(".player-head").waitFor();
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await menu.locator('button:has-text("Disconnect")').click();
    await page.locator('.modal:has-text("Nothing changes on Steam") button:has-text("Disconnect")').click();
    await page.locator('h1:has-text("Your player profile")').waitFor();
    await page.fill('input[aria-label="Name, Steam ID or profile link"]', "nobody at all");
    await page.click('.player-search button:has-text("Search")');
    await page.locator("text=No Deadlock player was found").waitFor();
    await page.fill('input[aria-label="Name, Steam ID or profile link"]', "nightowl");
    await page.keyboard.press("Enter");
    await page.click('button[aria-label="Use nightowl"]');
    await page.locator('.player-head:has-text("found by search")').waitFor();
    await page.click('.player-actions button:has-text("Disconnect")');
    await page.locator('.modal button:has-text("Disconnect")').click();
    await page.click('button[aria-label="Use Second Account"]');
    await page.locator('.player-head:has-text("an account of this PC")').waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?player&nomatches", problems);
  await check("player profile: an account without known matches says so", async () => {
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await page.click('.player-menu button:has-text("Your profile")');
    await page.locator("text=No matches known yet").waitFor();
  });
  await page.context().close();

  // ---- match details -------------------------------------------------------------------
  page = await openApp(browser, "?player", problems);
  await check("match details: a match of the list opens with both teams, the soul lead and what a player had bought at any moment", async () => {
    await toProfile(page);
    const row = page.locator(".match-open").first();
    const won = (await row.locator("strong").first().innerText()) === "Won";
    const score = await row.locator(".match-score strong").innerText();
    await row.click();
    const box = page.locator(".modal");
    await box.locator(".match-details").waitFor();
    expect((await box.locator(".match-title").innerText()).startsWith(won ? "Won as" : "Lost as"), "the title says how it ended");
    const teams = box.locator(".match-team");
    expect((await teams.count()) === 2 && (await teams.first().getAttribute("aria-label")) === "Your team", "your team comes first");
    expect((await teams.first().locator("h3 span").innerText()) === (won ? "won" : "lost") && (await teams.nth(1).locator("h3 span").innerText()) === (won ? "lost" : "won"), "both teams say who won");
    expect((await teams.first().locator("tbody tr").count()) === 6 && (await teams.nth(1).locator("tbody tr").count()) === 6, "six players each");
    const you = box.locator("tr.you");
    expect((await you.count()) === 1 && (await teams.first().locator("tr.you").count()) === 1 && (await you.innerText()).includes(score), `your own row has the score of the list: ${score}`);
    expect((await box.locator('.match-who:has-text("Name not known")').count()) === 1, "a player without a name is said to be one");
    await box.locator('.match-left:has-text("left")').waitFor();

    // The souls of the scoreboard, of the header and of the numbers behind the chart are the same.
    const number = (text) => Number(text.replace(/[^0-9]/g, ""));
    const sums = [];
    for (const i of [0, 1]) {
      const cells = await teams.nth(i).locator("tbody tr td:nth-child(3)").allInnerTexts();
      const sum = cells.reduce((n, t) => n + number(t), 0);
      const head = number((await teams.nth(i).locator("header .small").innerText()).split(" souls")[0]);
      expect(cells.length === 6 && sum === head, `team ${i + 1}: ${sum} and ${head}`);
      sums.push(sum);
    }
    await box.locator('.soul-lead button:has-text("Show the numbers")').click();
    const last = await box.locator(".lead-table tbody tr").last().locator("td").allInnerTexts();
    expect(number(last[1]) === sums[0] && number(last[2]) === sums[1], `the chart ends at ${last}`);
    expect(last[3] === `${sums[0] > sums[1] ? "Your team" : "Opponents"} ahead by ${Math.abs(sums[0] - sums[1]).toLocaleString("en-US")}`, last[3]);
    await box.locator('.soul-lead button:has-text("Hide the numbers")').click();
    const chart = await box.locator(".soul-lead svg").boundingBox();
    await page.mouse.move(chart.x + chart.width / 2, chart.y + chart.height / 2);
    await box.locator('.soul-lead header:has-text("k to ")').waitFor();
    await box.locator(".lead-dot").waitFor();
    await page.mouse.move(chart.x + 5, chart.y - 60);
    await box.locator('.soul-lead header:has-text("at the end")').waitFor();

    // The build: yours at first, at the end of the match; then at any moment.
    const build = box.locator(".match-build");
    expect((await build.locator("h3").innerText()) === "Your build", "your own build first");
    const slider = build.locator('input[aria-label="Time of the match"]');
    const things = () => build.locator(".build-slots .shop-item").count();
    expect((await things()) === 7, `nine bought, one sold, one used up: ${await things()}`);
    await slider.fill("0");
    expect((await things()) === 0 && (await build.locator('text="Nothing yet"').count()) === 3, "nothing at the start");
    await build.locator("summary").click();
    const list = await build.locator("tbody tr").allInnerTexts();
    expect(list.length === 9 && /Became part of .+ at \d+:\d\d/.test(list[0]) && /Sold at \d+:\d\d/.test(list[1]) && list.slice(2).every((t) => t.includes("Kept")), `what became of it: ${list}`);
    await build.locator('button:has-text("Play")').click();
    await page.waitForFunction(() => document.querySelectorAll(".build-slots .shop-item").length >= 2);
    await build.locator('button:has-text("Pause")').click();
    const paused = await slider.inputValue();
    await page.waitForTimeout(350);
    expect(paused === (await slider.inputValue()) && Number(paused) > 0, `stands still when paused: ${paused}`);

    // Another player's build.
    await teams.nth(1).locator(".match-player").nth(1).click();
    await page.waitForFunction(() => /^Player \d+'s build$/.test(document.querySelector(".match-build h3")?.textContent ?? ""));
    expect((await teams.nth(1).locator(".match-player").nth(1).getAttribute("aria-pressed")) === "true" && (await you.locator(".match-player").getAttribute("aria-pressed")) === "false", "the chosen player is marked");
    await page.keyboard.press("Escape");
    await box.waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "?player&nomatch", problems);
  await check("match details: a match the Deadlock API has no record of says so and shows what is known", async () => {
    await toProfile(page);
    await page.locator(".match-open").first().click();
    await page.locator('.modal:has-text("No details of this match yet")').waitFor();
    expect((await page.locator(".match-known > div").count()) === 5, "the numbers of the match history are shown");
    expect((await page.locator(".toast").count()) === 0, "that is no error");
    // The way out of it: sharing match data. Once it is on, what helps is said.
    await page.locator('.modal button:has-text("Share match data...")').click();
    await page.locator('.toggle[aria-label="Share match data"]').click();
    await page.locator('[role="status"]:has-text("12 matches shared so far")').waitFor();
    await toProfile(page);
    await page.locator(".match-open").first().click();
    await page.locator('.modal:has-text("open this match in Deadlock, and DCMM shares its key")').waitFor();
    expect((await page.locator('.modal button:has-text("Share match data...")').count()) === 0, "it is not offered again");
  });
  await page.context().close();
  page = await openApp(browser, "?player&matchfail", problems);
  await check("match details: a failed request can be tried again", async () => {
    await toProfile(page);
    await page.locator(".match-open").nth(2).click();
    await page.locator('.modal:has-text("Could not connect to api.deadlock-api.com")').waitFor();
    await page.click('.modal button:has-text("Try again")');
    await page.locator(".match-details").waitFor();
    const asked = await page.evaluate(() => window.__dcmmPreview.matchQueries);
    expect(asked.length === 2 && asked[0] === asked[1], `the same match twice: ${asked}`);
  });
  await page.context().close();

  // ---- the tabs of the player page ----------------------------------------------------
  page = await openApp(browser, "?player", problems);
  const openPlayer = async () => {
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await page.click('.player-menu button:has-text("Your profile")');
    await page.locator(".player-tiles").waitFor();
  };
  const playerTab = (name) => page.click(`.player-tabs [role="tab"]:has-text("${name}")`);
  const kindOfMatch = (name) => page.click(`[aria-label="Kind of match"] button:has-text("${name}")`);
  const numberIn = (text) => Number(String(text).replace(/[^0-9.-]/g, ""));
  const column = async (table, index) => page.locator(`table[aria-label="${table}"] tbody tr td:nth-child(${index})`).allInnerTexts();
  await check("player tabs: the form of the newest matches agrees with the list, for each kind of match", async () => {
    await openPlayer();
    const form = page.locator(".player-form");
    for (const kind of ["All", "Ranked"]) {
      await kindOfMatch(kind);
      // The list and the form follow the choice one after the other on a
      // slow machine: both are read again until they agree, for a while.
      const more = page.locator('.player-matches button:has-text("Show more")');
      let said = "";
      for (let tries = 0; tries < 50; tries++) {
        while (await more.count()) await more.click();
        const [, sign, n, of, wins, losses] = (await form.locator("header span").innerText()).match(/^([+−]?)(\d+) over the last (\d+) matches: (\d+) W · (\d+) L/) ?? [];
        const total = (sign === "−" ? -1 : 1) * Number(n);
        const ends = (await page.locator(".match-open strong:first-child").allInnerTexts()).filter((t) => t === "Won" || t === "Lost").slice(0, Number(of));
        const won = ends.filter((t) => t === "Won").length;
        const adds = Number(wins) + Number(losses) === Number(of) && Number(wins) - Number(losses) === total;
        said = adds && ends.length === Number(of) && won === Number(wins) ? "" : `${kind}: ${total} from ${wins} and ${losses} in ${of}; the list has ${won} wins in ${ends.length}`;
        if (!said) break;
        await page.waitForTimeout(100);
      }
      expect(!said, said);
    }
    // The last point is the newest match.
    await form.scrollIntoViewIfNeeded();
    const box = await form.locator("svg").boundingBox();
    await page.mouse.move(box.x + box.width - 14, box.y + box.height / 2);
    const newest = (await page.locator(".match-open").first().innerText()).startsWith("Won") ? "won as" : "lost as";
    await form.locator(`header:has-text("${newest}")`).waitFor();
    await page.mouse.move(box.x, box.y - 40);
    await form.locator('header:has-text("over the last")').waitFor();
  });
  await check("player tabs: the heroes add up to the matches, and a column's name sorts by it", async () => {
    await kindOfMatch("All");
    await playerTab("Heroes");
    await page.waitForFunction(() => !document.querySelector(".table-wrap.loading") && document.querySelector('table[aria-label="Your heroes"] tbody td:nth-child(6)')?.textContent !== "–");
    const matches = (await column("Your heroes", 2)).map(numberIn);
    expect(matches.reduce((a, b) => a + b, 0) === 160 && matches.every((n, i) => i === 0 || matches[i - 1] >= n), `most played first, 160 in all: ${matches}`);
    const heading = (name) => page.locator(`table[aria-label="Your heroes"] th:has(button:has-text("${name}"))`);
    for (const [name, index] of [["Souls/min", 5], ["Accuracy", 8]]) {
      await heading(name).locator("button").click();
      expect((await heading(name).getAttribute("aria-sort")) === "descending", `${name} sorts, largest first`);
      const down = (await column("Your heroes", index)).map(numberIn);
      expect(down.every((n, i) => i === 0 || down[i - 1] >= n), `${name}: ${down}`);
      await heading(name).locator("button").click();
      const up = (await column("Your heroes", index)).map(numberIn);
      expect((await heading(name).getAttribute("aria-sort")) === "ascending" && up.every((n, i) => i === 0 || up[i - 1] <= n), `${name} the other way: ${up}`);
    }
    await heading("Hero").locator("button").click();
    const names = await column("Your heroes", 1);
    expect(names.length === matches.length && [...names].sort((a, b) => a.localeCompare(b)).join() === names.join(), `names from A to Z: ${names}`);
    await page.selectOption('select[aria-label="Fewest matches"]', "50");
    const often = (await column("Your heroes", 2)).map(numberIn);
    expect(often.length > 0 && often.length < matches.length && often.every((n) => n >= 50), `only heroes with 50 matches: ${often}`);
    await kindOfMatch("Street Brawl");
    await page.waitForFunction(() => [...document.querySelectorAll('table[aria-label="Your heroes"] tbody td:nth-child(2)')].length === 0);
    await page.selectOption('select[aria-label="Fewest matches"]', "1");
    expect((await column("Your heroes", 2)).map(numberIn).reduce((a, b) => a + b, 0) === 18, "the 18 matches of Street Brawl");
  });
  await check("player tabs: items by kind, hero and number of matches, compared with the usual share of wins", async () => {
    await kindOfMatch("All");
    await playerTab("Items");
    await page.locator('table[aria-label="Your items"]').waitFor();
    const all = await column("Your items", 1);
    await page.click('[aria-label="Kind of item"] button:has-text("Spirit")');
    const spirit = await column("Your items", 2);
    expect(spirit.length > 0 && spirit.length < all.length && spirit.every((k) => k === "Spirit"), `spirit items only: ${spirit.length} of ${all.length}`);
    await page.click('[aria-label="Kind of item"] button:has-text("All items")');
    const usual = Number((await page.locator('table[aria-label="Your items"] th:has(button:has-text("vs. usual"))').getAttribute("title")).match(/the (\d+)%/)[1]);
    const [won, against] = [await column("Your items", 5), await column("Your items", 6)];
    won.forEach((w, i) => {
      const share = Number(w.match(/^(\d+)%/)[1]);
      const points = numberIn(against[i].replace("−", "-"));
      expect(Math.abs(share - usual - points) <= 1, `${all[i]}: ${w} against ${usual} % is ${against[i]}`);
    });
    // One hero: fewer matches, and the number behind the hero's name is the most an item can have.
    const option = page.locator('select[aria-label="Hero"] option').nth(1);
    const most = numberIn((await option.innerText()).match(/\((\d+)\)/)[1]);
    const before = numberIn((await column("Your items", 4))[0]);
    await page.selectOption('select[aria-label="Hero"]', await option.getAttribute("value"));
    await page.waitForFunction((n) => Number(document.querySelector('table[aria-label="Your items"] tbody td:nth-child(4)')?.textContent) < n, before);
    expect((await column("Your items", 4)).map(numberIn).every((n) => n <= most && n >= 3), `at most ${most} matches with each item`);
    await page.click('table[aria-label="Your items"] th button:has-text("Bought at")');
    const times = (await column("Your items", 7)).map((t) => t.split(":").reduce((n, x) => n * 60 + Number(x), 0));
    expect(times.every((n, i) => i === 0 || times[i - 1] >= n), `latest first: ${times}`);
  });
  await check("player tabs: the people met on both sides, Steam friends alone, and their Steam page", async () => {
    await playerTab("People");
    const sides = page.locator(".player-people section");
    await sides.nth(1).locator("li").first().waitFor();
    const mates = await sides.first().locator("li").count();
    expect(mates > 2 && (await sides.first().locator('li:has-text("Name not known")').count()) === 1, `${mates} teammates, one without a name`);
    for (const row of await page.locator(".player-people li").allInnerTexts()) {
      const [, n, wins, losses] = row.replace(/\s+/g, " ").match(/(\d+) matche?s? \d+% (\d+) W · (\d+) L/) ?? [];
      expect(Number(wins) + Number(losses) === Number(n), row.replace(/\s+/g, " "));
    }
    await page.click('label:has-text("Steam friends only")');
    await page.waitForFunction((n) => document.querySelector(".player-people section").querySelectorAll("li").length < n, mates);
    await sides.first().locator('button[aria-label="Steam page of Teammate 1"]').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.at(-1)?.startsWith("https://steamcommunity.com/profiles/7656"));
  });
  await page.context().close();
  page = await openApp(browser, "?player&statsfail", problems);
  await check("player tabs: numbers that cannot be loaded can be asked for again; the heroes keep what the match list knows", async () => {
    await openPlayer();
    await playerTab("Heroes");
    await page.locator('text=Damage, accuracy and awards could not be loaded').waitFor();
    expect((await column("Your heroes", 2)).length > 0 && (await column("Your heroes", 8)).every((t) => t === "–"), "matches are there, accuracy is not");
    await playerTab("Items");
    await page.locator('.empty:has-text("Your items could not be loaded")').waitFor();
    await playerTab("People");
    await page.locator('.empty:has-text("The people you met could not be loaded")').waitFor();
    await page.evaluate(() => window.__dcmmPreview.allowStats());
    await page.click('.empty button:has-text("Try again")');
    await page.locator(".player-people li").first().waitFor();
  });
  await page.context().close();

  await check("player tabs: a ranked season or days of one's own pick the matches of every tab", async () => {
    await page.context().close();
    page = await openApp(browser, "?player", problems);
    await openPlayer();
    const all = async () => numberIn(await page.locator('[aria-label="Kind of match"] button').first().innerText());
    const time = page.locator('select[aria-label="Time"]');
    const total = await all();
    const seasons = (await time.locator("option").allInnerTexts()).map((o) => o.trim());
    expect(seasons.length === 4 && seasons[1].startsWith("Beta Season 2 (since ") && seasons[2].startsWith("Beta Season 1 (") && seasons[2].includes(" to "), seasons.join(", "));
    /** Picks a time and waits until its matches are counted. */
    const counted = async (value) => {
      const before = await all();
      await time.selectOption(value);
      await page.waitForFunction((n) => Number(document.querySelector('[aria-label="Kind of match"] button')?.textContent?.replace(/[^0-9]/g, "")) !== n, before);
      return all();
    };
    const now = await counted("season_2");
    const last = await counted("season_1");
    expect(now > 0 && last > 0 && now + last < total, `${now} and ${last} of ${total}`);
    // The other tabs count the same matches.
    await playerTab("Heroes");
    await page.locator('table[aria-label="Your heroes"] tbody tr').first().waitFor();
    const sum = (await column("Your heroes", 2)).reduce((n, text) => n + numberIn(text), 0);
    expect(sum === last, `the heroes have ${sum} of ${last} matches`);
    // So are the numbers per hero that the API adds up.
    await page.waitForFunction(() => (window.__dcmmPreview.lastWhich()?.until ?? 0) > 0);
    // Days of one's own: the last seven, and then none at all.
    await playerTab("Overview");
    const day = (ago) => page.evaluate((n) => { const d = new Date(Date.now() - n * 86_400_000); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; }, ago);
    expect((await counted("dates")) === total, "without a day it is all of them");
    await page.fill('input[aria-label="From this day on"]', await day(7));
    await page.waitForFunction((n) => Number(document.querySelector('[aria-label="Kind of match"] button')?.textContent?.replace(/[^0-9]/g, "")) < n, total);
    const week = await all();
    expect(week > 0 && week < now, `${week} in a week`);
    await page.fill('input[aria-label="From this day on"]', "");
    await page.fill('input[aria-label="Up to this day"]', "2001-01-01");
    await page.waitForSelector(':text("No matches in this time")');
    await time.selectOption("all");
    await page.locator(".player-tiles").waitFor();
    expect((await all()) === total, "all of them again");
  });

  // ---- Deadlock Wrapped ----------------------------------------------------------------
  page = await openApp(browser, "?player&heroart", problems);
  await check("wrapped: the year plays by itself, stops for the space bar, and arrows and the chapter list steer it", async () => {
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await page.click('.player-menu button:has-text("Your profile")');
    await page.click(".wrapped-banner");
    const body = (id) => page.locator(`.wr-body[data-chapter="${id}"]`);
    await body("opening").locator("text=this is your year so far").waitFor();
    // The next chapter comes without a click.
    await body("months").waitFor({ timeout: 15_000 });
    await page.keyboard.press(" ");
    await page.locator(".wr-stage.paused").waitFor();
    const played = await page.locator(".moon-row strong").allInnerTexts();
    expect(played.length === 12 && played.reduce((n, t) => n + (Number(t) || 0), 0) === 142, `the months add up to the year: ${played}`);
    await page.waitForFunction(() => document.querySelector(".wr-months h2")?.textContent === "142");
    // Every chapter opens and fits: nothing is cut off at the bottom or the right.
    const names = await page.locator(".wr-list li button").allInnerTexts();
    expect(names.length === 12, `twelve chapters: ${names}`);
    const tooTall = [];
    for (const size of [{ width: 1280, height: 760 }, { width: 960, height: 600 }]) {
      await page.setViewportSize(size);
      for (let i = 0; i < 12; i++) await page.keyboard.press("ArrowLeft");
      await body("opening").waitFor();
      for (let i = 0; i < names.length; i++) {
        const cut = await page.evaluate(() => {
          const b = document.querySelector(".wr-body");
          // Measured where everything comes to rest.
          for (const a of b.getAnimations({ subtree: true })) if (a.effect?.getTiming().iterations !== Infinity) a.finish();
          return b.dataset.chapter === "hero" ? 0 : Math.max(b.scrollHeight - b.clientHeight, b.scrollWidth - b.clientWidth);
        });
        if (cut > 2) tooTall.push(`${names[i].trim()} at ${size.width}x${size.height} by ${cut} px`);
        await page.keyboard.press("ArrowRight");
      }
    }
    expect(tooTall.length === 0, `chapters that are cut off: ${tooTall.join("; ")}`);
    await page.setViewportSize({ width: 1280, height: 760 });
    await page.click('.wr-list button:has-text("How you play")');
    await body("type").locator('h2:has-text("The Soul Banker")').waitFor();
    await body("type").locator("text=beats 91% of all matches for souls a minute").waitFor();
    // Paused, it stays where it is.
    await page.waitForTimeout(1500);
    expect((await body("type").count()) === 1, "nothing moves while paused");
    await page.selectOption('select[aria-label="Year"]', { index: 1 });
    await body("opening").locator("text=this was your year").waitFor();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".wrapped", { state: "detached" });
  });

  await check("wrapped: the picture of the year is drawn in two shapes and saved as a PNG", async () => {
    await page.click(".wrapped-banner");
    await page.locator('.wr-list button:has-text("Keep it")').click();
    const canvas = page.locator(".picture-frame canvas.ready");
    await canvas.waitFor();
    const size = () => canvas.evaluate((c) => `${c.width}x${c.height}`);
    expect((await size()) === "1200x630", await size());
    await page.click('.picture-side button:has-text("Tall")');
    await page.waitForFunction(() => document.querySelector(".picture-frame canvas.ready")?.height === 1920);
    await page.evaluate(() => (window.__dcmmNextPick = ["C:\\Pictures\\my year.png"]));
    await page.click('button:has-text("Save picture")');
    // Packing two million pixels takes a busy machine a while.
    await page.waitForSelector('.toast:has-text("Picture saved")', { timeout: 30_000 });
    const saved = await page.evaluate(() => window.__dcmmPreview.pictures[0]);
    expect(saved.png && saved.bytes > 50_000 && saved.path === "C:\\Pictures\\my year.png", JSON.stringify(saved));
    await page.click('.wrapped button[aria-label="Close"]');
    await page.waitForSelector(".wrapped", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?player&notype&unranked&alone", problems);
  await check("wrapped: chapters with nothing to tell are left out", async () => {
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await page.click('.player-menu button:has-text("Deadlock Wrapped")');
    await page.locator(".wr-list li").first().waitFor();
    const names = (await page.locator(".wr-list li button").allInnerTexts()).map((n) => n.trim());
    expect(names.length === 9 && !names.some((n) => ["How you play", "Your rank", "Your company"].includes(n)), names.join());
    await page.click('.wr-list button:has-text("Keep it")');
    await page.locator(".picture-frame canvas.ready").waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?player&nomatches", problems);
  await check("wrapped: without matches it says so and can be closed", async () => {
    await page.click('.titlebar button[aria-label="Your player profile: Preview Player"]');
    await page.click('.player-menu button:has-text("Deadlock Wrapped")');
    await page.locator("text=There is no story to tell yet").waitFor();
    await page.click('.wrapped button[aria-label="Close"]');
    await page.waitForSelector(".wrapped", { state: "detached" });
  });
  await page.context().close();

  // ---- several files of one page -------------------------------------------------------
  page = await openApp(browser, "?files", problems);
  await check("variants: a page is one entry; its files are switched with one click, updated and reinstalled one by one", async () => {
    await toLibraryList(page);
    const files = (n = "Midnight Haze") => page.evaluate((name) => JSON.stringify(window.__dcmmPreview.files(name)), n);
    const row = page.locator(".mod-row").filter({ hasText: "Midnight Haze" });
    expect((await row.count()) === 1, "one entry for the page");
    expect((await row.innerText()).includes("using Classic color scheme, Voice lines"), `the row says what is in use: ${await row.innerText()}`);
    await row.locator('.badge:has-text("3 files")').waitFor();
    await row.locator(".row-open").click();
    const list = page.locator(".mod-file-list li");
    await list.nth(2).waitFor();
    await page.locator('.manage-files-head:has-text("2 of 3 in use")').waitFor();
    // Switching to the other color scheme leaves the voice lines on.
    await list.nth(1).locator('button:has-text("Use this one")').click();
    await page.waitForFunction(() => document.querySelectorAll(".mod-file-list li")[1]?.classList.contains("in-use"));
    expect((await files()) === JSON.stringify([["Classic color scheme", false], ["Winter Frontier color scheme", true], ["Voice lines", true]]), await files());
    // A file that changes other things can be taken out of use on its own.
    await list.nth(2).locator('button:has-text("Take out of use")').click();
    await page.locator('.manage-files-head:has-text("1 of 3 in use")').waitFor();
    expect((await list.locator('button:has-text("Take out of use")').count()) === 0, "the last file in use stays in use");
    // The update belongs to one file and leaves the others alone.
    await page.locator('.notice:has-text("for Winter Frontier color scheme")').waitFor();
    await list.nth(1).locator('button:has-text("Update")').click();
    await page.waitForFunction(() => document.querySelectorAll(".mod-file-list li")[1]?.textContent.includes("midnight_haze_winter_v2_d4e5f.zip"), null, { timeout: 45_000 });
    expect((await list.count()) === 3, "still three files");
    expect((await files()) === JSON.stringify([["Classic color scheme", false], ["Winter Frontier color scheme", true], ["Voice lines", false]]), await files());
    expect((await page.locator('.notice:has-text("A newer file is available")').count()) === 0, "nothing newer left");
    // The VPKs name the file they came with.
    await page.locator(".vpk-details summary").click();
    await page.locator('.unit-list li:has-text("Voice lines")').waitFor();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("variants: the store marks which files the mod holds and adds another to it", async () => {
    await toLibraryList(page);
    await page.locator(".mod-row").filter({ hasText: "Midnight Haze" }).locator(".row-open").click();
    await page.locator('.modal-foot button:has-text("GameBanana page")').click();
    const main = page.locator(".file-row").first();
    await main.waitFor();
    await page.locator(".entry-files-hint").waitFor();
    expect((await page.locator('.file-row .badge:has-text("Installed, not in use")').count()) === 1, "the file held but not used says so");
    await page.locator(".entry-files-hint button").click();
    await page.locator(".mod-file-list").waitFor();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  // ---- force update --------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("force update: with no update found, the newest file can be put in place of the mod's own, and another file added and used", async () => {
    await toLibraryList(page);
    await page.locator(".mod-row").filter({ hasText: "Neon Infernus" }).locator(".row-open").click();
    const files = page.locator(".modal .other-files");
    await files.locator('button:has-text("Force update")').waitFor();
    await files.locator('button:has-text("Force update")').click();
    const ask = page.locator('.modal:has-text("Update \\"Neon Infernus\\" to")');
    await ask.waitFor();
    const said = await ask.innerText();
    expect(said.includes("keeps its place in the load order") && said.includes("kept as a backup"), said);
    await ask.locator('button:has-text("Update")').click();
    await ask.waitFor({ state: "detached" });
    await files.locator('p:has-text("You have the newest file of this mod")').waitFor({ timeout: 45_000 });
    expect((await files.locator('button:has-text("Force update")').count()) === 0, "nothing newer left");
    // Any other file can be used: it is downloaded into the mod and switched to.
    const other = files.locator("li").filter({ hasText: "_no_fx_" });
    await other.locator('button:has-text("Use this one")').click();
    const held = page.locator(".mod-file-list li");
    await held.nth(1).waitFor({ timeout: 45_000 });
    await held.nth(1).locator('.badge:has-text("In use")').waitFor();
    await held.nth(0).locator('.badge:has-text("Off")').waitFor();
    // Its archive holds several VPKs, so the picker asks which of them.
    const pick = page.locator('[role="dialog"]:has-text("Choose which files to use")');
    await pick.waitFor();
    await pick.locator('button:has-text("Keep as it is")').click();
    await pick.waitFor({ state: "detached" });
    // With two files there is nothing to force: each has its own update.
    expect((await files.locator('button:has-text("Force update")').count()) === 0, "no Force update for a mod with several files");
    // Back to the first file, and the second one removed again.
    await held.nth(0).locator('button:has-text("Use this one")').click();
    await held.nth(0).locator('.badge:has-text("In use")').waitFor();
    await held.nth(1).locator('.badge:has-text("Off")').waitFor();
    await held.nth(1).locator('button[aria-label^="Remove"]').click();
    await page.locator('.modal button:has-text("Remove file")').click();
    await page.waitForFunction(() => !document.querySelector(".mod-file-list"));
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("reinstall: a GameBanana mod's file is downloaded again after a question; a mod added from a file has no Reinstall", async () => {
    await toLibraryList(page);
    await page.locator(".mod-row").filter({ hasText: "Neon Infernus" }).locator(".row-open").click();
    await page.locator('.modal-foot button:has-text("Reinstall")').click();
    const ask = page.locator('.modal:has-text("Reinstall \\"Neon Infernus\\"?")');
    await ask.waitFor();
    const said = await ask.innerText();
    expect(said.includes("is downloaded from GameBanana again and replaces the installed files") && said.includes("on/off state stay"), said);
    await ask.locator('.modal-foot button:has-text("Reinstall")').click();
    await ask.waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // The download is named after the GameBanana page; the force update and the added file before left two finished rows.
    await nav(page, "Downloads");
    await page.waitForFunction(() => document.querySelectorAll(".dl-row").length === 3);
    await page.waitForFunction(() => document.querySelectorAll(".dl-row.dl-done").length === 3, null, { timeout: 45_000 });
    await toLibraryList(page);
    expect((await rowNames()).filter((n) => n === "Neon Infernus").length === 1, "the same mod, not a second one");
    await page.locator(".mod-row").filter({ hasText: "hit_sounds" }).locator(".row-open").click();
    await page.waitForSelector(".modal .replace-files");
    expect((await page.locator('.modal-foot button:has-text("Reinstall")').count()) === 0, "no Reinstall for a mod added from a file");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  // ---- files missing -------------------------------------------------------------------
  page = await openApp(browser, "?missing", problems);
  await check("files missing: mods whose files were deleted outside DCMM are marked and listed, and come back when downloaded or replaced", async () => {
    await toLibraryList(page);
    const notice = page.locator('.notice:has-text("files missing")');
    await notice.waitFor();
    expect((await notice.innerText()).includes("2 mods have files missing"), await notice.innerText());
    const row = (name) => page.locator(".mod-row").filter({ hasText: name });
    expect((await row("Neon Infernus").locator('.badge:has-text("Files missing")').count()) === 1, "the GameBanana mod is marked");
    expect((await row("hit_sounds").locator('.badge:has-text("Files missing")').count()) === 1, "the local mod is marked");
    await notice.locator('button:has-text("Show them")').click();
    await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 2);

    // A GameBanana mod is downloaded again from its page.
    await row("Neon Infernus").locator(".row-open").click();
    const pageNotice = page.locator('.modal .notice:has-text("Files missing:")');
    await pageNotice.waitFor();
    await pageNotice.locator('button:has-text("Download again")').click();
    const ask = page.locator('.modal:has-text("Reinstall \\"Neon Infernus\\"?")');
    await ask.waitFor();
    await ask.locator('.modal-foot button:has-text("Reinstall")').click();
    await ask.waitFor({ state: "detached" });
    await pageNotice.waitFor({ state: "detached", timeout: 45_000 });
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 1);

    // A mod added from files gets its VPKs back with Replace files.
    await row("hit_sounds").locator(".row-open").click();
    expect((await pageNotice.innerText()).includes("Replace files below"), await pageNotice.innerText());
    await nextPickGlobal(["C:\\Mods\\hit_sounds.vpk"]);
    await page.locator('.modal .replace-files button:has-text("Choose files")').click();
    await page.locator('.modal .replace-files button:has-text("Replace the files")').click();
    await pageNotice.waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForSelector('.notice:has-text("files missing")', { state: "detached" });
  });
  await page.context().close();

  // ---- export for other mod managers ---------------------------------------------------
  page = await openApp(browser, "?missing", problems);
  await check("export: the library is saved as a Mod Interchange bundle with the chosen parts; mods with missing files are left out", async () => {
    await toLibraryList(page);
    await page.click('.bulk button:has-text("Export for other mod managers")');
    const dialog = page.locator('.modal:has-text("Export for other mod managers")');
    await dialog.waitFor();
    await dialog.locator('.field:has-text("Mods (7)")').waitFor();
    await dialog.locator('.field:has-text("Profiles (2)")').waitFor();
    await page.waitForFunction(() => !document.querySelector(".modal")?.textContent?.includes("Crosshair presets (…)"));
    await dialog.locator('p:has-text("2 mods with files missing are left out")').waitFor();
    await dialog.locator('.toggle[aria-label="Include crosshair presets"]').click();
    await nextPickGlobal(["C:\\Exports"]);
    await dialog.locator('button:has-text("Choose a folder and export")').click();
    const done = dialog.locator('.notice:has-text("Exported 7 mods, 2 profiles and 0 crosshairs")');
    await done.waitFor();
    expect((await done.innerText()).includes("deadlock-mods-export-"), await done.innerText());
    expect((await dialog.locator('.notice:has-text("Left out: Neon Infernus: its files are missing")').count()) === 1, "says what was left out");
    const asked = await page.evaluate(() => window.__dcmmPreview.exports[0]);
    expect(asked.destination === "C:\\Exports" && asked.profiles === true && asked.crosshairs === false, JSON.stringify(asked));
    await dialog.locator('button:has-text("Open folder")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.some((r) => r.startsWith("export:") && r.includes("deadlock-mods-export-")));
    await dialog.locator('.modal-foot button:has-text("Close")').click();
    await dialog.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- the Steam folder -----------------------------------------------------------------
  {
  // Choosing a folder that is not Steam's logs one error; that line is expected.
  const logged = withRefusals();
  page = await openApp(browser, "", logged);
  await check("steam folder: found automatically at first; a folder chosen by hand is checked, shown, and can be given up again", async () => {
    await settingsSection(page, "Game");
    const field = page.locator(".field").filter({ hasText: "Steam folder" });
    await field.locator('.badge:has-text("found automatically")').waitFor();
    expect((await field.innerText()).includes("C:\\Program Files (x86)\\Steam"), await field.innerText());
    await nextPickGlobal(["E:\\Games\\Library"]);
    await field.locator('button:has-text("Choose Steam folder")').click();
    await page.waitForSelector('.toast:has-text("is not a Steam folder")');
    expect((await field.locator('.badge:has-text("found automatically")').count()) === 1, "a wrong folder is not taken");
    await nextPickGlobal(["E:\\Games\\Steam"]);
    await field.locator('button:has-text("Choose Steam folder")').click();
    await page.waitForSelector('.toast:has-text("Steam folder saved")');
    await field.locator('.badge:has-text("chosen by hand")').waitFor();
    expect((await field.innerText()).includes("E:\\Games\\Steam"), await field.innerText());
    await field.locator('button:has-text("Find it automatically")').click();
    await field.locator('.badge:has-text("found automatically")').waitFor();
    expect((await field.locator('button:has-text("Find it automatically")').count()) === 0, "nothing to give up any more");
  });
  const unexpected = logged.filter((line) => !(line.startsWith("[console]") && line.includes("is not a Steam folder")));
  expect(logged.length - unexpected.length === 1, `the refused folder should be logged once, got ${logged.length - unexpected.length}`);
  problems.push(...unexpected);
  await page.context().close();
  }

  // ---- gameinfo.gi tools --------------------------------------------------------------
  page = await openApp(browser, "?gameinfobroken", problems);
  await check("gameinfo.gi: a check names damage that switching mods off and on mends; back up now, restore (asks first), open in editor and reset with Steam", async () => {
    await settingsSection(page, "Game");
    const tools = page.locator(".gameinfo-tools");
    await tools.locator(`.notice:has-text("DCMM's lines are damaged")`).waitFor();
    const load = page.locator('.toggle[aria-label="Load mods"]');
    await load.click();
    await tools.locator('.notice:has-text("mods are switched off")').waitFor();
    await load.click();
    await tools.locator('.notice:has-text("the game loads the addons folder")').waitFor();
    await tools.locator('button:has-text("Check gameinfo.gi")').click();
    await page.waitForSelector('.toast:has-text("gameinfo.gi looks right")');

    await tools.locator('summary:has-text("Backups (2)")').click();
    await tools.locator('button:has-text("Back up now")').click();
    await page.waitForSelector('.toast:has-text("gameinfo.gi backed up")');
    await tools.locator('summary:has-text("Backups (3)")').waitFor();
    const row = tools.locator(".gameinfo-backup").filter({ hasText: "gameinfo_20261212-180405.gi" });
    expect((await row.locator('.badge:has-text("mods off")').count()) === 1, "a copy says whether it loads mods");
    await row.locator('button:has-text("Restore")').click();
    const ask = page.locator('.modal:has-text("Restore this gameinfo.gi?")');
    await ask.waitFor();
    expect((await ask.innerText()).includes("kept as a backup first"), await ask.innerText());
    await ask.locator('button:has-text("Restore")').click();
    await page.waitForSelector('.toast:has-text("gameinfo.gi restored")');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Load mods"]')?.getAttribute("aria-checked") === "false");
    await tools.locator('.notice:has-text("mods are switched off")').waitFor();

    await tools.locator('button:has-text("Open in editor")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.some((r) => r.startsWith("gameinfo:") && r.endsWith("gameinfo.gi")));
    await tools.locator('button:has-text("Reset with Steam")').click();
    const verify = page.locator('.modal:has-text("Verify the game files in Steam?")');
    await verify.waitFor();
    await verify.locator('button:has-text("Open Steam")').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.includes("steam://validate/1422450"));
  });
  await page.context().close();

  // ---- import from other mod managers --------------------------------------------------
  page = await openApp(browser, "?slowtake", problems);
  await check("import: a bundle's new mods and profiles come in after the library's own; mods already there or with files missing are left out; a leftover copy can be deleted; importing again adds nothing", async () => {
    await toLibraryList(page);
    const before = await rowNames();
    await page.click('.bulk button:has-text("Import from other mod managers")');
    const dialog = page.locator('.modal:has-text("Import from other mod managers")');
    await dialog.waitFor();
    await nextPickGlobal(["C:\\Exports\\deadlock-mods-export-20261201-101500"]);
    await dialog.locator('button:has-text("Choose the exported folder")').click();
    const rowOf = (name) => dialog.locator(".import-row").filter({ hasText: name });
    await rowOf("Ember Wraith").waitFor();
    expect(await rowOf("Ember Wraith").locator("input").isChecked(), "a new mod is picked");
    expect(await rowOf("Sunset Scoreboard").locator("input").isChecked(), "every new mod is picked");
    expect(await rowOf("Brass Automaton Abrams").locator("input").isDisabled(), "a mod in the library cannot be picked");
    await rowOf("Brass Automaton Abrams").locator('text=In your library as "Brass Automaton Abrams"').waitFor();
    expect(await rowOf("Old Crosshair Pack").locator("input").isDisabled(), "a mod with files missing cannot be picked");
    await dialog.locator('.notice:has-text("1 mod had no file on disk")').waitFor();
    await dialog.locator('.field:has-text("Scrims goes into a new profile")').waitFor();
    await dialog.locator('.field:has-text("Default goes into your profile Default")').waitFor();
    await dialog.locator('.toggle[aria-label="Import crosshair presets"]').click();
    await rowOf("Sunset Scoreboard").locator("input").click();
    await dialog.locator('button:has-text("Import 1 mod")').waitFor();
    await rowOf("Sunset Scoreboard").locator("input").click();
    await dialog.locator('button:has-text("Import 2 mods")').click();
    await dialog.locator('.taking:has-text("Adding to the library: 2 of 2 · ")').waitFor();
    await dialog.locator('.notice:has-text("Imported 2 mods and 1 new profile (Scrims)")').waitFor();
    expect((await page.locator(".taking").count()) === 0, "nothing is on its way any more");
    await dialog.locator('.notice:has-text("New mods were added to your profile Default")').waitFor();
    const asked = await page.evaluate(() => window.__dcmmPreview.imports[0]);
    expect(
      asked.path === "C:\\Exports\\deadlock-mods-export-20261201-101500" && asked.options.keys.join() === "gamebanana:mod:61001,local:3f2a91" && asked.options.profiles && !asked.options.crosshairs,
      JSON.stringify(asked),
    );
    expect((await page.evaluate(() => window.__dcmmPreview.stored("crosshairs"))) === null, "no crosshairs were asked for");
    await dialog.locator("text=1 imported mod is a local file").waitFor();

    const stray = dialog.locator(`.notice:has-text("pak21_dir.vpk in the game's addons folder is the same as a file you just imported")`);
    await stray.waitFor();
    await stray.locator('button:has-text("Delete it")').click();
    const ask = page.locator('.modal:has-text("Delete pak21_dir.vpk?")');
    await ask.waitFor();
    expect((await ask.innerText()).includes("cannot be undone"), await ask.innerText());
    await ask.locator('button:has-text("Delete")').click();
    await dialog.locator('.notice:has-text("The leftover copy was deleted")').waitFor();
    await dialog.locator('.modal-foot button:has-text("Done")').click();
    await dialog.waitFor({ state: "detached" });
    const after = await rowNames();
    expect(after.join() === [...before, "Ember Wraith", "Sunset Scoreboard"].join(), after.join());

    await page.click('.bulk button:has-text("Import from other mod managers")');
    await dialog.waitFor();
    await nextPickGlobal(["C:\\Exports\\deadlock-mods-export-20261201-101500\\mod-interchange.json"]);
    await dialog.locator('button:has-text("Choose its mod-interchange.json")').click();
    await rowOf("Ember Wraith").locator('text=In your library as "Ember Wraith"').waitFor();
    expect((await dialog.locator(".import-row input:checked").count()) === 0, "nothing is picked the second time");
    await dialog.locator('.modal-foot button:has-text("Import")').waitFor();
    await dialog.locator('.modal-foot button:has-text("Cancel")').click();
    await dialog.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- right-click menu ----------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("right-click menu: copy a mod's link, show it in the game folder, select it; items fit the mod; Esc closes it", async () => {
    await toLibraryList(page);
    await page.evaluate(() => {
      window.__copied = [];
      navigator.clipboard.writeText = async (text) => {
        window.__copied.push(text);
      };
    });
    const row = (name) => page.locator(".mod-row").filter({ hasText: name });
    const menu = page.locator(".context-menu");
    const item = (label) => menu.getByRole("menuitem", { name: label, exact: true });
    await row("Noir Detective Haze").click({ button: "right" });
    await menu.waitFor();
    const labels = (await menu.locator('button[role="menuitem"]').allInnerTexts()).map((t) => t.trim());
    expect(labels.join() === "Open,Disable,3D preview,Change look,Select,Group…,Copy link,Show in game folder,Save as one VPK…,Open storage folder,Update,Reinstall,Remove", labels.join());
    expect(await item("Open").evaluate((b) => b === document.activeElement), "the first item has the focus");
    await page.keyboard.press("ArrowDown");
    expect(await item("Disable").evaluate((b) => b === document.activeElement), "arrow keys move through the items");
    await item("Copy link").click();
    await menu.waitFor({ state: "detached" });
    await page.waitForSelector('.toast:has-text("Link copied to the clipboard")');
    expect((await page.evaluate(() => window.__copied[0])) === "https://gamebanana.com/mods/5008", "the mod's page");

    await row("Noir Detective Haze").click({ button: "right" });
    await item("Show in game folder").click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.includes("deployed:Noir Detective Haze"));

    // A mod added from a file has no link and no Reinstall.
    await row("hit_sounds").click({ button: "right" });
    expect(await item("Copy link").isDisabled(), "no GameBanana page");
    expect((await item("Reinstall").count()) === 0, "nothing to download again");
    await page.keyboard.press("Escape");
    await menu.waitFor({ state: "detached" });

    // A mod that is off is not in the game folder; Enable goes through the usual questions.
    await row("Midnight Haze").click({ button: "right" });
    expect(await item("Show in game folder").isDisabled(), "a mod that is off is not in the game folder");
    await item("Enable").click();
    const question = page.locator('.modal:has-text("Two skins for Haze")');
    await question.waitFor();
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });

    // Select starts selection mode with that mod chosen.
    await row("Jazz Club Menu Music").click({ button: "right" });
    await item("Select").click();
    await page.waitForSelector('.selection-count:has-text("1 mod selected")');
    expect(await row("Jazz Club Menu Music").locator(".row-select").isChecked(), "the mod is ticked");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".selection-bar", { state: "detached" });
  });
  await page.context().close();

  // ---- a mod as one VPK ----------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("one VPK: a mod is saved as one file, from its window and from the menu", async () => {
    await openMod("Noir Detective Haze");
    await page.evaluate(() => (window.__dcmmNextPick = ["C:\\Mods\\Noir.vpk"]));
    await page.click('.modal button:has-text("Save as one VPK")');
    await page.locator(".toast:has-text('Saved ')").waitFor();
    const saved = () => page.evaluate(() => window.__dcmmPreview.revealed.filter((r) => r.startsWith("vpk:")).join("|"));
    expect((await saved()) === "vpk:Noir Detective Haze:C:\\Mods\\Noir.vpk", await saved());
    expect(/Saved [\d,]+ files?, [\d.]+ [KMG]B\./.test(await page.locator(".toast").first().innerText()), await page.locator(".toast").first().innerText());
    // Cancelled: nothing is saved.
    await page.evaluate(() => (window.__dcmmNextPick = []));
    await page.click('.modal button:has-text("Save as one VPK")');
    await page.waitForTimeout(250);
    expect((await saved()).split("|").length === 1, "a cancelled choice saves nothing");
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
    await page.locator('.mod-card:has-text("Midnight Haze"), .mod-row:has-text("Midnight Haze")').first().click({ button: "right" });
    await page.click('.context-menu button:has-text("Save as one VPK…")');
    await page.waitForFunction(() => window.__dcmmPreview.revealed.some((r) => r === "vpk:Midnight Haze:/preview/Midnight Haze.vpk"));
  });
  await page.context().close();

  // ---- add local mod ------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  const nextPick = (paths) => page.evaluate((p) => (window.__dcmmNextPick = p), paths);
  // A 2x2 red PNG for the cover.
  const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAE0lEQVR4nGP4z8DwnwGM/zMwAAAf7gP9NRsAMwAAAABJRU5ErkJggg==", "base64");

  await check("add local mod: a folder's VPKs are read first, put in order and added as one mod with a name, category and cover", async () => {
    await toLibraryList(page);
    const before = (await rowNames()).length;
    await page.click('.page-head button:has-text("Add local mod")');
    const dialog = page.locator('.modal:has-text("Add local mod")');
    await dialog.waitFor();
    expect(await dialog.locator('.modal-foot button:has-text("Add mod")').isDisabled(), "nothing to add before files are chosen");
    await nextPick(["C:\\Mods\\Haze Miku"]);
    await dialog.locator('button:has-text("Choose a folder")').click();
    await dialog.locator(".local-part").nth(1).waitFor();
    const labels = async () => (await dialog.locator(".local-part .mono").allInnerTexts()).map((t) => t.trim());
    expect((await labels()).join() === "Blue/pak01_dir.vpk,Red/pak01_dir.vpk", (await labels()).join());
    const blue = await dialog.locator(".local-part").first().innerText();
    expect(blue.includes("+ 1 chunk file") && blue.includes("Skin · Haze · 120 files"), blue);
    expect((await dialog.locator('input[aria-label="Name"]').inputValue()) === "Haze Miku", "the folder's name to start from");
    expect((await dialog.locator('select[aria-label="Hero"] option').first().innerText()).includes("Haze (found in the files)"), "the hero found");
    await dialog.locator('button[aria-label="Move Red/pak01_dir.vpk up"]').click();
    expect((await labels()).join() === "Red/pak01_dir.vpk,Blue/pak01_dir.vpk", `moved: ${await labels()}`);
    await dialog.locator('input[aria-label="Name"]').fill("Miku pack");
    await dialog.locator('select[aria-label="Category"]').selectOption("Skins");
    await dialog.locator('input[aria-label="Cover picture file"]').setInputFiles({ name: "cover.png", mimeType: "image/png", buffer: png });
    await dialog.locator('img.local-cover-preview[src^="data:image/jpeg"]').waitFor();
    await dialog.locator('.modal-foot button:has-text("Add mod")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length === n + 1, before);
    const row = page.locator(".mod-row").filter({ hasText: "Miku pack" });
    expect((await row.locator('img[src^="data:image/jpeg"]').count()) === 1, "the cover is the mod's picture");
    await row.locator(".row-open").click();
    const units = (await page.locator(".manage-files .unit-list li .grow").allInnerTexts()).map((t) => t.trim());
    expect(units.join() === "Red/pak01_dir.vpk,Blue/pak01_dir.vpk", `the order chosen: ${units}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });

  await check("add local mod: separate mods are named after their files, an unreadable one is left out, and an archive is added alone", async () => {
    const before = (await rowNames()).length;
    await page.click('.page-head button:has-text("Add local mod")');
    const dialog = page.locator('.modal:has-text("Add local mod")');
    await nextPick(["C:\\Mods\\haze_skin.vpk", "C:\\Mods\\clean_hud.vpk", "C:\\Mods\\broken.vpk"]);
    await dialog.locator('button:has-text("Choose files")').click();
    await dialog.locator(".local-part").nth(2).waitFor();
    expect((await dialog.locator(".local-part").nth(2).innerText()).includes("Cannot be read, so it is left out"), "the unreadable file says so");
    await dialog.locator('p:has-text("1 file cannot be read and is left out")').waitFor();
    await dialog.locator('button[role="radio"]:has-text("2 separate mods")').click();
    expect((await dialog.locator('input[aria-label="Name"]').count()) === 0, "separate mods are named after their files");
    await dialog.locator('.modal-foot button:has-text("Add 2 mods")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length === n + 2, before);
    const names = await rowNames();
    expect(names.includes("haze_skin") && names.includes("clean_hud"), `${names}`);

    await page.click('.page-head button:has-text("Add local mod")');
    await nextPick(["C:\\Mods\\Neon Abrams.zip"]);
    await dialog.locator('button:has-text("Choose files")').click();
    await dialog.locator('span:has-text("Archive: Neon Abrams.zip")').waitFor();
    const nameField = dialog.locator('input[aria-label="Name"]');
    expect((await nameField.inputValue()) === "Neon Abrams", await nameField.inputValue());
    await nameField.fill(" ");
    expect(await dialog.locator('.modal-foot button:has-text("Add mod")').isDisabled(), "a mod needs a name");
    await nameField.fill("Neon");
    await dialog.locator('.modal-foot button:has-text("Add mod")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForFunction(() => [...document.querySelectorAll(".mod-row .row-name")].some((n) => n.textContent.trim() === "Neon"));
  });
  await check("replace files: a local mod's VPKs are replaced after a look at both lists, and it keeps its name and place", async () => {
    await toLibraryList(page);
    const place = (await rowNames()).indexOf("hit_sounds");
    expect(place >= 0, "the preview's local mod");
    await page.locator(".mod-row").filter({ hasText: "hit_sounds" }).locator(".row-open").click();
    const section = page.locator(".modal .replace-files");
    await section.waitFor();
    await nextPick(["C:\\Mods\\hit_sounds_v2.vpk", "C:\\Mods\\extra_hud.vpk", "C:\\Mods\\broken.vpk"]);
    await section.locator('button:has-text("Choose files")').click();
    await section.locator(".replace-new").nth(2).waitFor();
    const now = (await section.locator(".replace-compare > div").first().locator("li").allInnerTexts()).map((t) => t.trim());
    expect(now.join() === "hit_sounds.vpk", `now: ${now}`);
    await section.locator('p:has-text("1 file cannot be read and will be left out")').waitFor();
    expect((await section.innerText()).includes("kept as a backup"), "says the old files are kept");
    await section.locator('button[aria-label="Move extra_hud.vpk up"]').click();
    await section.locator('button:has-text("Replace the files")').click();
    await page.waitForSelector('.toast:has-text("The files of \\"hit_sounds\\" were replaced")');
    await section.locator('button:has-text("Choose files")').waitFor();
    const units = (await page.locator(".modal .manage-files .unit-list li .grow").allInnerTexts()).map((t) => t.trim());
    expect(units.join() === "extra_hud.vpk,hit_sounds_v2.vpk", `the new files in the order chosen: ${units}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await rowNames()).indexOf("hit_sounds") === place, "same place in the library");
    // A GameBanana mod gets its files from GameBanana.
    await page.locator(".mod-row").filter({ hasText: "Noir Detective Haze" }).locator(".row-open").click();
    await page.waitForSelector(".modal .manage-files");
    expect((await page.locator(".modal .replace-files").count()) === 0, "no Replace files for a GameBanana mod");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  // ---- selecting several mods --------------------------------------------------------
  page = await openApp(browser, "", problems);
  const selectionCount = () => page.locator(".selection-count").innerText();
  const waitCount = (text) => page.waitForFunction((t) => document.querySelector(".selection-count")?.textContent?.trim() === t, text);
  const rowOff = (i) => page.locator(".mod-row").nth(i).evaluate((r) => r.classList.contains("off"));

  await check("copy list: the enabled mods, or every mod with the disabled ones marked, one line each with its page", async () => {
    await toLibraryList(page);
    // The page's clipboard is read back from here.
    await page.evaluate(() => {
      window.__copied = [];
      navigator.clipboard.writeText = async (text) => {
        window.__copied.push(text);
      };
    });
    const copied = (n) => page.waitForFunction((count) => window.__copied.length === count && window.__copied[count - 1], n).then((h) => h.jsonValue());
    const names = await rowNames();
    await page.click('.bulk button:has-text("Copy enabled mods")');
    const enabled = (await copied(1)).split("\n");
    expect(enabled.length === names.length - 1, `every enabled mod, one line each: ${enabled.length} lines for ${names.length} mods`);
    expect(enabled[0] === "Neon Infernus: https://gamebanana.com/mods/5004", enabled[0]);
    expect(!enabled.some((l) => l.startsWith("Midnight Haze")), "the disabled mod is left out");
    expect(enabled.includes("hit_sounds (local file)"), `a mod added from a file has no page: ${enabled.join(" | ")}`);
    await page.waitForSelector('.toast:has-text("Copied a list of 8 mods")');
    await page.click('.bulk button:has-text("Copy all mods")');
    const all = (await copied(2)).split("\n");
    expect(all.length === names.length && all[3] === "Midnight Haze (disabled): https://gamebanana.com/mods/7004", `${all[3]} (${all.length} lines)`);
  });

  await check("selection: Shift selects a range, a click on a mod selects it, and the bar disables and enables them together", async () => {
    await toLibraryList(page);
    await page.click('.toolbar button:has-text("Select")');
    await page.waitForSelector(".selection-bar");
    expect((await page.locator(".drag-handle").count()) === 0, "no dragging while selecting");
    expect((await selectionCount()) === "Click mods to select them", await selectionCount());
    const names = await rowNames();
    expect(names[1] === "Noir Detective Haze" && names[3] === "Midnight Haze", `the preview's library: ${names}`);
    const box = (i) => page.locator(".mod-row").nth(i).locator(".row-select");
    await box(0).click();
    await box(2).click({ modifiers: ["Shift"] });
    await waitCount("3 mods selected");
    expect(await box(1).isChecked(), "the mod between the two is selected too");
    // Noir Detective Haze has an update.
    await page.waitForSelector('.selection-bar button:has-text("Update (1)")');
    await page.click('.selection-bar button:has-text("Copy (3)")');
    await page.waitForFunction(() => window.__copied.length === 3);
    const copiedSelection = await page.evaluate(() => window.__copied[2]);
    expect(copiedSelection.split("\n").length === 3 && copiedSelection.startsWith("Neon Infernus: "), copiedSelection);
    await page.click('.selection-bar button:has-text("Disable (3)")');
    await page.waitForFunction(() => [0, 1, 2].every((i) => document.querySelectorAll(".mod-row")[i]?.classList.contains("off")));
    // A click on the mod itself selects it and does not open its page.
    await page.locator(".mod-row").nth(3).locator(".row-open").click();
    await waitCount("4 mods selected");
    expect((await page.locator(".modal").count()) === 0, "the mod's page did not open");
    expect((await page.locator(".mod-row.selected").count()) === 4, "selected rows are marked");
    // Noir and Midnight are both Haze skins: switching both on asks first.
    await page.click('.selection-bar button:has-text("Enable (4)")');
    const question = page.locator('.modal:has-text("Two Haze skins would be on")');
    await question.waitFor();
    const said = await question.innerText();
    expect(said.includes('Haze ("Noir Detective Haze", "Midnight Haze")') && said.includes("higher in the Mods Library wins"), said);
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    expect((await rowOff(1)) && (await rowOff(3)), "Cancel switched nothing on");
    // Without Midnight Haze there is no question.
    await box(3).click();
    await waitCount("3 mods selected");
    await page.click('.selection-bar button:has-text("Enable (3)")');
    await page.waitForFunction(() => [0, 1, 2].every((i) => !document.querySelectorAll(".mod-row")[i]?.classList.contains("off")));
    expect((await page.locator(".modal").count()) === 0, "no question for one skin per hero");
    expect(await rowOff(3), "Midnight Haze stays off");
  });

  await check("selection: select all, clear, Esc leaves; Remove asks first; Update downloads the newer files; cards select too", async () => {
    const count = await page.locator(".mod-row").count();
    await page.click(`.selection-bar button:has-text("Select all ${count}")`);
    await waitCount(`${count} mods selected`);
    await page.click('.selection-bar button:has-text("Clear selection")');
    await waitCount("Click mods to select them");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".selection-bar", { state: "detached" });
    expect((await page.locator(".drag-handle").count()) === count, "dragging is back");

    await page.click('.toolbar button:has-text("Select")');
    const box = (i) => page.locator(".mod-row").nth(i).locator(".row-select");
    await box(count - 1).click();
    await box(count - 2).click();
    await waitCount("2 mods selected");
    const last = (await rowNames()).slice(-2);
    await page.click('.selection-bar button:has-text("Remove (2)")');
    const ask = page.locator('.modal:has-text("Remove 2 mods?")');
    await ask.waitFor();
    await ask.locator('button:has-text("Cancel")').click();
    await ask.waitFor({ state: "detached" });
    expect((await page.locator(".mod-row").count()) === count, "Cancel removed nothing");
    // Esc closed the dialog only: selection mode is still on.
    await page.click('.selection-bar button:has-text("Remove (2)")');
    await ask.waitFor();
    await ask.locator('button:has-text("Remove 2")').click();
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length === n - 2, count);
    const left = await rowNames();
    expect(!left.includes(last[0]) && !left.includes(last[1]), `removed ${last}, left ${left}`);
    await waitCount("Click mods to select them");

    // Cards: a click on the picture selects the mod.
    await page.click('.view-toggle button[aria-label="Grid view"]');
    await page.locator(".mod-grid .mod-card").nth(1).locator(".mod-card-open").click(EDGE);
    await waitCount("1 mod selected");
    expect((await page.locator(".mod-card.selected .mod-name").innerText()).trim() === "Noir Detective Haze", "the second card is selected");
    expect((await page.locator(".modal").count()) === 0, "the mod's page did not open");
    await page.click('.selection-bar button:has-text("Update (1)")');
    await nav(page, "Downloads");
    await page.waitForSelector('.dl-row:has-text("Noir Detective Haze")');
    await toLibraryList(page);
    expect((await page.locator(".selection-bar").count()) === 0, "leaving the page ends selection mode");
  });
  await page.context().close();

  page = await openApp(browser, "?inuse=Midnight", withRefusals());
  await check("selection: when one of the mods cannot be removed, the window shows which ones are gone", async () => {
    await toLibraryList(page);
    const before = await rowNames();
    await page.click('.toolbar button:has-text("Select")');
    const box = (name) => page.locator(`.mod-row:has-text("${name}") .row-select`);
    await box("Neon Infernus").click();
    await box("Midnight Haze").click();
    await waitCount("2 mods selected");
    await page.click('.selection-bar button:has-text("Remove (2)")');
    await page.locator('.modal:has-text("Remove 2 mods?") button:has-text("Remove 2")').click();
    await page.locator('.toast:has-text("a program has a file in it open")').waitFor();
    await page.locator('.mod-row:has-text("Neon Infernus")').waitFor({ state: "detached" });
    const left = await rowNames();
    expect(left.length === before.length - 1 && left.includes("Midnight Haze"), `left: ${left}`);
  });
  await page.context().close();

  // ---- finding a broken mod -----------------------------------------------------------
  page = await openApp(browser, "", problems);
  {
    const bar = page.locator(".search-bar");
    const state = () => page.evaluate(() => window.__dcmmPreview.search());
    const start = async () => {
      await nav(page, "Mods Library");
      await page.click('button:has-text("Find a broken mod")');
      await page.locator('.modal:has(h2:has-text("Find a broken mod")) .search-mods li').first().waitFor();
    };
    const begin = async () => {
      await page.click('.modal button:has-text("Start")');
      await bar.locator("text=Launch 1").waitFor();
    };
    const enabled = () => page.evaluate(() => window.__dcmmPreview.enabledMods());

    await check("broken mod: a search asks its way to the culprit and puts the rest back", async () => {
      await start();
      const before = await enabled();
      const names = await page.locator(".search-mods li").allInnerTexts();
      expect(names.length === before.length && names.length === 8, `${names.length} mods to choose from`);
      await page.locator("text=This takes 4 to 5 launches").waitFor();
      await page.locator('.search-mods li:has-text("Clean Minimap") input').click();
      await page.locator("text=This takes 3 to 5 launches").waitFor();
      await begin();
      await bar.locator("text=All 7 mods in question are off").waitFor();
      expect((await enabled()).join() === before.filter((n) => n === "Clean Minimap").join(), "only the mod that was left out is on");
      let launches = 0;
      for (; launches < 9; launches++) {
        const now = await state();
        if (now.culprits) break;
        const broken = now.on.some((id) => now.mods.find((m) => m.id === id).name === "Brass Automaton Abrams");
        await bar.locator(`button:has-text("${broken ? "Still broken" : "Works now"}")`).click();
        await page.waitForFunction((n) => window.__dcmmPreview.search().answers === n, launches + 1);
      }
      const result = page.locator('.modal:has(h2:has-text("Found it: Brass Automaton Abrams"))');
      await result.locator(`text=It took ${launches} launches`).waitFor();
      expect(launches >= 3 && launches <= 5, `${launches} launches`);
      await result.locator('button:has-text("Switch it off, put the rest back")').click();
      await bar.waitFor({ state: "detached" });
      expect((await enabled()).join() === before.filter((n) => n !== "Brass Automaton Abrams").join(), "everything else is on again");
    });

    await check("broken mod: a crash answers by itself, an answer can be taken back, and Stop puts everything back", async () => {
      const before = await enabled();
      await start();
      await begin();
      await bar.locator('button:has-text("Works now")').click();
      await bar.locator("text=Launch 2").waitFor();
      const round = (await state()).on.join();
      await page.evaluate(() => window.__dcmmPreview.crashNow());
      await page.waitForSelector('.toast:has-text("counted as still broken")');
      await bar.locator("text=Launch 3").waitFor();
      expect((await page.locator('.modal:has-text("closed unexpectedly")').count()) === 0, "the crash window stays away during a search");
      await bar.locator('button[aria-label="Take back the last answer"]').click();
      await bar.locator("text=Launch 2").waitFor();
      expect((await state()).on.join() === round, "the same round again");
      // Switched by hand: the round has to be tried again.
      const name = (await state()).mods[0].name;
      await page.locator(".mod-row, .mod-card").filter({ hasText: name }).first().locator(".toggle").click();
      await bar.locator('button:has-text("Works now")').click();
      await page.waitForSelector('.toast:has-text("switched by hand")');
      expect((await state()).answers === 1, "the answer was not counted");
      await bar.locator('button:has-text("Stop")').click();
      await page.click('.modal button:has-text("Stop")');
      await bar.waitFor({ state: "detached" });
      expect((await enabled()).join() === before.join(), "the mods are as they were");
    });

    await check("broken mod: a problem that is there without mods is not theirs", async () => {
      await start();
      await begin();
      await bar.locator('button:has-text("Still broken")').click();
      const result = page.locator('.modal:has(h2:has-text("Your mods are not the cause"))');
      await result.waitFor();
      await page.keyboard.press("Escape");
      await bar.locator('button:has-text("See the result")').click();
      await result.locator('button:has-text("Put everything back")').click();
      await bar.waitFor({ state: "detached" });
    });
  }
  await page.context().close();

  // ---- the crash check -----------------------------------------------------------------
  page = await openApp(browser, "?crash", problems);
  await check("crash check: a crash is shown with what is different, and each change can be taken back", async () => {
    const dialog = page.locator('.modal:has(h2:has-text("Deadlock closed unexpectedly"))');
    await dialog.locator("text=3 minutes after it started and left a crash report").waitFor();
    await dialog.locator('.notice:has-text("names a file of this mod"):has-text("Brass Automaton Abrams")').waitFor();
    for (const text of ["2 mods were switched on", "Clean Minimap", "Neon Infernus", "autoexec.cfg is different", "The performance config Potato is new or was changed", "-dx11", "Deadlock itself was updated"]) {
      expect((await dialog.innerText()).includes(text), `the window does not say "${text}"`);
    }
    // One mod off, then the other through "all".
    await dialog.locator('.notice .crash-row:has-text("Brass Automaton Abrams") button:has-text("Switch off")').click();
    await dialog.locator('.notice .crash-row:has-text("Brass Automaton Abrams"):has-text("off")').waitFor();
    await dialog.locator('button:has-text("Show crash report")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.includes("crash report"));
    await dialog.locator('.crash-row:has-text("Launch options") button:has-text("Open")').click();
    await dialog.waitFor({ state: "detached" });
    await page.locator(".launch-line").waitFor();
    // Seen, not called a mistake.
    await page.waitForFunction(() => window.__dcmmPreview.crashAnswers.join() === "false");
    await nav(page, "Mods Library");
    const row = page.locator(".mod-row, .mod-card").filter({ hasText: "Brass Automaton Abrams" }).first();
    expect((await row.locator(".toggle").getAttribute("aria-checked")) === "false", "the mod is off");
  });
  await page.context().close();
  page = await openApp(browser, "?crash=plain", problems);
  await check("crash check: without mods and without an earlier session it says so; it can be switched off", async () => {
    const dialog = page.locator('.modal:has(h2:has-text("Deadlock closed unexpectedly"))');
    await dialog.locator("text=41 seconds after it started.").waitFor();
    await dialog.locator("text=No mods were loaded this time").waitFor();
    await dialog.locator("text=nothing to compare with").waitFor();
    await dialog.locator(".confirm-tick input").click();
    await dialog.locator('button:has-text("I closed it myself")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForFunction(() => window.__dcmmPreview.crashAnswers.join() === "true");
    await settingsSection(page, "Mods");
    expect((await page.locator('.toggle[aria-label="Check for crashes after a launch"]').getAttribute("aria-checked")) === "false", "the check is off");
  });
  await page.context().close();

  // ---- Steam updating the game ---------------------------------------------------------
  page = await openApp(browser, "?steamupdate=running", problems);
  await check("game update: while Steam is at work a bar says so and a launch with mods asks first", async () => {
    const bar = page.locator(".game-update-bar");
    await bar.locator("text=Steam is updating Deadlock (43%).").waitFor();
    const launchModded = () => page.click('.titlebar button:has-text("Launch modded")');
    await launchModded();
    await page.locator('.modal:has(h2:has-text("Steam is updating Deadlock"))').waitFor();
    await page.click('.modal button:has-text("Open Steam\'s downloads")');
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.includes("steam://open/downloads"));
    expect((await page.locator(".launch-steps").count()) === 0, "nothing was launched");
    // Steam is done: the bar says so by itself, on every page.
    await nav(page, "Mods Library");
    await page.evaluate(() => window.__dcmmPreview.steam({ state: "none", percent: null, updated: true }));
    await bar.locator("text=Deadlock was updated.").waitFor({ timeout: 10_000 });
    await bar.locator('button:has-text("Patch notes")').click();
    const notes = page.locator('.modal:has(h2:has-text("Deadlock patch notes"))');
    await notes.locator(".patches li").first().waitFor();
    await notes.locator('button:has-text("Close")').click();
    await bar.locator('button[aria-label="Dismiss"]').click();
    await bar.waitFor({ state: "detached" });
    await launchModded();
    await page.waitForSelector(".launch-steps");
  });
  await page.context().close();
  page = await openApp(browser, "?vanilla&steamupdate=updated", problems);
  await check("game update: when the update switched the mods off, one click switches them on again", async () => {
    const bar = page.locator(".game-update-bar");
    await bar.locator("text=/Your \\d+ mods will not load/").waitFor();
    expect((await page.locator('.notice:has-text("Mods are switched off.")').count()) === 0, "the dashboard does not say it a second time");
    await bar.locator('button:has-text("Switch mods on")').click();
    await bar.waitFor({ state: "detached" });
    expect((await page.locator('.notice:has-text("Mods are switched off.")').count()) === 0, "the mods are on");
  });
  await page.context().close();

  // ---- performance configs --------------------------------------------------------------
  page = await openApp(browser, "", problems);
  const perfRow = (name) => page.locator(`.perf-list > li:has-text("${name}")`);
  await check("performance: a pasted config is reviewed, kept, used and turned off again", async () => {
    await nav(page, "Performance");
    await page.locator('.empty:has-text("No configs yet")').waitFor();
    await page.locator("text=No performance config is in use").waitFor();
    await page.click('.page-head button:has-text("Import config")');
    const dialog = page.locator(".modal");
    await page.fill('textarea[aria-label="Config text"]', "hello");
    await dialog.locator('button:has-text("Review")').click();
    await dialog.locator("text=No settings were found").waitFor();
    await page.fill('textarea[aria-label="Config text"]', 'ConVars\n{\n"fps_max" "240"\n"r_shadows" "0"\n"citadel_camera_fov" "110"\nbind "F5" "jpeg"\n}\nSceneSystem\n{\n"MaxAutoPartitions" "2"\n}');
    await dialog.locator('button:has-text("Review")').click();
    await dialog.locator('h2:has-text("What this config changes")').waitFor();
    // Next to the game's own values, in groups; what changes the view of a match starts unticked.
    const line = (name) => dialog.locator(`.perf-rows li:has-text("${name}")`);
    expect((await line("fps_max").locator(".perf-values").innerText()).trim() === "400 →" && (await line("fps_max").locator(".perf-value").inputValue()) === "240", "the game's value and the new one");
    expect((await line("r_shadows").locator(".perf-values").innerText()).trim() === "" && (await line("r_shadows").locator(".perf-value").inputValue()) === "0", "the game's file does not mention this one");
    expect((await dialog.locator('section[data-group="shadows"] li').count()) === 1 && (await dialog.locator('section[data-group="frames"] li').count()) === 1, "settings stand in their groups");
    const tick = (name) => line(name).locator('input[type="checkbox"]');
    expect(!(await tick("citadel_camera_fov").isChecked()) && (await tick("r_shadows").isChecked()), "the camera is off until it is ticked");
    await line("r_shadows").locator('.badge:text-is("not taken")').waitFor();
    await dialog.locator('p:has-text("Deadlock no longer takes r_shadows from gameinfo.gi and keeps its own value.")').waitFor();
    expect(await tick("SceneSystem/MaxAutoPartitions").isDisabled(), "engine sections are off at first");
    await dialog.locator('summary:has-text("1 line is left out")').click();
    await dialog.locator('.perf-left-out li:has-text("bind")').waitFor();
    await dialog.locator('input[placeholder="My config"]').fill("Night config");
    await dialog.locator('button:has-text("Keep and use")').click();
    await dialog.waitFor({ state: "detached" });
    await perfRow("Night config").locator("text=In the game").waitFor();
    await page.locator(".notice:has-text('Night config is in the game: 2 settings changed')").waitFor();
    await perfRow("Night config").locator('button:has-text("Turn off")').click();
    await page.locator("text=No performance config is in use").waitFor();
    expect((await perfRow("Night config").locator('button:has-text("Use")').count()) === 1, "it is kept for the next time");
  });
  await check("performance: what the game itself had before an update is not taken for the author's", async () => {
    await page.click('.page-head button:has-text("Import config")');
    await page.fill('textarea[aria-label="Config text"]', 'GameInfo\n{\nConVars\n{\n"fps_max" "240"\n"sv_minrate" "98304"\n}\n}');
    const dialog = page.locator(".modal");
    await dialog.locator('button:has-text("Review")').click();
    await dialog.locator('.notice:has-text("made from the game\'s file of Oct 13, 2026. 1 setting is the game\'s own from then")').waitFor();
    const line = (name) => dialog.locator(`.perf-rows li:has-text("${name}")`);
    await line("sv_minrate").locator('.badge:text-is("game\'s old value")').waitFor();
    const ticked = async (name) => line(name).locator('input[type="checkbox"]').isChecked();
    expect(!(await ticked("sv_minrate")) && (await ticked("fps_max")), "only the author's own setting is ticked");
    await dialog.locator('button[aria-label="Close"]').click();
    await dialog.waitFor({ state: "detached" });
  });
  await check("performance: a file is read, and deleting the config in use takes it out", async () => {
    await nextPickGlobal(["C:\\Downloads\\Potato PC.cfg"]);
    await page.click('.page-head button:has-text("Import config")');
    await page.click('.modal button:has-text("Open a file")');
    await page.locator('.modal h2:has-text("What this config changes")').waitFor();
    expect((await page.locator('.modal input[placeholder="My config"]').inputValue()) === "Potato PC", "named after its file");
    await page.click('.modal button:has-text("Keep for later")');
    await perfRow("Potato PC").waitFor();
    await page.locator("text=No performance config is in use").waitFor();
    await perfRow("Potato PC").locator('button:has-text("Use")').click();
    await perfRow("Potato PC").locator("text=In the game").waitFor();
    await perfRow("Potato PC").locator('button[aria-label="Copy Potato PC as text"]').click();
    await page.locator('.toast:has-text("Copied as text")').waitFor();
    await perfRow("Potato PC").locator('button[aria-label="Delete Potato PC"]').click();
    await page.locator('.modal:has-text("It is taken out of the game")').locator('button:has-text("Delete")').click();
    await perfRow("Potato PC").waitFor({ state: "detached" });
    await page.locator("text=No performance config is in use").waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?perf&perfupdated", problems);
  await check("performance: after a game update the config is written again; its settings can be ticked off", async () => {
    await nav(page, "Performance");
    const notice = page.locator('.notice:has-text("is not in the game\'s gameinfo.gi")');
    await notice.waitFor();
    await perfRow("Smooth and plain").locator("text=Not in the game yet").waitFor();
    await notice.locator('button:has-text("Write it again")').click();
    await perfRow("Smooth and plain").locator("text=In the game").waitFor();
    await perfRow("Smooth and plain").locator('button:has-text("Details")').click();
    const dialog = page.locator(".modal");
    const line = (name) => dialog.locator(`.perf-rows li:has-text("${name}")`);
    await line("r_gone_with_an_update").locator("text=not in your game").waitFor();
    await dialog.locator("text=1 setting is not known to your version of the game").waitFor();
    // Settings that gameinfo.gi does not change, though the game knows them.
    await line("fps_max").locator('.badge:text-is("your own counts")').waitFor();
    await line("cl_ragdoll_limit").locator('.badge:text-is("your own counts")').waitFor();
    await dialog.locator('p:has-text("2 of these settings are saved with your own settings, and what is saved counts. Change them in the game.")').waitFor();
    await dialog.locator('[role="radio"]:has-text("Without effect 3")').click();
    expect((await dialog.locator(".perf-rows section li").count()) === 3, "the three without effect, by themselves");
    await dialog.locator('[role="radio"]:has-text("All ")').click();
    expect((await line("cl_interp_ratio").locator(".perf-values").innerText()).includes("as in the game"), "a value the game has already");
    expect(await dialog.getByRole("button", { name: "Save", exact: true }).isDisabled(), "nothing to save yet");
    await dialog.locator('input[aria-label="Filter settings"]').fill("shadow");
    expect((await dialog.locator(".perf-rows li").count()) === 2, "the filter leaves the two shadow settings");
    await dialog.locator('section[data-group="shadows"] button:has-text("Untick all")').click();
    await dialog.locator('input[aria-label="Filter settings"]').fill("");
    await dialog.locator('.toggle[aria-label="Change engine sections as well"]').click();
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await dialog.waitFor({ state: "detached" });
    // Four are left of seven, one of them as in the game; and one engine setting.
    await page.locator(".notice:has-text('Smooth and plain is in the game: 4 settings changed')").waitFor();
    expect((await perfRow("Smooth and plain").innerText()).includes("4 settings (3 left out)"), await perfRow("Smooth and plain").innerText());
  });
  await page.context().close();
  page = await openApp(browser, "?perf", problems);
  await check("performance: values are changed, put back and added to, and a copy leaves the config alone", async () => {
    await nav(page, "Performance");
    await perfRow("Smooth and plain").locator('button:has-text("Details")').click();
    const dialog = page.locator(".modal");
    const line = (name) => dialog.locator(`.perf-rows li:has(.mono:text-is("${name}"))`);
    const value = (name) => line(name).locator("input.perf-value");
    await value("fps_max").fill("165");
    await dialog.locator('.segmented button:has-text("Changed by you 1")').click();
    expect((await dialog.locator(".perf-rows li").count()) === 1, "only what was changed");
    await line("fps_max").locator('button[aria-label="Give fps_max its first value back"]').click();
    await dialog.locator("text=None of the settings.").waitFor();
    await dialog.locator('.segmented button:has-text("All 8")').click();
    expect((await value("fps_max").inputValue()) === "240" && (await dialog.getByRole("button", { name: "Save", exact: true }).isDisabled()), "as it was shared");
    // What cannot stand in the file cannot be saved.
    await value("cl_ragdoll_limit").fill('a"b');
    expect((await value("cl_ragdoll_limit").getAttribute("aria-invalid")) === "true" && (await dialog.getByRole("button", { name: "Save", exact: true }).isDisabled()), "no quotes");
    await value("cl_ragdoll_limit").fill("4");
    // One of the player's own, typed as in a .cfg file; true and false get a switch.
    const add = async (name, v) => {
      await dialog.locator('input[aria-label="Name of the new setting"]').fill(name);
      await dialog.locator('input[aria-label="Value of the new setting"]').fill(v);
      await dialog.locator('.perf-add button:has-text("Add")').click();
    };
    await add("what is this", "1");
    await dialog.locator('.perf-add [role="alert"]:has-text("no name of a setting")').waitFor();
    await add("FPS_max", "1");
    await dialog.locator('.perf-add [role="alert"]:has-text("in this config already")').waitFor();
    await add("fps_max_ui 90", "");
    expect((await value("fps_max_ui").inputValue()) === "90", "both from one line");
    await add("cl_aggregate_particles", "true");
    await line("cl_aggregate_particles").locator(".toggle").click();
    await line("cl_aggregate_particles").locator('.toggle[aria-label="cl_aggregate_particles: off (false)"]').waitFor();
    await line("cl_interp_ratio").hover();
    await line("cl_interp_ratio").locator('button[aria-label="Take cl_interp_ratio out of the config"]').click();
    expect((await line("cl_interp_ratio").count()) === 0, "it is gone from the list");
    await dialog.locator('button:has-text("Save as a copy")').click();
    await page.locator('.modal h2:text-is("Smooth and plain (copy)")').waitFor();
    expect((await value("cl_ragdoll_limit").inputValue()) === "4" && (await value("fps_max_ui").inputValue()) === "90", "the copy has the values");
    await page.click('.modal button:has-text("Close")');
    // The first one has its seven settings, one of them left out, as before.
    expect((await perfRow("nightowl").allInnerTexts()).some((t) => t.includes("6 settings (1 left out)")), (await perfRow("nightowl").allInnerTexts()).join(" | "));
    // An empty one of one's own opens at once.
    await page.click('.page-head button:has-text("Import config")');
    await page.click('.modal button:has-text("Start an empty one")');
    await page.locator('.modal h2:text-is("My config")').waitFor();
    await page.locator(".modal >> text=This config has no settings yet").waitFor();
    await page.click('.modal button:has-text("Close")');
  });
  await check("performance: the history undoes the last step and brings older versions back", async () => {
    const history = page.locator(".perf-history");
    const step = (text) => history.locator(`li:has-text("${text}")`);
    await perfRow("Potato").locator('button:has-text("Use")').click();
    await perfRow("Potato").locator("text=In the game").waitFor();
    await perfRow("Potato").locator('button:has-text("Details")').click();
    const dialog = page.locator(".modal");
    await dialog.locator('input[aria-label="Value of fps_max"]').fill("144");
    await dialog.locator('li:has-text("r_shadows") input[type="checkbox"]').click();
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await dialog.waitFor({ state: "detached" });
    await step("Potato changed").locator("text=fps_max 0 → 144 · r_shadows left out").waitFor();
    await page.locator(".notice:has-text('Potato is in the game: 1 setting changed')").waitFor();
    // Back to the values before that change, and that is a step as well.
    await step("Potato changed").locator('button:has-text("As before this")').click();
    await page.locator('.toast:has-text("is as it was then")').waitFor();
    await page.locator(".notice:has-text('Potato is in the game: 2 settings changed')").waitFor();
    await history.locator('button:has-text("Undo the last step")').click();
    await page.locator(".notice:has-text('Potato is in the game: 1 setting changed')").waitFor();
    // A deleted config comes back, and is in use again when the step is undone.
    await perfRow("Potato").locator('button[aria-label="Delete Potato"]').click();
    await page.locator(".modal").locator('button:has-text("Delete")').click();
    await page.locator("text=No performance config is in use").waitFor();
    await step("Potato deleted").locator('button:has-text("Bring it back")').waitFor();
    await history.locator('button:has-text("Undo the last step")').click();
    await perfRow("Potato").locator("text=In the game").waitFor();
    await step("Potato deleted").waitFor({ state: "detached" });
    expect((await history.locator("li").count()) === 4, `${await history.locator("li").count()} steps: copy, own one, used, changed`);
  });
  await page.context().close();
  page = await openApp(browser, "?perf", problems);
  const inGame = (name, value = null) => page.evaluate(([n, v]) => window.__dcmmPreview.videoInGame(n, v), [name, value]);
  await check("performance: a video.txt is brought in, written, and gives the game's own values back", async () => {
    await nav(page, "Performance");
    await nextPickGlobal(["C:\\Downloads\\video.txt"]);
    await page.click('.page-head button:has-text("Import config")');
    await page.click('.modal button:has-text("Open a file")');
    const dialog = page.locator(".modal");
    await dialog.locator("text=4 video settings").waitFor();
    const video = dialog.locator('section[data-group="video"]');
    const line = (name) => video.locator(`li:has(.mono:text-is("${name}"))`);
    // Named and chosen as in the game's menu, next to the game's own values; the author's screen is left out.
    const shadows = line("r_citadel_shadow_quality");
    expect((await shadows.innerText()).includes("Shadow quality") && (await shadows.locator(".perf-values").innerText()).trim() === "Ultra →", await shadows.innerText());
    expect((await shadows.locator("select").inputValue()) === "0" && (await shadows.locator("option:checked").innerText()) === "Low", "the menu's own words");
    await dialog.locator('summary:has-text("1 line is left out")').click();
    await dialog.locator('.perf-left-out li:has-text("setting.defaultres")').waitFor();
    await line("mat_viewportscale").locator('input[type="checkbox"]').click();
    await line("r_post_bloom").locator('.toggle[aria-label="Post process bloom (video setting): off (0)"]').waitFor();
    await dialog.locator('input[placeholder="My config"]').fill("Plain video");
    await dialog.locator('button:has-text("Keep and use")').click();
    await page.locator(".notice:has-text('Plain video is in the game: 0 settings changed, and 3 video settings in video.txt.')").waitFor();
    expect((await inGame("r_citadel_shadow_quality")) === "0" && (await inGame("mat_viewportscale")) === "1.000000" && (await inGame("r_shadows")) === "0", "written, without the one that is off");
    await perfRow("Plain video").locator("text=4 video settings").waitFor();
    await perfRow("Plain video").locator('button:has-text("Turn off")').click();
    await page.locator("text=No performance config is in use").waitFor();
    expect((await inGame("r_citadel_shadow_quality")) === "3" && (await inGame("r_shadows")) === null, "as before");
  });
  await check("performance: what is changed in the game is kept or taken back, and the own file can be put back", async () => {
    await perfRow("Plain video").locator('button:has-text("Use")').click();
    await page.locator(".notice:has-text('3 video settings in video.txt')").waitFor();
    await inGame("r_citadel_shadow_quality", "2");
    await inGame("r_post_bloom", "1");
    await nav(page, "Dashboard");
    await nav(page, "Performance");
    const notice = page.locator('.notice:has-text("You changed 2 video settings in the game")');
    await notice.locator("text=Shadow quality Low → High and Post process bloom 0 → 1").waitFor();
    await notice.locator('button:has-text("Use the config\'s")').click();
    await notice.waitFor({ state: "detached" });
    expect((await inGame("r_citadel_shadow_quality")) === "0", "the config's value again");
    // One of the game's quality presets, chosen in its menu.
    await inGame("useadvanced", "0");
    await inGame("r_citadel_shadow_quality", "3");
    await nav(page, "Dashboard");
    await nav(page, "Performance");
    const preset = page.locator('.notice:has-text("quality preset counts there and not the config")');
    await preset.locator('button:has-text("Use the config\'s")').click();
    await preset.waitFor({ state: "detached" });
    expect((await inGame("useadvanced")) === "1" && (await inGame("r_citadel_shadow_quality")) === "0", "the switch is on again, and the config's value counts");
    await inGame("r_citadel_shadow_quality", "1");
    await nav(page, "Dashboard");
    await nav(page, "Performance");
    await page.locator('.notice:has-text("You changed 1 video setting in the game") button:has-text("Keep mine")').click();
    await page.locator('.toast:has-text("Your choices stay")').waitFor();
    expect((await inGame("r_citadel_shadow_quality")) === "1" && (await page.locator('.notice:has-text("in the game since")').count()) === 0, "left alone");
    // The file from before all of it.
    await page.locator('.perf-own-video button:has-text("Put them back")').click();
    await page.locator('.modal:has-text("leaves the video settings alone from now on")').locator('button:has-text("Put them back")').click();
    await page.locator('.toast:has-text("Your own video settings are back")').waitFor();
    expect((await inGame("r_citadel_shadow_quality")) === "3" && (await page.locator(".perf-own-video").count()) === 0, "back, and nothing left to put back");
    expect(!(await perfRow("Plain video").innerText()).includes("video settings"), "the config writes none any more");
  });
  await check("performance: a config takes the game's video settings of today along", async () => {
    await perfRow("Potato").locator('button:has-text("Details")').click();
    const dialog = page.locator(".modal");
    const video = dialog.locator('section[data-group="video"]');
    await video.locator("text=leaves the game's video settings alone").waitFor();
    await video.locator('button:has-text("Add those my game has now")').click();
    await video.locator("text=6 of 6").waitFor();
    // Two settings of one name are two settings: one for each file.
    await video.locator('input[aria-label="Value of In-game maximum FPS (video setting)"]').fill("120");
    expect((await dialog.locator('input[aria-label="Value of fps_max"]').inputValue()) === "0", "the one in gameinfo.gi is another");
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await dialog.waitFor({ state: "detached" });
    await page.locator('.perf-history li:has-text("Potato changed"):has-text("In-game maximum FPS 120")').waitFor();
    await perfRow("Potato").locator("text=6 video settings").waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?perf&novideo", problems);
  await check("performance: without a video.txt its settings wait for the game", async () => {
    await nav(page, "Performance");
    await perfRow("Potato").locator('button:has-text("Details")').click();
    const dialog = page.locator(".modal");
    await dialog.locator('button:has-text("Add those my game has now")').click();
    await dialog.locator('[role="alert"]:has-text("Deadlock has not written its video settings yet")').waitFor();
    await nextPickGlobal(["C:\\Downloads\\video.txt"]);
    await dialog.locator('button:has-text("From a video.txt")').click();
    await dialog.locator('section[data-group="video"] >> text=4 of 4').waitFor();
    await dialog.getByRole("button", { name: "Save", exact: true }).click();
    await dialog.waitFor({ state: "detached" });
    await perfRow("Potato").locator('button:has-text("Use")').click();
    await page.locator('.notice:has-text("Deadlock has not written its video.txt yet")').waitFor();
    await perfRow("Potato").locator("text=In the game").waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "", problems);
  await check("performance: an archive with several configs asks which one; a translated copy is not offered", async () => {
    await nav(page, "Performance");
    await nextPickGlobal(["C:\\Downloads\\Night configs.zip"]);
    await page.click('.page-head button:has-text("Import config")');
    const dialog = page.locator(".modal");
    await dialog.locator('button:has-text("Open a file")').click();
    await dialog.locator('h2:has-text("2 configs in it")').waitFor();
    const choice = (name) => dialog.locator(`.perf-choices li:has(strong:text-is("${name}"))`);
    expect((await choice("Night (Recommended) (gameinfo.gi)").innerText()).includes("2 settings and 1 video setting · with its video.txt"), await dialog.locator(".perf-choices").innerText());
    await choice("Night Potato (gameinfo.gi)").locator("button").click();
    await dialog.locator('h2:has-text("What this config changes")').waitFor();
    expect((await dialog.locator('input[placeholder="My config"]').inputValue()) === "Night configs: Night Potato", "named after the archive and its folder");
    await dialog.locator('button:has-text("Back")').click();
    await choice("Night (Recommended) (gameinfo.gi)").locator("button").click();
    await dialog.locator('section[data-group="video"] li:has-text("Shadow quality")').waitFor();
    await dialog.locator('button:has-text("Keep for later")').click();
    await perfRow("Night configs: Night (Recommended)").waitFor();
  });
  await check("performance: the address of a GameBanana page brings its config, author and link along", async () => {
    await page.click('.page-head button:has-text("Import config")');
    const dialog = page.locator(".modal");
    const address = dialog.locator('input[aria-label="Address of a GameBanana page"]');
    await address.fill("https://example.com/mods/1");
    await address.press("Enter");
    await dialog.locator("text=That is no address of a GameBanana page").waitFor();
    // A page with two files asks which one; the second has no config.
    await address.fill("gamebanana.com/mods/5001");
    await address.press("Enter");
    await dialog.locator("text=This page has 2 files").waitFor();
    await dialog.locator(".perf-choices li").nth(1).locator("button").click();
    await dialog.locator("text=There is no performance config in it").waitFor();
    await dialog.locator(".perf-choices li").nth(0).locator("button").click();
    await dialog.locator('h2:has-text("2 configs in it")').waitFor();
    await dialog.locator(".perf-choices li").nth(0).locator("button").click();
    const author = await dialog.locator('input[placeholder="Who made it"]').inputValue();
    expect(author !== "", "the author's name");
    await dialog.locator('input[placeholder="My config"]').fill("From a page");
    await dialog.locator('button:has-text("Keep and use")').click();
    await perfRow("From a page").locator("text=In the game").waitFor();
    expect((await perfRow("From a page").innerText()).includes(`by ${author}`), "said in the list");
    await perfRow("From a page").locator('button[aria-label="Open the GameBanana page of From a page"]').click();
    await page.waitForFunction(() => window.__dcmmPreview.openedLinks.at(-1)?.includes("/mods/5001"));
    // Where to find more of them.
    await page.click('.page-head button:has-text("Find configs")');
    await page.waitForFunction(() => window.__dcmmPreview.listQueries.at(-1)?.search === "fps");
  });
  await page.context().close();
  page = await openApp(browser, "?configdl=only", problems);
  /** Downloads the first mod of the store that has a single file. */
  const getMod = async () => {
    await nav(page, "Mods Store");
    const free = page.locator(".mod-grid .mod-card").filter({ has: page.locator(".card-action:not(:disabled)") });
    await storeCards(page);
    for (const name of (await free.locator(".mod-name").allInnerTexts()).map((t) => t.trim()).slice(0, 8)) {
      await page.locator(".mod-grid .mod-card").filter({ hasText: name }).first().locator(".card-action").click();
      const handle = await page.waitForFunction((n) => (document.querySelector(".gb-details") ? "details" : [...document.querySelectorAll(".toast")].some((t) => t.textContent?.includes(`Downloading "${n}"`)) ? "download" : null), name);
      if ((await handle.jsonValue()) === "download") return name;
      await page.keyboard.press("Escape");
      await page.waitForSelector(".gb-details", { state: "detached" });
    }
    throw new Error("no mod with one file among the first eight");
  };
  await check("performance: a download that is a config and no mod says so and can be looked at", async () => {
    const name = await getMod();
    const toast = page.locator('.toast:has-text("This is a performance config, not a mod")');
    await toast.waitFor({ timeout: 60_000 });
    // With a mod's page open, that one makes room.
    await page.locator(".mod-grid .mod-card .mod-card-open").first().click(EDGE);
    await page.waitForSelector(".gb-details");
    await toast.locator('button:has-text("Look at the config")').click();
    await page.locator('.modal h2:has-text("2 configs in it")').waitFor();
    await page.waitForSelector(".gb-details", { state: "detached" });
    await page.locator(".modal .perf-choices button").first().click();
    expect((await page.locator('.modal input[placeholder="My config"]').inputValue()).startsWith(name), "named after the page");
    await page.click('.modal button[aria-label="Close"]');
    // The same from the Downloads page, any time later.
    await nav(page, "Downloads");
    const row = page.locator(".dl-row").filter({ hasText: name });
    expect((await row.innerText()).includes("Downloaded") && !(await row.innerText()).includes("Installed"), await row.innerText());
    await row.locator('button:has-text("Look at the config")').click();
    await page.locator('.modal h2:has-text("2 configs in it")').waitFor();
    await page.click('.modal button[aria-label="Close"]');
    expect((await page.locator(".modal").count()) === 0, "closed for good");
  });
  await page.context().close();
  page = await openApp(browser, "?perf&gamerunning", problems);
  await check("performance: while Deadlock runs the change waits until it is closed", async () => {
    await nav(page, "Performance");
    await perfRow("Potato").locator('button:has-text("Use")').click();
    await page.locator('.toast:has-text("goes into the game when Deadlock is closed")').waitFor();
    await perfRow("Potato").locator("text=Not in the game yet").waitFor();
    expect(await page.locator('.notice button:has-text("Write it again")').isDisabled(), "not while the game reads the file");
    await page.evaluate(() => window.__dcmmPreview.closeGame());
    await perfRow("Potato").locator("text=In the game").waitFor({ timeout: 15_000 });
  });
  await page.context().close();

  // ---- servers: the map one needs, and who is playing ----------------------------------
  page = await openApp(browser, "?mapmod", problems);
  const addServer = async (address, name) => {
    await page.click('button:has-text("Add server"), button:has-text("Add a server")');
    await page.fill('#server-add-form input.mono', address);
    await page.fill('#server-add-form input:not(.mono)', name);
    await page.click('.modal-foot button:has-text("Add")');
    await page.locator(`.server-row:has-text("${name}")`).waitFor();
  };
  const serverRow = (name) => page.locator(`.server-row:has-text("${name}")`);
  const joinedServers = () => page.evaluate(() => window.__dcmmPreview.joined);
  const ownServers = () => page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
  const shownServers = () => page.locator('.server-list[aria-label="Community servers"] .server-row strong').allInnerTexts();
  await check("servers: the public list comes first and can be searched, narrowed and sorted", async () => {
    await nav(page, "Server Browser");
    await page.waitForSelector('.server-list[aria-label="Community servers"] .server-row');
    expect((await shownServers())[0] === "Lantern Street | Free for all" && (await shownServers()).length === 8, `most players first: ${await shownServers()}`);
    const line = page.locator('.page-inner > .muted[role="status"]');
    expect((await line.innerText()) === "8 servers, 35 players on them", await line.innerText());
    // The servers answer for themselves: ping, password, or not at all.
    await serverRow("Lantern Street").locator('.server-ping:has-text("48 ms")').waitFor();
    await serverRow("Friends of Baba").locator('.badge:has-text("Password")').waitFor();
    await serverRow("Quiet corner").locator('.server-ping:has-text("no reply")').waitFor();
    expect((await serverRow("Jump school").innerText()).includes("You do not have this map") && (await serverRow("Jump school").innerText()).includes("Own files"), await serverRow("Jump school").innerText());
    await page.selectOption('select[aria-label="Order"]', "ping");
    expect((await shownServers()).slice(0, 2).join() === "Jump school for beginners,Lantern Street | Free for all" && (await shownServers()).at(-1) === "Quiet corner", `closest first: ${await shownServers()}`);
    // One filter after the other.
    await page.click('.server-filters button:has-text("With players")');
    expect((await shownServers()).length === 5, "with players");
    await page.click('.server-filters button:has-text("Room for me")');
    expect(!(await shownServers()).includes("Rooftop runners"), "a full one is left out");
    await page.click('.server-filters button:has-text("No password")');
    await page.click('.server-filters button:has-text("I have the map")');
    expect((await shownServers()).join() === "Lantern Street | Free for all", `what is left: ${await shownServers()}`);
    await page.selectOption('select[aria-label="Country"]', { label: "Lithuania (1)" });
    await page.click('.empty button:has-text("Show all")');
    expect((await shownServers()).length === 8, "all again");
    await page.fill('input[aria-label="Search servers"]', "harbor");
    expect((await shownServers()).join() === "Hero wars, new every week", "a map is found by its name");
    await page.fill('input[aria-label="Search servers"]', "");
  });
  await check("servers: games people host at home stand folded below the servers, and are not asked until they are shown", async () => {
    const homes = page.locator(".server-homes");
    expect((await homes.innerText()).includes("3 more games on players' own PCs"), await homes.innerText());
    expect((await page.locator('.server-list[aria-label="Games on players\' own PCs"]').count()) === 0, "folded at first");
    await homes.locator('button:has-text("Show them")').click();
    const rows = page.locator('.server-list[aria-label="Games on players\' own PCs"] .server-row');
    await page.waitForFunction(() => [...document.querySelectorAll(".server-homes .server-ping")].filter((p) => p.textContent === "no reply").length === 3);
    expect((await rows.count()) === 3 && (await rows.first().innerText()).includes("(+9 bots)"), await rows.first().innerText());
    // The filters go for them as well, and the servers keep their own count.
    await page.fill('input[aria-label="Search servers"]', "osic");
    await page.waitForFunction(() => document.querySelectorAll(".server-homes .server-row").length === 1);
    expect((await homes.innerText()).includes("1 more game on") && (await page.locator('.page-inner > .muted[role="status"]').innerText()).startsWith("0 of 8 servers"), await homes.innerText());
    await page.fill('input[aria-label="Search servers"]', "");
    await homes.locator('button:has-text("Hide them")').click();
    await rows.first().waitFor({ state: "detached" });
    expect((await serverRow("Tag, you are it").innerText()).includes("(+1 bot)"), "one bot is no bots");
  });
  await check("servers: one of the public list is joined, and kept in one's own list", async () => {
    await serverRow("Lantern Street").locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "203.0.113.20:27015");
    await serverRow("Friends of Baba").locator('button:has-text("Join")').click();
    await page.fill('#server-join-form input[type="password"]', "pumpkin");
    await page.click('.modal-foot button:has-text("Join")');
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "203.0.113.23:27015");
    await serverRow("Lantern Street").locator('button[aria-label^="Keep"]').click();
    await serverRow("Lantern Street").locator('button[aria-label$="is in your list"]').waitFor();
    // Without the ping nobody is asked.
    await page.click('.server-filters button:has-text("Ping: on")');
    await page.waitForFunction(() => ![...document.querySelectorAll(".server-ping")].some((p) => /ms|reply/.test(p.textContent)));
    expect((await page.locator('select[aria-label="Order"]').inputValue()) === "players", "nothing to sort by any more");
    await ownServers();
    await page.locator('.server-list[aria-label="Your servers"] .server-row:has-text("Lantern Street") .server-ping:has-text("48 ms")').waitFor();
    await page.click('button[aria-label^="Forget Lantern Street"]');
    await page.click('.modal-foot button:has-text("Forget")');
    await page.waitForSelector('.server-row:has-text("Lantern Street")', { state: "detached" });
  });
  await check("servers: a map nobody here has is said, looked for in the store, or joined anyway", async () => {
    await nav(page, "Server Browser");
    await addServer("jump.example.com", "Jumpers");
    await serverRow("Jumpers").locator('.server-map:has-text("You do not have this map")').waitFor();
    await serverRow("Jumpers").locator('button:has-text("Join")').click();
    const question = page.locator('.modal:has(h2:has-text("You do not have the map dl_jump_school"))');
    await question.waitFor();
    await question.locator('button:has-text("Cancel")').click();
    const before = (await joinedServers()).length;
    expect((await joinedServers()).at(-1) !== "jump.example.com", "Cancel does not join");
    await serverRow("Jumpers").locator('button:has-text("Join")').click();
    await question.locator('button:has-text("Join anyway")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 1 && window.__dcmmPreview.joined.at(-1) === "jump.example.com", before);
    await serverRow("Jumpers").locator('button:has-text("Join")').click();
    await question.locator('button:has-text("Look in the store")').click();
    await page.locator('h1:has-text("Mods Store")').waitFor();
    await page.waitForFunction(() => document.querySelector('input[type="search"], input[placeholder*="Search"]')?.value === "jump school");
  });
  await check("servers: a map of a mod that is off is switched on before joining, with the mods in place", async () => {
    await nav(page, "Mods Library");
    const mod = page.locator('.mod-row:has-text("Rooftop Arena"), .mod-card:has-text("Rooftop Arena")').first();
    await mod.locator('.toggle[aria-checked="true"]').click();
    await mod.locator('.toggle[aria-checked="false"]').waitFor();
    await nav(page, "Server Browser");
    await addServer("arena.example.com", "Arena night");
    const line = serverRow("Arena night").locator(".server-map");
    await line.locator("text=which is switched off").waitFor();
    await serverRow("Arena night").locator('button:has-text("Join")').click();
    await page.locator('.modal:has(h2:has-text("This server plays rooftop_arena"))').locator('button:has-text("Enable and join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "arena.example.com with mods");
    await page.waitForFunction(() => ![...document.querySelectorAll(".server-map")].some((l) => l.textContent.includes("which is switched off")));
    // Now that the mod is on nothing is asked any more.
    await serverRow("Arena night").locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.filter((j) => j === "arena.example.com with mods").length === 2);
    await line.locator('button:has-text("Rooftop Arena")').click();
    await page.locator('.modal h2:has-text("Rooftop Arena")').waitFor();
    await page.keyboard.press("Escape");
  });
  await check("servers: the players of a server, a server that does not answer, and the command for friends", async () => {
    await addServer("mid.example.com:27020", "Midtown nights");
    const row = serverRow("Midtown nights");
    expect((await row.locator(".server-map").count()) === 0, "nothing to say about one of the game's own maps");
    await row.locator('button[title="Who is playing"]').click();
    await page.waitForSelector('.server-more table[aria-label="Players"] tbody tr');
    const rows = await page.locator(".server-more tbody tr").allInnerTexts();
    expect(rows.length === 3 && rows[0].includes("nightowl") && rows[0].includes("1 h 10 min") && rows[2].includes("joining"), `players: ${rows}`);
    await serverRow("Arena night").locator('button[title="Who is playing"]').click();
    await page.locator('.server-more:has-text("no reply (offline, or queries are blocked)")').waitFor();
    expect((await page.locator(".server-more").count()) === 1, "one list at a time");
    await row.locator('button[aria-label="Copy the command to join Midtown nights"]').click();
    await page.locator('.toast:has-text("connect mid.example.com:27020")').waitFor();
  });
  await check("servers: one behind Steam's relays is asked nothing, and nobody calls it offline", async () => {
    const row = serverRow("Blue lane with friends");
    expect((await row.locator(".server-ping").innerText()) === "Steam relay" && (await row.locator('button[title="Who is playing"]').count()) === 0, await row.innerText());
    expect((await row.locator(".server-state").getAttribute("title")).includes("answers no questions") && !/reply|offline/i.test(await row.innerText()), await row.innerText());
    await page.click('.page-head button:has-text("Refresh")');
    await soon(() => page.locator('.page-head button:has-text("Refresh")').isEnabled(), "the servers were asked again");
    await row.locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "[A:1:3481551874:53236]");
    const asked = await page.evaluate(() => window.__dcmmPreview.askedServers);
    expect(asked.length > 0 && !asked.some((a) => a.startsWith("[")), `asked: ${asked}`);
    await row.locator('button[aria-label^="Copy the command"]').click();
    await page.locator('.toast:has-text("connect [A:1:3481551874:53236]")').waitFor();
  });
  await check("servers: an open game is closed for one behind relays, or gets the command from the player; nothing happens before that is said", async () => {
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
    await page.locator('button:has-text("Stop game")').waitFor();
    const question = page.locator('.modal:has(h2:text-is("Close Deadlock first?"))');
    const join = serverRow("Blue lane with friends").locator('button:has-text("Join")');
    const before = (await joinedServers()).length;
    await join.click();
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    await join.click();
    await question.locator('button:has-text("Copy the command")').click();
    await page.locator('.toast:has-text("for Deadlock\'s console (F7)")').first().waitFor();
    expect((await joinedServers()).length === before && (await page.locator('button:has-text("Stop game")').count()) === 1, "nothing is joined, and the game stays open");
    await join.click();
    await question.locator('button:has-text("Close Deadlock and join")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 1 && window.__dcmmPreview.joined.at(-1) === "[A:1:3481551874:53236]", before);
    await page.locator('button:has-text("Stop game")').waitFor({ state: "detached" });
  });
  await check("servers: a Steam address is added as friends send it, with the password the server cannot tell of; anything else is refused with a reason", async () => {
    const add = page.locator('.modal:has(h2:text-is("Add a server"))');
    await page.click('button:has-text("Add server")');
    for (const [wrong, why] of [
      ["[A:1:1]", "is not a server's Steam address"],
      ["[A:1:1:1] +exec x", "with nothing before or after it"],
      ["[U:1:1]", "is the Steam ID of a player"],
    ]) {
      await page.fill("#server-add-form input.mono", wrong);
      expect((await add.locator('input[type="checkbox"]').count()) === 0, `${wrong} is taken for a Steam address`);
      await add.locator('button:has-text("Add")').click();
      await page.locator(`.toast:has-text("${why}")`).first().waitFor();
      expect(await add.isVisible(), "it can be typed again");
    }
    await page.fill("#server-add-form input.mono", "connect [A:1:77:88]");
    await add.locator('.field-hint:has-text("a new one at every start")').waitFor();
    await add.locator('.confirm-tick:has-text("has a password") input').check();
    await page.fill("#server-add-form input:not(.mono):not([type=checkbox])", "Closed night");
    await add.locator('button:has-text("Add")').click();
    const row = serverRow("Closed night");
    await row.locator('.badge:has-text("Password")').waitFor();
    expect((await row.locator(".mono").innerText()) === "[A:1:77:88]", await row.innerText());
    // A password that would be more than a password on a command line.
    await row.locator('button:has-text("Join")').click();
    await page.fill('#server-join-form input[type="password"]', 'x" +exec y');
    await page.click('.modal-foot button:has-text("Join")');
    await page.locator('.toast:has-text("no spaces, quotes or semicolons")').waitFor();
    await page.fill('#server-join-form input[type="password"]', "pumpkin");
    await page.click('.modal-foot button:has-text("Join")');
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "[A:1:77:88]" && window.__dcmmPreview.joinPasswords.at(-1) === "pumpkin");
    await page.waitForSelector("#server-join-form", { state: "detached" });
  });
  await check("servers: the address of a server in one's own list can be changed, because one behind relays gets a new one at every start", async () => {
    const rows = page.locator('.server-list[aria-label="Your servers"] .server-row');
    const before = await rows.allInnerTexts();
    await serverRow("Closed night").locator('button[title^="Change"]').click();
    const change = page.locator('.modal:has(h2:text-is(\'Change "Closed night"\'))');
    expect((await change.locator("input.mono").inputValue()) === "[A:1:77:88]" && (await change.locator('input[type="checkbox"]').isChecked()), "what is known about it");
    await change.locator("input.mono").fill("[G:1:12345678]");
    await change.locator('.field-hint:has-text("stays the same")').waitFor();
    await change.locator('input[type="checkbox"]').uncheck();
    await change.locator('button:has-text("Save")').click();
    await serverRow("Closed night").locator('.mono:text-is("[G:1:12345678]")').waitFor();
    expect((await serverRow("Closed night").locator(".badge").count()) === 0, "no password any more");
    const after = await rows.allInnerTexts();
    expect(after.length === before.length && after.findIndex((t) => t.includes("Closed night")) === before.findIndex((t) => t.includes("Closed night")), "it stays where it was");
    await serverRow("Closed night").locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "[G:1:12345678]");
    // The name of a server that says its own can be left out.
    await serverRow("Jumpers").locator('button[title^="Change"]').click();
    await page.locator("#server-add-form input:not(.mono)").fill("");
    await page.click('.modal-foot button:has-text("Save")');
    await serverRow("Practice Range EU").nth(1).waitFor();
  });
  await page.context().close();
  page = await openApp(browser, "?slowfiles", problems);
  const filesDialog = (name) => page.locator(`.modal:has(h2:has-text('Files for "${name}'))`);
  const lastJoined = () => page.evaluate(() => window.__dcmmPreview.joined.at(-1));
  await check("servers: what a server needs is listed first, and nothing is joined when that is called off", async () => {
    await nav(page, "Server Browser");
    // Everything it needs is here already.
    await serverRow("Tag, you are it").locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "203.0.113.26:27015 with mods with files");
    // Only what Deadworks itself adds: no stranger's computer, no warning.
    await serverRow("Hero wars").locator('button:has-text("Join")').click();
    let dialog = filesDialog("Hero wars");
    await dialog.waitFor();
    expect((await dialog.locator(".server-files li").allInnerTexts()).join().includes("Deadworks' additions to the game's interface") && (await dialog.locator(".notice").count()) === 0, await dialog.innerText());
    await dialog.locator('input[type="checkbox"]').uncheck();
    await dialog.locator('button:has-text("Join without them")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.at(-1) === "203.0.113.24:27015 with files");
    // One with files of its own.
    await serverRow("Jump school").locator('button:has-text("Join")').click();
    dialog = filesDialog("Jump school");
    await dialog.waitFor();
    const files = await dialog.locator(".server-files li").allInnerTexts();
    expect(files.length === 4 && files[0].includes("dl_jump_school") && files[0].includes("46.1 MB") && files[1].includes("DCMM leaves it alone") && files[2].includes("You have another version"), files.join(" | "));
    expect((await dialog.locator(".notice").innerText()).includes("files.jumpschool.example"), "whose computer it is");
    await dialog.locator('button:has-text("Download and join (49.0 MB)")').click();
    await dialog.locator('.server-fetch:has-text("Downloading dl_jump_school (1 of 3)")').waitFor();
    await dialog.locator('.modal-foot button:has-text("Cancel")').click();
    await dialog.waitFor({ state: "detached" });
    await page.waitForTimeout(1200);
    expect((await lastJoined()) === "203.0.113.24:27015 with files", `nothing was joined: ${await lastJoined()}`);
  });
  await page.context().close();
  page = await openApp(browser, "", problems);
  await check("servers: files are fetched, another build of one is the player's choice, and Settings deletes them all", async () => {
    await nav(page, "Server Browser");
    await serverRow("Jump school").locator('button:has-text("Join")').click();
    await filesDialog("Jump school").locator('button:has-text("Download and join")').click();
    const question = page.locator('.modal:has(h2:has-text("Another build of jump_signs"))');
    await question.locator('button:has-text("Take it anyway")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.join() === "203.0.113.22:27015 with mods with files");
    // The map that is the player's own is still another one, which was said once.
    await serverRow("Jump school").locator('button:has-text("Join")').click();
    await page.waitForFunction(() => window.__dcmmPreview.joined.length === 2);
    expect((await page.locator(".modal").count()) === 0, "nothing is asked again");
    await settingsSection(page, "Storage");
    const row = page.locator('.field:has-text("Files of community servers")');
    expect((await row.innerText()).includes("3 maps and addons"), await row.innerText());
    await row.locator('button:has-text("Delete them")').click();
    await page.click('.modal-foot button:has-text("Delete")');
    await row.waitFor({ state: "detached" });
  });
  await check("servers: one with another version of the game is marked in the list, and joining it says what will happen", async () => {
    await nav(page, "Server Browser");
    await serverRow("Tournament practice").locator('.badge:has-text("Other version")').waitFor();
    expect((await page.locator('.server-entry .badge:has-text("Other version")').count()) === 1, "only that one");
    await serverRow("Tournament practice").locator('button:has-text("Join")').click();
    const dialog = page.locator(`.modal:has(h2:text-is('Join "Tournament practice"?'))`);
    await dialog.locator('.notice:has-text("runs another version of Deadlock than you do")').waitFor();
    expect((await dialog.locator(".server-files, .server-fetch").count()) === 0 && (await dialog.locator('button:has-text("Download")').count()) === 0, "there is nothing to fetch");
    await dialog.locator('button:has-text("Cancel")').click();
    await dialog.waitFor({ state: "detached" });
    const joined = await page.evaluate(() => window.__dcmmPreview.joined.length);
    await serverRow("Tournament practice").locator('button:has-text("Join")').click();
    await dialog.locator('button:has-text("Join anyway")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 1 && window.__dcmmPreview.joined.at(-1).startsWith("203.0.113.27:27015"), joined);
  });
  await page.context().close();
  page = await openApp(browser, "?nocommunity", problems);
  await check("servers: when the public list cannot be loaded that is said, and one's own is there all the same", async () => {
    await nav(page, "Server Browser");
    await page.locator('.empty:has-text("The list could not be loaded")').locator("text=api.deadworks.net answered with HTTP 503").waitFor();
    await page.locator('.empty button:has-text("Try again")').click();
    await page.locator('.empty:has-text("The list could not be loaded")').waitFor();
    await ownServers();
    await addServer("mid.example.com", "Midtown nights");
  });
  await page.context().close();

  // ---- servers: one with a card, which says where it is now --------------------------------
  page = await openApp(browser, "", problems);
  const HARBOR = "https://cards.example.com/harbor.json";
  const setCard = (address, card) => page.evaluate(([a, c]) => { window.__dcmmPreview.cards[a] = typeof c === "string" ? c : { ...window.__dcmmPreview.cards[a], ...c }; }, [address, card]);
  const cardRow = (name) => page.locator(`.server-row:has-text("${name}")`);
  const joinedWhere = () => page.evaluate(() => window.__dcmmPreview.joined);
  const joinedNow = (what) => page.waitForFunction((w) => window.__dcmmPreview.joined.at(-1) === w, what);
  const joinButton = (name) => cardRow(name).locator('button:has-text("Join")');
  await check("servers with a card: the list shows what the card says, and never that the server is on", async () => {
    await nav(page, "Server Browser");
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
    const row = cardRow("Harbor defense");
    // The address of the card, not the one of yesterday.
    await row.locator('.mono:text-is("[A:1:3481551874:53236]")').waitFor();
    const text = await row.innerText();
    expect(/dl_midtown · Started (today|yesterday) at \d/.test(text) && text.includes("Steam relay") && !/online|offline|reply/i.test(text), text);
    expect((await row.locator(".server-state").getAttribute("title")).includes("its card") && (await row.locator('button[title="Who is playing"]').count()) === 0, "nothing it cannot know");
    await row.locator('button[aria-label^="Copy the command"]').click();
    await page.locator('.toast:has-text("connect [A:1:3481551874:53236]")').waitFor();
  });
  await check("servers with a card: Join reads the card again, fetches what the server needs after a yes, and goes to where it is now", async () => {
    // The server was started again since the list was looked at.
    await setCard(HARBOR, { address: "[A:1:99:100]" });
    await joinButton("Harbor defense").click();
    const files = page.locator(`.modal:has(h2:text-is('Files for "Harbor defense"'))`);
    await files.locator("text=additions to the game's interface").waitFor();
    expect((await joinedWhere()).length === 0 && (await files.locator('.notice:has-text("Nobody has looked at them")').count()) === 0, "nothing before a yes, and no stranger's computer");
    await files.locator('button:has-text("Download and join")').click();
    await joinedNow("[A:1:99:100] with mods with files");
    await cardRow("Harbor defense").locator('.mono:text-is("[A:1:99:100]")').waitFor();
    // The next time everything is here, and the card is read all the same.
    await setCard(HARBOR, { address: "[A:1:101:102]" });
    await joinButton("Harbor defense").click();
    await joinedNow("[A:1:101:102] with mods with files");
    expect((await page.evaluate(() => window.__dcmmPreview.cardsRead)).length === 2, "once for each Join");
  });
  await check("servers with a card: with Deadlock open, Join offers to close it, because it looks for a server's files only when it starts", async () => {
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
    await page.locator('button:has-text("Stop game")').waitFor();
    const question = page.locator('.modal:has(h2:text-is("Close Deadlock first?"))');
    const before = (await joinedWhere()).length;
    await joinButton("Harbor defense").click();
    await question.locator("text=/looks for that only when it starts.*parts of the server are missing then/").waitFor();
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    await joinButton("Harbor defense").click();
    await question.locator('button:has-text("Copy the command")').click();
    await page.locator('.toast:has-text("connect [A:1:101:102]")').waitFor();
    expect((await joinedWhere()).length === before && (await page.locator('button:has-text("Stop game")').count()) === 1, "nothing is joined, and the game stays open");
    await joinButton("Harbor defense").click();
    await question.locator('button:has-text("Close Deadlock and join")').click();
    await joinedNow("[A:1:101:102] with mods with files");
    await page.locator('button:has-text("Stop game")').waitFor({ state: "detached" });
    // One with an open port can be joined as it is, too: Steam tells the game.
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Community servers")');
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
    await page.locator('button:has-text("Stop game")').waitFor();
    await joinButton("Hero wars").click();
    await question.locator('button:has-text("Join as it is")').click();
    await joinedNow("203.0.113.24:27015");
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.locator('button:has-text("Stop game")').waitFor({ state: "detached" });
    await page.click('[aria-label="Which servers"] [role="tab"]:has-text("Your list")');
  });
  await check("servers with a card: a card that cannot be read says why, and the last known address can be tried", async () => {
    await setCard(HARBOR, "cards.example.com took too long to answer. Check your connection and try again.");
    const question = page.locator(`.modal:has(h2:text-is('Nobody can say where "Harbor defense" is now'))`);
    const before = (await joinedWhere()).length;
    await joinButton("Harbor defense").click();
    await question.locator("text=/took too long to answer.*The last address DCMM knows is from (today|yesterday) at \\d/").waitFor();
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    expect((await joinedWhere()).length === before, "Cancel joins nothing");
    await joinButton("Harbor defense").click();
    await question.locator('button:has-text("Try the last address")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 1 && window.__dcmmPreview.joined.at(-1).startsWith("[A:1:101:102]"), before);
    await page.click('.page-head button:has-text("Refresh")');
    await cardRow("Harbor defense").locator("text=took too long to answer").waitFor();
    expect((await cardRow("Harbor defense").locator(".mono").innerText()) === "[A:1:101:102]", "it is still known");
  });
  await check("servers with a card: one is added by the card's address; what is no card, or not on https, is refused with a reason", async () => {
    const add = page.locator('.modal:has(h2:text-is("Add a server"))');
    await page.click('button:has-text("Add server")');
    for (const [wrong, why] of [
      ["http://cards.example.com/harbor.json", "has to begin with https://"],
      ["https://cards.example.com/newer.json", "for a newer DCMM than yours"],
      ["https://cards.example.com/broken.json", "is not a server card"],
      ["https://cards.example.com/large.json", "far too large"],
      ["https://cards.example.com/nothing.json", "There is no server card at this address"],
    ]) {
      await page.fill("#server-add-form input.mono", wrong);
      await add.locator('.field-hint:has-text("card")').waitFor();
      await add.locator('button:has-text("Add")').click();
      await page.locator(`.toast:has-text("${why}")`).first().waitFor();
      expect(await add.isVisible(), "it can be typed again");
    }
    // One that is closed can be added all the same, with the name of the card.
    await page.fill("#server-add-form input.mono", "https://cards.example.com/closed.json");
    await add.locator('button:has-text("Add")').click();
    const closed = cardRow("Weekend server");
    await closed.locator('.badge:has-text("Closed")').waitFor();
    expect(await closed.locator('button[aria-label^="Copy the command"]').isDisabled(), "there is nothing to copy");
    const before = (await joinedWhere()).length;
    await closed.locator('button:has-text("Join")').click();
    await page.locator('.toast:has-text("is closed right now")').waitFor();
    // Its host starts it: Join finds it without a Refresh.
    await setCard("https://cards.example.com/closed.json", { address: "[A:1:5:6]", name: "Sunday server" });
    await closed.locator('button:has-text("Join")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 1 && window.__dcmmPreview.joined.at(-1) === "[A:1:5:6]", before);
    await cardRow("Sunday server").waitFor();
  });
  await check("servers with a card: an open port, a password, GitHub's own page, and a name of one's own", async () => {
    await page.click('button:has-text("Add server")');
    await page.fill("#server-add-form input.mono", "https://github.com/some-one/cards/blob/main/arena.json");
    await page.fill("#server-add-form input:not(.mono)", "My arena");
    await page.click('.modal-foot button:has-text("Add")');
    const row = cardRow("My arena");
    await row.locator('.badge:has-text("Password")').waitFor();
    expect((await row.locator(".mono").innerText()) === "arena.example.com:27016" && !(await row.innerText()).includes("Steam relay"), await row.innerText());
    await row.locator('button:has-text("Join")').click();
    await page.locator('.toast:has-text("five minutes old")').waitFor();
    await page.fill('#server-join-form input[type="password"]', "pumpkin");
    await page.click('.modal-foot button:has-text("Join")');
    await joinedNow("arena.example.com:27016");
    expect((await page.evaluate(() => window.__dcmmPreview.joinPasswords.at(-1))) === "pumpkin", "with the password");
    // Its card has another name, but this one was typed.
    await page.click('.page-head button:has-text("Refresh")');
    await soon(() => page.locator('.page-head button:has-text("Refresh")').isEnabled(), "the cards were read again");
    expect((await row.count()) === 1, "the player's own name stays");
    await row.locator('button[title^="Change"]').click();
    expect((await page.locator("#server-add-form input.mono").inputValue()) === "https://github.com/some-one/cards/blob/main/arena.json", "the address that was typed");
    await page.keyboard.press("Escape");
  });
  await check("servers with a card: a secret page stays secret, the small mod in the card needs a yes, and it leaves with the server", async () => {
    const SECRET = "https://gist.github.com/some-one/0123456789abcdef0123456789abcdef";
    const lines = [];
    page.on("console", (m) => lines.push(m.text()));
    const add = page.locator('.modal:has(h2:text-is("Add a server"))');
    await page.click('button:has-text("Add server")');
    // As a browser shows it, without its beginning and with a file behind it.
    await page.fill("#server-add-form input.mono", `${SECRET.slice(8)}#file-server-json`);
    await add.locator('.field-hint:has-text("keeps it out of its log")').waitFor();
    await add.locator('button:has-text("Add")').click();
    const row = cardRow("Harbor at night");
    await row.locator('.mono:text-is("[A:1:7:8]")').waitFor();
    const files = page.locator(`.modal:has(h2:text-is('Files for "Harbor at night"'))`);
    const before = (await joinedWhere()).length;
    await joinButton("Harbor at night").click();
    await files.locator(`li:has-text("harbor_targets.vpk"):has-text("It came with the server's card")`).waitFor();
    await files.locator('.notice:has-text("Nobody has looked at it. The game has it only on this server")').waitFor();
    expect((await joinedWhere()).length === before, "nothing before a yes");
    await files.locator('button:has-text("Add and join")').click();
    await joinedNow("[A:1:7:8] with mods with files");
    // Once is enough. A file that is not as it should be is said, and does not stop anybody.
    await page.evaluate((a) => { window.__dcmmPreview.serverNeeds[a].leftOut = ["harbor_sounds.vpk: it is not the file that the card names"]; }, SECRET);
    await joinButton("Harbor at night").click();
    await page.locator('.toast:has-text("harbor_sounds.vpk: it is not the file that the card names")').waitFor();
    await page.waitForFunction((n) => window.__dcmmPreview.joined.length === n + 2, before);
    await setCard(SECRET, { address: null });
    await page.click('.page-head button:has-text("Refresh")');
    await row.locator('.badge:has-text("Closed")').waitFor();
    const shown = await row.innerText();
    expect(shown.includes("A secret page on gist.github.com") && !shown.includes("0123456789"), shown);
    await row.locator('button[title="Forget"]').click();
    await page.click('.modal-foot button:has-text("Forget")');
    await row.waitFor({ state: "detached" });
    // Once the list is saved.
    await page.waitForFunction((a) => window.__dcmmPreview.forgotten.join() === a, SECRET);
    expect(lines.some((l) => l.includes("Harbor at night")) && !lines.some((l) => l.includes("0123456789abcdef")), `the log names the page: ${lines.find((l) => l.includes("0123456789abcdef"))}`);
  });
  await page.context().close();

  // ---- server picker -------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  const relayRow = (code) => page.locator(`.relay-row[data-code="${code}"]`);
  const relayBlocked = () => page.locator(".relay-row.blocked").evaluateAll((rows) => rows.map((r) => r.dataset.code).sort().join(" "));
  const relaysAsked = () => page.evaluate(() => window.__dcmmPreview.revealed.filter((r) => r.startsWith("relays:")).join("|"));
  await check("server picker: a region is blocked in one click, but only Apply changes something; opened again the same way", async () => {
    await nav(page, "Server Picker");
    await relayRow("dxb").waitFor();
    expect((await page.locator(".relay-row").count()) === 15 && (await relayBlocked()) === "", `all places are open: ${await relayBlocked()}`);
    expect((await relayRow("fra").innerText()).includes("23 matches"), "it says where the player's matches were");
    await page.click('button:has-text("Block Europe")');
    expect((await relayBlocked()) === "ams fra hel lhr sto vie", await relayBlocked());
    expect((await page.locator('.relay-row .badge:has-text("Will be blocked")').count()) === 6, "a change says that it is one");
    // One of them stays open after all.
    await page.click('.toggle[aria-label="Deadlock may use Vienna (Austria)"]');
    expect((await page.locator(".relay-bar").innerText()).includes("5 to block"), await page.locator(".relay-bar").innerText());
    expect((await relaysAsked()) === "", "nothing is changed yet");
    // The choice is still there after a look at another page.
    await nav(page, "Mods Library");
    await nav(page, "Server Picker");
    await page.locator('.relay-bar:has-text("5 to block")').waitFor();
    await page.click('.relay-bar button:has-text("Apply")');
    await page.waitForSelector('.toast:has-text("Deadlock is kept away from 5 places now.")');
    expect((await relaysAsked()) === "relays:ams fra hel lhr sto", await relaysAsked());
    expect((await page.locator('.relay-row .badge:text-is("Blocked")').count()) === 5 && (await page.locator(".relay-bar").count()) === 0, "it is done");
    await page.locator('.relay-sum:has-text("10 of 15 places open")').waitFor();
    // Back again, and a choice that is what it was is no change.
    await page.click('.toggle[aria-label="Deadlock may use Frankfurt (Germany)"]');
    await page.locator('.relay-bar:has-text("1 to open")').waitFor();
    await page.click('.toggle[aria-label="Deadlock may use Frankfurt (Germany)"]');
    await page.waitForSelector(".relay-bar", { state: "detached" });
    await page.click('button:has-text("Open everything")');
    await page.click('.relay-bar button:has-text("Apply")');
    await page.waitForSelector('.toast:has-text("Every place is open to Deadlock again.")');
    expect((await relayBlocked()) === "" && (await relaysAsked()).endsWith("|relays:"), await relaysAsked());
  });

  await check("server picker: search, order by ping, only places up to a ping, only where matches were, and choices of one's own", async () => {
    await relayRow("lax").locator("text=231 ms").waitFor();
    expect((await relayRow("gru").innerText()).includes("no answer"), "a place without an answer says so");
    await page.locator('.relay-sum:has-text("Nearest open place: Dubai (United Arab Emirates), 21 ms")').waitFor();
    await page.selectOption('select[aria-label="Order"]', "ping");
    const order = await page.locator(".relay-region h2").allTextContents();
    expect(order.join() === "Middle East,Asia,Europe,Africa,North America,Oceania,South America", order.join());
    expect((await page.locator('.relay-region[aria-label="Europe"] .relay-row').first().getAttribute("data-code")) === "vie", "the nearest comes first in its region too");
    await page.fill('input[aria-label="Search places"]', "germany");
    expect((await page.locator(".relay-row").count()) === 1, "found by country");
    await page.fill('input[aria-label="Search places"]', "atlantis");
    await page.locator('.empty button:has-text("Show all")').click();
    await page.selectOption('select[aria-label="Region"]', "asia");
    expect((await page.locator(".relay-row").count()) === 3, "one region");
    await page.selectOption('select[aria-label="Region"]', "all");

    await page.selectOption('select[aria-label="Only places up to a ping"]', "100");
    expect((await relayBlocked()) === "gru hel iad jnb lax sto syd tyo", `further than 100 ms, or no answer: ${await relayBlocked()}`);
    await page.click('button:has-text("Only where I played")');
    expect((await relayBlocked()) === "bom2 gru hel iad jnb lax lhr sgp syd tyo vie", await relayBlocked());
    await page.click('button:has-text("Save this choice")');
    await page.fill('input[aria-label="Name of the choice"]', "With friends");
    await page.keyboard.press("Enter");
    const mine = page.locator('.relay-preset:has-text("With friends")');
    await mine.waitFor();
    await page.click('.relay-bar button:has-text("Discard")');
    expect((await relayBlocked()) === "", "discarded");
    await mine.locator("button").first().click();
    expect((await relayBlocked()) === "bom2 gru hel iad jnb lax lhr sgp syd tyo vie", await relayBlocked());
    await mine.locator('button[aria-label="Delete \\"With friends\\""]').click();
    await mine.waitFor({ state: "detached" });
    expect((await relaysAsked()).split("|").length === 2, "choosing changes nothing by itself");
    // Everything closed is no choice.
    const blockRest = page.locator('.relay-region header button:has-text("Block ")');
    while ((await blockRest.count()) > 0) await blockRest.first().click();
    await page.locator('.relay-bar:has-text("Leave at least one place open")').waitFor();
    expect(await page.locator('.relay-bar button:has-text("Apply")').isDisabled(), "Deadlock needs one place");
  });
  await page.context().close();

  page = await openApp(browser, "?relayblocks&relayoff&oldrelays&gamerunning&relayno", problems);
  await check("server picker: what stands in the way is said; outdated blocks and the Server Blocker's; a running game asks first, and a No to Windows changes nothing", async () => {
    await nav(page, "Server Picker");
    await relayRow("fra").waitFor();
    const notes = (await page.locator(".notice").allInnerTexts()).join(" ");
    for (const said of ["Windows' firewall is off for private networks", "Valve's list could not be loaded", "1 block is outdated", "1 place is blocked by your Deadlock Server Blocker", "1 block is for places that Valve does not have any more"]) {
      expect(notes.includes(said), `"${said}" is not among: ${notes}`);
    }
    expect((await relayRow("hel").innerText()).includes("By the Server Blocker") && (await relayRow("fra").innerText()).includes("Block is outdated"), "the rows say the same");
    // A match can run through the place: asked first.
    await page.click('.notice button:has-text("Take over")');
    const question = page.locator('.modal:has-text("Deadlock is running")');
    await question.locator('button:has-text("Not now")').click();
    expect((await relaysAsked()) === "", "nothing happens after Not now");
    await page.click('.notice button:has-text("Take over")');
    await question.locator('button:has-text("Change it anyway")').click();
    await page.waitForSelector('.toast:has-text("Nothing was changed: Windows was told No.")');
    expect((await relaysAsked()) === "relays:ams fra hel lhr:takeover", await relaysAsked());
    expect((await page.locator(".toast-error").count()) === 0 && (await relayRow("hel").innerText()).includes("By the Server Blocker"), "a No is no error, and all is as it was");
    await page.click('.notice button:has-text("Update the blocks")');
    await question.locator('button:has-text("Change it anyway")').click();
    await page.waitForFunction(() => window.__dcmmPreview.revealed.includes("relays:ams fra hel lhr"));
  });
  await page.context().close();

  page = await openApp(browser, "?nowindows&norelays", problems);
  await check("server picker: without Valve's list there is a way to try again", async () => {
    await nav(page, "Server Picker");
    await page.locator('.empty:has-text("api.steampowered.com could not be reached.") button:has-text("Try again")').click();
    await page.locator('.empty:has-text("Valve\'s list could not be loaded")').waitFor();
  });
  await page.context().close();

  page = await openApp(browser, "?nowindows&noplayer", problems);
  await check("server picker: a PC without Windows' firewall shows the places, and nothing can be switched", async () => {
    await nav(page, "Server Picker");
    await relayRow("dxb").waitFor();
    await page.locator('.notice:has-text("Blocking is done by Windows\' firewall")').waitFor();
    expect(await page.locator('.toggle[aria-label="Deadlock may use Singapore"]').isDisabled(), "a switch that would do nothing");
    expect((await page.locator('button:has-text("Only where I played")').count()) === 0, "no player is connected");
  });
  await page.context().close();

  // ---- messages in the window ----------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("messages: one of a download says how far it is, and makes room for what became of it", async () => {
    await nav(page, "Mods Store");
    const card = page.locator(".mod-grid .mod-card").filter({ has: page.locator(".card-action:not(:disabled)") });
    await card.first().waitFor();
    const seen = [];
    const under = page.locator(".toast:has(.toast-progress)");
    for (let i = 0; i < 6 && seen.length === 0; i++) {
      const name = (await card.first().locator(".mod-name").innerText()).trim();
      await card.first().locator(".card-action").click();
      const how = await page.waitForFunction(() => (document.querySelector(".gb-details") ? "page" : document.querySelector(".toast-progress") ? "download" : null));
      if ((await how.jsonValue()) === "download") {
        expect((await under.innerText()).startsWith(`Downloading "${name}"`), await under.innerText());
        while ((await under.count()) > 0) {
          const percent = await under.locator(".small").innerText({ timeout: 300 }).catch(() => "");
          if (percent) seen.push(Number.parseInt(percent, 10));
          await page.waitForTimeout(40);
        }
        await page.locator(`.toast:has-text('Installed "${name}"')`).waitFor();
      } else {
        await page.keyboard.press("Escape");
        await page.waitForSelector(".gb-details", { state: "detached" });
      }
    }
    expect(seen.length > 1 && seen.every((p, i) => i === 0 || p >= seen[i - 1]), `it went ${seen}`);
  });
  await check("messages: where they appear is chosen in the settings, and holds", async () => {
    await settingsSection(page, "Application");
    const place = page.locator('[role="radiogroup"][aria-label="Place of messages"]');
    expect((await place.locator('[aria-checked="true"]').getAttribute("aria-label")) === "Bottom left", "where they were so far");
    for (const [name, right, below] of [["Top left", false, false], ["Top right", true, false], ["Bottom right", true, true]]) {
      await place.locator(`[aria-label="${name}"]`).click();
      const box = await page.locator('.toast:has-text("Messages appear here now.")').last().boundingBox();
      const { width, height } = page.viewportSize();
      expect(box.x + box.width / 2 > width / 2 === right && box.y > height / 2 === below, `${name}: ${JSON.stringify(box)}`);
      expect(box.x >= 0 && box.x + box.width <= width && box.y >= 0 && box.y + box.height <= height, `${name} is inside the window: ${JSON.stringify(box)}`);
    }
    await page.reload();
    await page.waitForSelector(".nav-item");
    expect((await page.evaluate(() => document.documentElement.dataset.messages)) === "bottom-right", "kept for the next start");
  });
  await page.context().close();

  // ---- notifications of the system -----------------------------------------------------
  page = await openApp(browser, "", problems);
  const notified = () => page.evaluate(() => window.__dcmmPreview.notified);
  /** Another window is in front of DCMM, or DCMM is again. */
  const lookAway = (away) =>
    page.evaluate((away) => {
      document.hasFocus = () => !away;
      if (!away) window.dispatchEvent(new Event("focus"));
    }, away);
  await check("notifications: switched on they are tried at once, and only told while another window is in front", async () => {
    await settingsSection(page, "Application");
    await page.click('.toggle[aria-label="Notifications"]');
    await soon(async () => (await notified()).length === 1, "the first one to show how it looks");
    expect((await notified())[0].title === "Notifications are on", JSON.stringify(await notified()));
    // DCMM is in front: its own message is enough.
    await nav(page, "Mods Library");
    await page.click('.page-head button:has-text("Check for updates")');
    await page.locator('.toast:has-text("available")').first().waitFor();
    expect((await notified()).length === 1, "nothing for somebody who looks at DCMM");
    await lookAway(true);
    await page.locator(".toast-close").first().click();
    await page.click('.page-head button:has-text("Check for updates")');
    await soon(async () => (await notified()).length === 2, "one for somebody who looks at another window");
    expect(/^\d+ mod updates? available$/.test((await notified())[1].title), JSON.stringify(await notified()));
    // Nobody has seen the message in the window yet: it stays until they come back.
    await page.waitForTimeout(5000);
    expect((await page.locator('.toast:has-text("available")').count()) === 1, "it waits to be seen");
    await lookAway(false);
    await page.locator('.toast:has-text("available")').waitFor({ state: "detached" });
  });
  await check("notifications: during a game they wait, and come in one when it is over", async () => {
    await page.evaluate(() => window.__dcmmPreview.tellRunning(true));
    await page.locator('button:has-text("Stop game")').waitFor();
    await lookAway(true);
    const say = (level, message) => page.evaluate(([level, message]) => window.__dcmmPreview.say(level, message), [level, message]);
    await say("success", "Something is done");
    await say("success", "Something is done");
    expect((await page.locator('.toast:has-text("Something is done")').count()) === 1, "the same message is not there twice");
    await say("error", "Something went wrong: the reason");
    await page.locator('.toast:has-text("Something went wrong")').waitFor();
    // Over as soon as the game is: that is not told afterwards.
    await page.evaluate(() => window.__dcmmPreview.say("info", "Installed when you close Deadlock", true));
    await page.locator('.toast:has-text("Installed when you close Deadlock")').waitFor();
    expect((await notified()).length === 2, "nothing during the game");
    await page.evaluate(() => window.__dcmmPreview.tellRunning(false));
    await page.locator('button:has-text("Launch modded")').waitFor();
    await soon(async () => (await notified()).length === 3, "the summary after the game");
    const last = (await notified())[2];
    expect(last.title === "While you played: 2 messages, 1 of them about a problem" && last.body === "Something went wrong: the reason\nSomething is done", JSON.stringify(last));
    await lookAway(false);
  });
  await page.context().close();
  page = await openApp(browser, "?notices=off", problems);
  await check("notifications: when Windows has them switched off, that is said", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("Show one")');
    await page.locator('.notice:has-text("Windows has notifications of DCMM switched off")').waitFor();
    await page.click('.toggle[aria-label="Notifications"]');
    await page.locator('.notice:has-text("Windows has notifications")').waitFor({ state: "detached" });
    problems.splice(0, problems.length, ...problems.filter((p) => !p.includes("a notification could not be shown")));
  });
  await page.context().close();
  page = await openApp(browser, "?notices=quiet", problems);
  await check("notifications: when Windows is not to disturb, that is said as well", async () => {
    await settingsSection(page, "Application");
    await page.click('button:has-text("Show one")');
    await page.locator('.notice:has-text("Do not disturb")').waitFor();
  });
  await page.context().close();

  // ---- "Did you know" -------------------------------------------------------------------
  page = await openApp(browser, "?hints", problems);
  const hint = page.locator(".hint");
  /** Opens a page as if twelve hours had passed since the last one. */
  const hintOn = async (where) => {
    await page.evaluate(() => {
      const kept = JSON.parse(localStorage.getItem("dcmm.hints"));
      localStorage.setItem("dcmm.hints", JSON.stringify({ ...kept, last: 0 }));
    });
    await page.reload();
    await page.waitForSelector(".nav-item");
    await nav(page, where);
    await page.evaluate(() => window.__dcmmPreview.hintsNow());
  };
  await check("hints: one at a time beside what it is about; Show me does it, Got it ends it, and the next one waits", async () => {
    await hintOn("Mods Library");
    await hint.locator("text=You decide which mod wins").waitFor();
    const beside = await page.evaluate(() => {
      const [ring, card] = [".hint-ring", ".hint"].map((s) => document.querySelector(s).getBoundingClientRect());
      const control = document.querySelector('.view-toggle [aria-label="List view"]').getBoundingClientRect();
      return Math.abs(ring.left + 4 - control.left) < 2 && Math.abs(card.top - control.bottom) < 40 && card.right <= window.innerWidth && card.bottom <= window.innerHeight;
    });
    expect(beside, "the ring is around the button, the card beside it and inside the window");
    await hint.locator('button:has-text("Show me")').click();
    await page.waitForSelector(".mod-row");
    await hint.waitFor({ state: "detached" });
    await page.waitForTimeout(800);
    expect((await hint.count()) === 0, "the next one does not come at once");

    // Twelve hours later: another one. The list view is known now.
    await hintOn("Mods Library");
    await hint.locator("text=Right-click a mod").waitFor();
    await hint.locator('button:has-text("Show me")').click();
    await page.locator(".context-menu, .mod-menu").first().waitFor();
    await page.keyboard.press("Escape");
  });

  await check("hints: what was used is not pointed at; a window or another page takes one away; they can be switched off and started over", async () => {
    // Used without a hint.
    await page.click('button[data-hint="find-broken"]');
    await page.waitForSelector(".modal");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    const kept = () => page.evaluate(() => JSON.parse(localStorage.getItem("dcmm.hints")));
    expect((await kept()).done.includes("find-broken"), JSON.stringify(await kept()));

    await hintOn("Hero Skins");
    await hint.locator("text=Make a hero your own").waitFor();
    await nav(page, "Downloads");
    await hint.waitFor({ state: "detached" });
    expect((await kept()).ignored["hero-own"] === 1 && !(await kept()).done.includes("hero-own"), "it may come once more");

    await hintOn("Downloads");
    await hint.locator('button:has-text("No more hints")').click();
    await page.waitForSelector('.toast:has-text("No more hints")');
    await hintOn("Mods Library");
    await page.waitForTimeout(800);
    expect((await hint.count()) === 0, "none comes any more");
    await settingsSection(page, "Application");
    const on = page.locator('.toggle[aria-label="Hints now and then"]');
    expect((await on.getAttribute("aria-checked")) === "false", "the switch is off");
    await on.click();
    await page.click('button:has-text("Start over")');
    expect((await kept()).done.length === 0 && (await kept()).on, JSON.stringify(await kept()));
  });
  await page.context().close();

  // ---- live match ------------------------------------------------------------------------
  const liveTab = async () => {
    await nav(page, "Stats");
    await page.click('.tab:has-text("Live match")');
  };
  page = await openApp(browser, "", problems);
  await check("live match: explained, then switched on together with the console log; switched off again", async () => {
    await liveTab();
    const intro = page.locator('.live-intro:has-text("nothing leaves your PC")');
    await intro.locator('button:has-text("Switch it on")').click();
    await page.locator('.empty:has-text("Deadlock is not running")').waitFor();
    expect((await page.locator('.notice:has-text("console log")').count()) === 0, "the log was switched on with it");
    await page.click('button:has-text("Switch the live view off")');
    await intro.waitFor();
    // The tab stays the open one, and the hero statistics are still there.
    await nav(page, "Downloads");
    await nav(page, "Stats");
    await intro.waitFor();
    await page.click('.tab:has-text("Heroes")');
    await page.waitForSelector(".stats-table");
  });
  await page.context().close();

  for (const [state, said] of [
    ["nolog", "Deadlock writes no log"],
    ["vanilla", "Deadlock runs without mods"],
    ["hideout", "You are in the hideout."],
    ["waiting", "Waiting for the first numbers"],
  ]) {
    page = await openApp(browser, `?live=${state}`, problems);
    await check(`live match: "${said}" while there is nothing to show`, async () => {
      await liveTab();
      await page.locator(`.empty:has-text("${said}")`).waitFor();
    });
    await page.context().close();
  }

  page = await openApp(browser, "?live=match", problems);
  await check("live match: both teams, the lead and the player's own numbers, going on by themselves", async () => {
    await liveTab();
    await page.waitForSelector(".live-head");
    const clock = () => page.locator(".live-clock strong").innerText();
    const before = await clock();
    expect(before === "19:40" || before === "19:45", `the clock says ${before}`);
    expect((await page.locator(".live-team").count()) === 2 && (await page.locator(".live-team tbody tr").count()) === 12, "six players on each side");
    const mine = page.locator(".live-team tr.me");
    expect((await mine.count()) === 1 && (await mine.innerText()).includes("velvetfox (you)"), await mine.innerText());
    expect((await page.locator('.live-team[aria-label="Your team"] tbody tr').first().getAttribute("class")).includes("me"), "the richest comes first");
    expect((await page.locator('.live-team tr.dead:has-text("Ivy") .badge:has-text("14 s")').count()) === 1, "a dead player says when they are back");
    expect((await page.locator('.live-team tr:has-text("Kelvin") .badge:has-text("away")').count()) === 1, "one without a connection is marked");
    expect(/7 \/ 3 \/ 7/.test(await mine.innerText()), `the counts: ${await mine.innerText()}`);
    await page.locator("text=are from 19:00, your last look at the scoreboard").waitFor();
    expect((await page.locator(".live-me dd").count()) === 3 && Number(await page.locator(".live-me dd").first().innerText()) > 300, "souls a minute");
    expect(/^Your team is [\d.]+k? souls (ahead|behind) after 19:/.test(await page.locator(".balance-chart svg").getAttribute("aria-label")), await page.locator(".balance-chart svg").getAttribute("aria-label"));
    await page.waitForFunction((was) => document.querySelector(".live-clock strong").textContent !== was, before, { timeout: 8000 });
  });
  await page.context().close();

  page = await openApp(browser, "?live=match&uncounted", problems);
  await check("live match: no kills and assists are claimed before the game has counted them", async () => {
    await liveTab();
    await page.locator("text=come with your first look at the scoreboard").waitFor();
    const mine = await page.locator(".live-team tr.me").innerText();
    expect(/– \/ 3 \/ –/.test(mine), `deaths are known all the time: ${mine}`);
    expect(!/kills/.test(await page.locator(".live-head").innerText()), "no kills of the teams either");
    expect((await page.locator('.live-me div:has-text("Kills you had a part in") dd').innerText()) === "–", "nor a share of them");
  });
  await page.context().close();

  page = await openApp(browser, "?live=over", problems);
  await check("live match: after the match its last state stays to be seen", async () => {
    await liveTab();
    await page.locator('.live-clock .badge:has-text("Over")').waitFor();
    expect((await page.locator(".live-team tbody tr").count()) === 12, "the teams as they were");
  });
  await page.context().close();

  // ---- maps in the way of a launch ---------------------------------------------------
  page = await openApp(browser, "?automap&mapmod", problems);
  await check("launch: a map command in autoexec.cfg and a map mod are asked about first", async () => {
    const launchModded = () => page.click('.titlebar button:has-text("Launch modded")');
    const question = (title) => page.locator(`.modal:has(h2:has-text("${title}"))`);
    const nothingLaunched = async () => expect((await page.locator(".launch-steps").count()) === 0, "nothing was launched");
    await launchModded();
    await question("autoexec.cfg loads a map").locator("text=map dl_practice").waitFor();
    await page.click('.modal button:has-text("Cancel")');
    await nothingLaunched();
    await launchModded();
    await page.click('.modal button:has-text("Switch off and launch")');
    await question("A map mod is switched on").locator("text=Rooftop Arena").waitFor();
    await page.click('.modal button:has-text("Cancel")');
    await nothingLaunched();
    // The line is a comment now, and the rest of the file is as it was.
    await settingsSection(page, "Autoexec.cfg");
    const text = await page.locator("textarea").first().inputValue();
    expect(text.includes("// map dl_practice (switched off by DCMM)") && text.includes("fps_max 240"), `the file reads: ${text}`);
    // Only the second question is left. "Don't ask again" is its setting.
    await launchModded();
    await question("A map mod is switched on").waitFor();
    await page.click(".confirm-tick input");
    await page.click('.modal button:has-text("Switch it off and launch")');
    await page.waitForSelector(".launch-steps");
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 15_000 });
    await settingsSection(page, "Mods");
    expect((await page.locator('.toggle[aria-label="Ask before launching with map mods on"]').getAttribute("aria-checked")) === "false", "the setting is off");
    await nav(page, "Mods Library");
    await page.locator('.mod-row:has-text("Rooftop Arena"), .mod-card:has-text("Rooftop Arena")').first().waitFor();
    const mod = page.locator('.mod-row:has-text("Rooftop Arena"), .mod-card:has-text("Rooftop Arena")').first();
    expect((await mod.locator(".toggle").getAttribute("aria-checked")) === "false", "the map mod is off");
  });
  await page.context().close();
  page = await openApp(browser, "?mapmod", problems);
  await check("launch: without mods, a map mod is not in the way and not asked about", async () => {
    await page.click('.titlebar button:has-text("Launch without mods")');
    await page.waitForSelector(".launch-steps");
  });
  await page.context().close();

  // ---- the 3D preview ------------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("3D preview: a skin's model is drawn, and compared with the game's own and with everything that is on", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await page.locator('.modal h2:has-text("Midnight Haze in 3D")').waitFor();
    await shown(0, "mod", 0);
    const mine = await colors();
    expect(mine.main === "red" && mine.share > 0.05 && mine.share < 0.6 && mine.gray > 0.01, `the mod's own skin, all of it in view: ${JSON.stringify(mine)}`);
    expect(mine.name === "C:\\Pictures\\skin.png", mine.name);
    await page.click('.preview-with button:has-text("No mods")');
    await shown("", "game", 0);
    expect((await colors()).main === "blue", "the game's");
    await page.click('.preview-with button:has-text("All mods that are on")');
    await shown("", "all", 0);
    expect((await colors()).main === "purple", "what the game shows now");
    // Going back does not load it again.
    await page.click('.preview-with button:has-text("This mod")');
    await shown(0, "mod", 0);
    expect((await colors()).main === "red" && (await page.evaluate(() => window.__dcmmPreview.previews.map((p) => p.with))).join() === "mod,game,all", "each was loaded once");
  });
  await check("3D preview: another look, the gun on the hip, turning, zooming and showing all of it again", async () => {
    const far = await colors();
    await page.locator(".preview-side label:has-text('Gun') select").selectOption({ label: "on hip" });
    const hip = await colors();
    expect(Math.abs(hip.gray - far.gray) > 0.004, `the gun is somewhere else: ${far.gray} -> ${hip.gray}`);
    await page.locator(".preview-side label:has-text('Look') select").selectOption({ label: "gold" });
    await shown(0, "mod", 1);
    expect((await colors()).main === "gold", "the golden look");
    expect((await page.locator(".preview-side label:has-text('Gun') select").evaluate((s) => s.selectedOptions[0].textContent)) === "on hip", "the gun stays on the hip");
    const box = await stage().boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    for (let i = 0; i < 4; i++) await page.mouse.wheel(0, -100);
    const near = await colors();
    expect(near.share > far.share * 1.5, `closer: ${far.share} -> ${near.share}`);
    // A quarter turn: the figure is thinner from the side.
    await page.click('.preview-tools button[aria-label="Show all of it"]');
    const front = await colors();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 150, box.y + box.height / 2, { steps: 4 });
    await page.mouse.up();
    const side = await colors();
    expect(Math.abs(side.widest - front.widest) > 0.02, `turned: ${front.widest} -> ${side.widest}`);
    await stage().focus();
    await page.keyboard.press("Home");
    expect(Math.abs((await colors()).widest - front.widest) < 0.01, "all of it, from the front");
    await page.click('.preview-tools button[aria-label="Turn slowly"]');
    await page.locator('.preview-tools button[aria-label="Stop turning"]').click();
    await page.locator('.preview-tools button[aria-label="Turn slowly"]').waitFor();
    // Escape closes the preview and leaves the mod's window open.
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    expect((await page.locator(".installed-head").count()) === 1, "the mod's window is still there");
  });
  await check("3D preview: each variant can be looked at before it is used, from the mod's window and from Hero Skins", async () => {
    await page.keyboard.press("Escape");
    await openMod("Seven: Storm Chaser");
    await page.click('.unit-list button[aria-label="Look at Gold/pak01_dir.vpk in 3D"]');
    await shown(1, "mod", 0);
    expect((await colors()).main === "green", "the variant that is off");
    const variant = page.locator(".preview-side label:has-text('Variant') select");
    expect((await variant.locator("option").allInnerTexts()).join("|") === "Blue/pak01_dir.vpk (in use)|Gold/pak01_dir.vpk", "the one in use is named");
    await variant.selectOption({ index: 0 });
    await shown(0, "mod", 0);
    expect((await colors()).main === "red", "the variant in use");
    await page.click('.modal:has(.preview3d) button[aria-label="Close"]');
    await page.keyboard.press("Escape");
    await nav(page, "Hero Skins");
    await page.locator('.hero-card:has-text("Haze")').click();
    await page.click('.skin-options button[aria-label="Look at Midnight Haze in 3D"]');
    await shown(0, "mod", 0);
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    expect((await page.locator(".skin-options").count()) === 1, "the hero's window is still there");
    // A mod of sounds has nothing to see.
    await page.keyboard.press("Escape");
    await openMod("hit_sounds");
    expect((await page.locator('.modal button:has-text("3D preview")').count()) === 0, "no button without a model");
  });
  await page.context().close();
  page = await openApp(browser, "?manymodels&previewmissing", problems);
  await check("3D preview: a mod with several models; missing files are named", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await page.locator("text=1 file it refers to is neither in the mod nor in the game").waitFor();
    const model = page.locator(".preview-side label:has-text('Model') select");
    expect((await model.locator("option").allInnerTexts()).join("|") === "haze|lamp (repainted)", (await model.locator("option").allInnerTexts()).join("|"));
    await model.selectOption({ label: "lamp (repainted)" });
    await page.waitForFunction(() => document.querySelector(".preview-stage canvas")?.dataset.shown?.includes("lamp"));
    await page.locator("text=The game's model with this mod's materials and textures.").waitFor();
    expect((await page.locator(".preview-side label:has-text('Gun')").count()) === 0, "it has no gun");
  });
  await page.context().close();
  page = await openApp(browser, "?previewfail", problems);
  await check("3D preview: a model that cannot be read says so", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await page.locator("text=This model cannot be shown: the model has no shape to show").waitFor();
    expect(await page.locator('.preview-tools button[aria-label="Save as a picture"]').isDisabled(), "nothing to save");
  });
  await page.context().close();
  page = await openApp(browser, "?nomodel", problems);
  await check("3D preview: a mod whose files no model wears says that there is nothing to see", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await page.locator("text=Nothing to look at in 3D").waitFor();
  });
  await page.context().close();

  // ---- a model that moves --------------------------------------------------------------
  page = await openApp(browser, "?moving", problems);
  await check("3D preview: a model stands as in the hero selection, runs when asked to, and holds still for a picture", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    const groups = await moveChoice().locator("optgroup").evaluateAll((all) => all.map((g) => `${g.label}: ${[...g.children].map((o) => o.textContent).join(", ")}`).join(" | "));
    expect(groups === "Poses: Hero selection | Moving: Running, weapon up | Abilities: Sleep dagger | Everything else: Turn left, Weapon run, forward right", groups);
    // The camera leaves room for the head, which is up in the air there.
    const posed = await colors();
    expect(posed.top > 0.01 && posed.share > 0.02, `all of it in view: ${JSON.stringify(posed)}`);
    await moveChoice().selectOption({ label: "Running, weapon up" });
    await inMove("weapon_run_n");
    const running = await goes();
    expect(running > 0.02, `it runs: ${running}`);
    await page.click('.preview-tools button[aria-label="Hold it still"]');
    expect((await goes()) === 0, "it holds still");
    await page.click('.preview-tools button[aria-label="Let it move"]');
    expect((await goes()) > 0.02, "and goes on");
    // Colors are picked on a model that stands still.
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    expect((await goes()) === 0 && (await page.locator('.preview-tools button[aria-label="Hold it still"]').count()) === 0, "it stands while its colors are changed");
    await page.click('.preview-side [role="radio"]:has-text("View")');
    await moveChoice().selectOption({ label: "As it was made" });
    await inMove("");
    await page.locator("text=The model stands in the pose it was made in").waitFor();
    expect((await page.locator('.preview-tools button[aria-label="Hold it still"]').count()) === 0, "nothing moves");
    expect((await colors()).gray > 0.01, "and it is drawn");
    // The last choice holds for the next model.
    await moveChoice().selectOption({ label: "Sleep dagger" });
    await inMove("ability_sleep_dagger");
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ability_sleep_dagger");
    await page.locator('.preview-tools button[aria-label="Let it move"]').waitFor();
    expect((await goes()) === 0, "with less movement it starts still");
  });
  await page.context().close();
  page = await openApp(browser, "?moving&movesfail", problems);
  await check("3D preview: without its animations a model is shown as it was made", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    expect((await colors()).main === "red" && (await moveChoice().count()) === 0, "it is there, with nothing to choose");
  });
  await page.context().close();

  page = await openApp(browser, "?moving&stiffskins", problems);
  await check("3D preview: a skin that names no animations is shown in the game's, and it says so", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    const hint = page.locator('.preview-side label:has-text("Pose or movement") .small');
    expect((await hint.innerText()).includes("only moves with DCMM's fix, which is offered on the mod's page"), await hint.innerText());
    // With the fix on there is nothing left to offer.
    await page.locator('.modal button[aria-label="Close"]').last().click();
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.game-version button:has-text("Use original files")');
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await page.waitForFunction(() => [...document.querySelectorAll(".preview-side label .small")].some((s) => /DCMM's fix is on for this mod, so it moves in the game as well/.test(s.textContent)));
  });
  await page.context().close();

  page = await openApp(browser, "?moving&formerskins", problems);
  await check("3D preview: a hero's former model is shown in the present animations, and it says so", async () => {
    await openMod("Neon Infernus");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    const hint = page.locator('.preview-side label:has-text("Pose or movement") .small');
    expect((await hint.innerText()).includes("a former model of Infernus that the game no longer uses. It only shows in the game with DCMM's fix"), await hint.innerText());
    await page.click('.preview-side button:has-text("No mods")');
    await hint.waitFor({ state: "detached" });
  });
  await page.context().close();

  // ---- cloth that swings ---------------------------------------------------------------
  page = await openApp(browser, "?moving&cloth", problems);
  await check("3D preview: what hangs on a model hangs down and swings, or only goes along when that is switched off", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    // The piece at the hip was made sticking out sideways, a rod of 12 long: it hangs straight down.
    await hangsAs("12");
    await page.locator("text=cloth swings near enough, not as in the game").waitFor();
    await page.locator(".preview-side label:has-text('Gun') select").selectOption({ label: "on hip" });
    const before = await colors();
    await page.click('.preview-tools button[aria-label="Hold the cloth still"]');
    await hangsAs("still");
    expect((await page.locator('.preview-tools button[aria-label="Let the cloth swing"]').getAttribute("aria-pressed")) === "false", "the switch says so");
    const held = await colors();
    expect(JSON.stringify(held) !== JSON.stringify(before), `the piece is somewhere else then: ${JSON.stringify(before)}`);
    // Running: it goes along with the body, a rod's length from where the animation alone has it at most.
    await moveChoice().selectOption({ label: "Running, weapon up" });
    await inMove("weapon_run_n");
    await hangsAs("still");
    await page.click('.preview-tools button[aria-label="Let the cloth swing"]');
    await page.waitForFunction(() => Number(document.querySelector(".preview-stage canvas")?.dataset.cloth) >= 8, null, { timeout: 15_000 });
    const far = Number(await hangs());
    expect(far <= 24, `the rod holds it: ${far}`);
    // As it was made, nothing hangs or swings, and there is no switch.
    await moveChoice().selectOption({ label: "As it was made" });
    await inMove("");
    expect((await hangs()) === "" && (await page.locator('.preview-tools button[aria-label="Hold the cloth still"]').count()) === 0, "no cloth in the pose it was made in");
    // The switch is remembered for the next model.
    await moveChoice().selectOption({ label: "Hero selection" });
    await inMove("ui_hero_select");
    await hangsAs("12");
    await page.click('.preview-tools button[aria-label="Hold the cloth still"]');
    await hangsAs("still");
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    await hangsAs("still");
  });
  await page.context().close();

  page = await openApp(browser, "?moving", problems);
  await check("3D preview: a model without cloth has no switch for it", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    expect((await hangs()) === "" && (await page.locator('.preview-tools button[aria-label="Hold the cloth still"], .preview-tools button[aria-label="Let the cloth swing"]').count()) === 0, "nothing to switch");
    await page.locator("text=The light is not the game's.").waitFor();
    expect((await page.locator('.preview-tools button[aria-label="Hide the effects"]').count()) === 0, "nor for effects, which it does not have");
  });
  await page.context().close();

  // ---- effects of a model --------------------------------------------------------------
  page = await openApp(browser, "?moving&effects", problems);
  await check("3D preview: a model's effects play on it, hold still with it, and can be switched off", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await inMove("ui_hero_select");
    await effectsAre("seen");
    await page.locator("text=effects move near enough, not as in the game").waitFor();
    const posed = await colors();
    expect(posed.main === "red" && posed.of.green > 0.001, `green dots over a red figure: ${JSON.stringify(posed)}`);
    // On a model that stands as it was made they move all the same, until they are to hold still.
    await moveChoice().selectOption({ label: "As it was made" });
    await inMove("");
    await switchOf("Hold it still").click();
    const [one, two] = [JSON.stringify(await colors()), JSON.stringify(await colors())];
    expect(one === two, `they hold still: ${one} ${two}`);
    await switchOf("Let it move").click();
    await until((now) => JSON.stringify(now) !== one, "and go on");
    // They would be in the way of what is to be picked.
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    await effectsAre("off");
    expect((await colors()).of.green === 0 && (await switchOf("Hide the effects").count()) === 0, "not while its colors are changed");
    await page.click('.preview-side [role="radio"]:has-text("View")');
    await effectsAre("seen");
    await switchOf("Hide the effects").click();
    await effectsAre("off");
    expect((await colors()).of.green === 0 && (await switchOf("Show the effects").getAttribute("aria-pressed")) === "false" && (await switchOf("Hold it still").count()) === 0, "nothing of them, and nothing moves");
    expect((await page.locator("text=effects move near enough").count()) === 0, "nor is it said");
    // The switch is remembered for the next model.
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await effectsAre("off");
    await switchOf("Show the effects").click();
    await effectsAre("seen");
    expect((await colors()).of.green > 0.001, "there again");
  });
  await check("3D preview: what a movement starts is shown with it, and named", async () => {
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await moveChoice().locator('optgroup[label="Sleep Dagger"]').waitFor({ state: "attached" });
    const groups = await moveChoice().locator("optgroup").evaluateAll((all) => all.map((g) => g.label));
    expect(!groups.includes("Abilities"), `its movements are under the name of the ability: ${groups.join(", ")}`);
    // It is still shown as it was made, from before.
    await page.locator("text=Choose a movement or an effect.").waitFor();
    await moveChoice().selectOption({ label: "Hero selection" });
    await page.locator("text=No effect goes with this movement.").waitFor();
    expect((await colors()).of.blue < 0.001, "nothing yet");
    await moveChoice().selectOption({ label: "Sleep dagger" });
    await inMove("ability_sleep_dagger");
    await page.locator("text=This movement comes with: Cast.").waitFor();
    // The ones can be in front of the others for a moment.
    const most = { blue: 0, green: 0 };
    for (let i = 0; i < 20 && !(most.blue > 0.001 && most.green > 0.001); i++) {
      await page.waitForTimeout(250);
      const { of } = await colors();
      most.blue = Math.max(most.blue, of.blue);
      most.green = Math.max(most.green, of.green);
    }
    expect(most.blue > 0.001 && most.green > 0.001, `blue dots, and the figure's own green ones: ${JSON.stringify(most)}`);
    const asked = await page.evaluate(() => window.__dcmmPreview.effectsAsked);
    expect(asked.at(-1) === "models/mock/clips/ability_sleep_dagger.vnmclip_c", `asked for by the animation: ${asked}`);
  });
  await check("3D preview: an effect can be chosen, and those a mod changes say so", async () => {
    const effect = page.locator('.preview-side label:has-text("Effect") select');
    await effect.locator("option").nth(3).waitFor({ state: "attached" });
    const offered = await effect.locator("option").allInnerTexts();
    expect(offered.join("|") === "With the movement|Shield (changed by a mod)|Cast|Muzzle flash", `what there is: ${offered.join("|")}`);
    await effect.selectOption({ label: "Shield (changed by a mod)" });
    await page.locator("text=Plays again and again on the hero").waitFor();
    await until(({ of }) => of.gold > 0.001 && of.blue < 0.001, "gold dots in the place of the blue ones");
    // Hidden effects come back with the choice of another one.
    await switchOf("Hide the effects").click();
    await page.locator("text=Effects are hidden.").waitFor();
    expect((await colors()).of.gold < 0.001, "all of them are hidden");
    await effect.selectOption({ label: "With the movement" });
    await page.locator("text=This movement comes with: Cast.").waitFor();
    await effectsAre("seen");
    // Without the mod nothing is changed by it.
    await page.click('.preview-with button:has-text("No mods")');
    await page.waitForFunction(() => [...document.querySelectorAll(".preview-side option")].some((o) => o.textContent === "Shield"));
  });
  await page.context().close();
  page = await openApp(browser, "?moving&effects&onlyeffects", problems);
  await check("3D preview: a mod that only changes effects opens with the first of them on the game's hero", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await page.locator("text=The game's model with this mod's effects.").waitFor();
    await page.locator("text=Plays again and again on the hero").waitFor();
    expect((await page.locator('.preview-side label:has-text("Effect") select').inputValue()) === "particles/mock/shield.vpcf_c", "the one it changes is chosen");
    expect((await page.locator('.preview-side [role="radio"]:has-text("Colors")').count()) === 0, "there are no colors of a model to change");
    await until(({ of }) => of.gold > 0.001, "it plays");
    // To compare: the same effect as the game has it.
    await page.click('.preview-with button:has-text("No mods")');
    await page.waitForFunction(() => window.__dcmmPreview.effectsAsked.filter((a) => a === "particles/mock/shield.vpcf_c").length === 2);
    await page.waitForFunction(() => [...document.querySelectorAll(".preview-side option")].some((o) => o.textContent === "Shield"));
    expect((await page.locator('.preview-side label:has-text("Effect") select').inputValue()) === "particles/mock/shield.vpcf_c", "it stays chosen");
  });
  await page.context().close();
  page = await openApp(browser, "?effectsfail", problems);
  await check("3D preview: a model whose effects cannot be read is shown without them", async () => {
    await openMod("Midnight Haze");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    expect((await colors()).main === "red" && (await switchOf("Hide the effects").count()) === 0, "it is there, without a switch");
  });
  await page.context().close();

  // ---- other colors for a skin ---------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("colors: what the window shows is what the saved textures get", async () => {
    const examples = JSON.parse(readFileSync(join(root, "tests", "fixtures", "recolor.json"), "utf8"));
    expect(examples.length >= 5, "there are examples");
    for (const [i, { recolor, colors: before, painted }] of examples.filter((e) => !e.places).entries()) {
      const both = await page.evaluate(([r, c]) => window.__dcmmPreview.paintBoth(r, c), [recolor, before]);
      for (const [who, most] of [["here", 1], ["card", 2]]) {
        const off = painted.map((want, k) => Math.max(...want.map((v, c) => Math.abs(v - both[who][k][c]))));
        const worst = off.indexOf(Math.max(...off));
        expect(off[worst] <= most, `example ${i + 1}, ${who}: ${before[worst]} becomes ${both[who][worst]} instead of ${painted[worst]}`);
      }
    }
  });
  await check("patterns: what the window shows is what the saved textures get", async () => {
    const examples = JSON.parse(readFileSync(join(root, "tests", "fixtures", "recolor.json"), "utf8")).filter((e) => e.places);
    expect(new Set(examples.map((e) => e.recolor.changes[0].pattern.kind)).size === 12, "each pattern is among the examples");
    for (const { recolor, colors: before, places, painted } of examples) {
      const { card } = await page.evaluate(([r, c, p]) => window.__dcmmPreview.paintBoth(r, c, p), [recolor, before, places]);
      const off = painted.map((want, k) => Math.max(...want.map((v, c) => Math.abs(v - card[k][c]))));
      // Just at an edge between two colors the last digit can decide.
      const others = off.flatMap((o, k) => (o > 3 ? [`${before[k]} at ${places[k]} becomes ${card[k]} instead of ${painted[k]}`] : []));
      expect(others.length <= 1, `${recolor.changes[0].pattern.kind}: ${others.length} of ${off.length} differ: ${others.slice(0, 3).join("; ")}`);
      expect(new Set(painted.map(String)).size > 4, `${recolor.changes[0].pattern.kind}: several colors came out`);
    }
  });
  await check("colors: a click on the model, a new color, and a skin of its own that takes the other one's place", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    const main = page.locator('.colors .field:has-text("Main colors") .swatch');
    await main.nth(1).waitFor();
    expect((await main.evaluateAll((s) => s.map((b) => b.getAttribute("aria-label")))).join("|") === "Change #d72d28|Change #5a5a5f", "the body's color first, then the gun's");
    const save = page.locator('.color-save button[type="submit"]');
    expect(await save.isDisabled(), "nothing to save yet");
    await clickModel(0.05, 0.1);
    expect((await changed()) === "", "beside the model there is no color");
    await clickModel(0.5, 0.42);
    expect((await changed()) === "#d72d28 becomes #d72d28", await changed());
    await clickModel(0.5, 0.3);
    expect((await changed()) === "#d72d28 becomes #d72d28", "the same color again opens what is there");
    expect(await save.isDisabled(), "a color that stays is no change");
    await page.click('.color-change-more button[aria-label="Make it #2f7bd0"]');
    const blue = await colors();
    expect(blue.main === "blue" && blue.gray > 0.01, `the body is blue, the gun is not: ${JSON.stringify(blue)}`);
    expect((await main.count()) === 1, "a color that was changed is no longer offered");
    // What the open color does not touch goes dark.
    await page.getByLabel("Light up what the open color touches").check();
    const lit = await colors();
    expect(lit.main === "blue" && lit.dark > blue.dark + 0.02, `the gun is dark: ${blue.dark} -> ${lit.dark}`);
    await page.getByLabel("Light up what the open color touches").uncheck();
    await page.fill('.color-save input[type="text"], .color-save .input', "Blue detective");
    // The message is there only for a moment, so the page itself notes it.
    await page.evaluate(() => {
      window.__over = [];
      new MutationObserver(() => window.__over.push(document.querySelector(".preview-over")?.textContent ?? "")).observe(document.body, { childList: true, subtree: true, characterData: true });
    });
    await save.click();
    await page.locator('.toast:has-text("Blue detective\\" was made and is switched on")').waitFor();
    expect((await page.evaluate(() => window.__over)).some((t) => t.startsWith("Painting texture")), "it said that it paints");
    expect((await page.locator(".preview3d").count()) === 0, "the preview is closed");
    const [asked] = await paints();
    expect(asked.from.type === "mod" && asked.from.unit === 0 && asked.model.endsWith("/haze.vmdl") && asked.instead === true && asked.replace === null && asked.pictures === false && asked.name === "Blue detective", JSON.stringify({ ...asked, cover: null }));
    expect(JSON.stringify(asked.recolor) === '{"all":{"hue":0,"strength":1,"light":1},"changes":[{"from":"#d72d28","to":"#2f7bd0","reach":0.12,"only":null}]}', JSON.stringify(asked.recolor));
    expect(asked.cover.startsWith("data:image/jpeg;base64,") && asked.cover.length > 2000, "with a picture of it");
    await page.click('.toast:has-text("Blue detective") button:has-text("Open")');
    await page.locator('.modal h2:has-text("Blue detective")').waitFor();
    await page.locator('text=Made with DCMM from "Noir Detective Haze" by changing its colors').waitFor();
    expect((await page.locator('.modal button:has-text("Find on GameBanana")').count()) === 0, "there is no page to look for");
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "hidden" });
    const on = (name) => page.locator(`.mod-card:has-text("${name}") button[role="switch"], .mod-row:has-text("${name}") button[role="switch"]`).first().getAttribute("aria-checked");
    expect((await on("Blue detective")) === "true" && (await on("Noir Detective Haze")) === "false", "it took the other one's place");
  });
  await check("colors: a skin made here gets other ones again, from the colors underneath", async () => {
    await openMod("Blue detective");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0, "plain");
    expect((await changed()) === "#d72d28 becomes #2f7bd0", "its colors are there again");
    expect((await colors()).main === "blue", "and shown");
    const save = page.locator('.color-save button[type="submit"]');
    expect((await save.innerText()) === "Save the changes" && (await save.isDisabled()), "nothing new to save");
    await page.click('.preview-side [role="radio"]:has-text("View")');
    await shown(0, "mod", 0);
    expect((await colors()).main === "blue", "as it was saved");
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    await shown(0, "mod", 0, "plain");
    await page.getByLabel("Hue", { exact: true }).fill("0");
    await page.getByLabel("Strength", { exact: true }).fill("0");
    // The change of one color goes on top of what is done to all.
    expect((await colors()).main === "blue", "one color's own change counts more");
    await page.click('button[aria-label="Leave #d72d28 as it was"]');
    expect((await colors()).main === "gray", "without it all is gray");
    await page.click('.preview-side [role="radio"]:has-text("View")');
    await page.locator("text=What you changed is shown, but not saved yet.").waitFor();
    expect((await colors()).main === "gray", "still shown there");
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    await save.click();
    await page.locator('.toast:has-text("Blue detective\\" was changed")').waitFor();
    const again = (await paints()).at(-1);
    expect(again.replace === again.from.id && again.recolor.changes.length === 0 && again.recolor.all.strength === 0 && again.instead === false, JSON.stringify({ ...again, cover: null }));
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
  });
  await check("colors: the game's own look of a hero, and a question before unsaved colors are lost", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero look")');
    await page.locator('.modal .chip:has-text("Infernus")').click();
    await page.locator('.modal h2:has-text("Infernus in 3D")').waitFor();
    await shown("", "game", 0);
    await page.click('.colors button[aria-label^="Change #2d55d7"]');
    await page.locator(".color-change-more").waitFor();
    await page.locator('input[aria-label="New color instead of #2d55d7"]').fill("#ffcc22");
    expect((await colors()).main === "gold", "any color can be typed or picked");
    await page.keyboard.press("Escape");
    await page.locator('.modal h2:has-text("Close without saving?")').waitFor();
    await page.click('.modal:has(h2:has-text("Close without saving?")) button:has-text("Cancel")');
    expect((await page.locator(".preview3d").count()) === 1 && (await changed()) === "#2d55d7 becomes #ffcc22", "nothing is lost");
    expect((await page.locator('.color-save label:has-text("in place of")').count()) === 0, "there is no skin to take the place of");
    await page.locator('.color-save button[type="submit"]').click();
    await page.locator('.toast:has-text("Infernus (my version)\\" was made")').waitFor();
    const asked = (await paints()).at(-1);
    expect(asked.from.type === "hero" && asked.from.hero === "Infernus" && asked.replace === null && asked.instead === false, JSON.stringify({ ...asked, cover: null }));
    // From a hero's own window, too; without a change it closes at once.
    await page.locator('.hero-card:has-text("Infernus")').click();
    await page.locator('.skin-options li:has-text("Infernus (my version)") >> text=Made from the default look').waitFor();
    await page.click('button[aria-label="Look at Infernus without mods in 3D"]');
    await shown("", "game", 0);
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "", problems);
  await check("patterns: a color becomes checks in colors and a size of their own, and the skin keeps them", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    await clickModel(0.5, 0.42);
    const tile = (name) => page.locator(`.pattern-tile[aria-label="${name}"]`);
    const chosen = () => page.locator('.pattern-tile[aria-pressed="true"]').evaluateAll((all) => all.map((b) => b.title).join());
    const others = () => page.locator('.pattern-colors input[type="color"]').evaluateAll((all) => all.map((i) => i.value).join());
    expect((await page.locator(".pattern-tile").count()) === 13 && (await chosen()) === "One color", "twelve patterns, none chosen");
    const pictures = await page.locator('.pattern-tile[style*="data:image/png"]').evaluateAll((all) => new Set(all.map((b) => b.style.backgroundImage)).size);
    expect(pictures === 12, `each pattern has a picture of its own: ${pictures}`);
    const save = page.locator('.color-save button[type="submit"]');
    expect(await save.isDisabled(), "nothing to save yet");
    await tile("Checks").click();
    expect((await chosen()) === "Checks" && (await changed()) === "#d72d28 becomes checks" && !(await save.isDisabled()), "a pattern on the old color is a change, too");
    await page.click('.color-change-more button[aria-label="Make it #2f7bd0"]');
    await page.getByLabel("Second color of the pattern").fill("#e0b13a");
    const both = await colors();
    expect(both.of.blue > 0.25 && both.of.gold > 0.25 && both.of.red < 0.02, `blue and gold on the model: ${JSON.stringify(both.of)}`);
    // Colors that were chosen stay with another pattern; those that came with one do not.
    await tile("Stripes").click();
    expect((await others()) === "#e0b13a", "the gold stays");
    await page.getByLabel("One more color for the pattern").click();
    expect((await others()).split(",").length === 2, "a third color");
    await page.getByLabel("Third color of the pattern").fill("#ececec");
    await page.getByLabel("Size of the pattern").fill("1");
    await page.locator('.color-slider:has-text("Size of the pattern"):has-text("200%")').waitFor();
    const three = await colors();
    expect(three.of.blue > 0.12 && three.of.gold > 0.12 && three.of.gray > both.of.gray + 0.12, `three colors: ${JSON.stringify(three.of)}`);
    await page.fill('.color-save input[type="text"], .color-save .input', "Striped detective");
    await save.click();
    await page.locator('.toast:has-text("Striped detective\\" was made")').waitFor();
    const [asked] = await paints();
    expect(JSON.stringify(asked.recolor.changes) === '[{"from":"#d72d28","to":"#2f7bd0","reach":0.12,"only":null,"pattern":{"kind":"stripes","colors":["#e0b13a","#ececec"],"size":2}}]', JSON.stringify(asked.recolor));
    await page.click('.toast:has-text("Striped detective") button:has-text("Open")');
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0, "plain");
    expect((await changed()) === "#d72d28 becomes stripes" && (await save.isDisabled()), "it is there again");
    await page.click(".color-change-open");
    expect((await chosen()) === "Stripes" && (await others()) === "#e0b13a,#ececec", "with its colors");
    await page.getByLabel("Without the second color").click();
    expect((await others()) === "#ececec" && (await page.getByLabel("Without the second color").count()) === 0, "one other color has to stay");
    await tile("One color").click();
    expect((await changed()) === "#d72d28 becomes #2f7bd0" && (await page.locator(".pattern-colors").count()) === 0, "plain again");
    expect((await colors()).main === "blue", "and so on the model");
  });
  await page.context().close();
  const colorsLogged = [];
  page = await openApp(browser, "?sharedtexture&paintfail", colorsLogged);
  await check("colors: what cannot be changed or saved says so, and the colors are kept", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    await clickModel(0.577, 0.5);
    await page.locator('.colors [role="status"]:has-text("a texture the game uses for other things")').waitFor();
    expect((await changed()) === "", "the gun's color is not taken up");
    await clickModel(0.5, 0.42);
    expect((await page.locator('.colors [role="status"]').count()) === 0, "the note goes with the next click");
    await page.click('.color-change-more button[aria-label="Make it #76a83c"]');
    await page.getByLabel("Only on the part it was picked from").check();
    await page.locator('.color-save button[type="submit"]').click();
    await page.locator(".toast:has-text('None of these colors is on this model')").waitFor();
    expect((await page.locator(".preview3d").count()) === 1 && (await changed()) === "#d72d28 becomes #76a83c", "the window stays with the colors");
    expect((await paints())[0].recolor.changes[0].only === "skin.vtex_c", "only on that texture");
  });
  await page.context().close();
  // The refusal is in the log; anything else is not expected.
  problems.push(...colorsLogged.filter((line) => !line.includes("None of these colors is on this model")));
  // ---- parts of a model ----------------------------------------------------------------
  page = await openApp(browser, "", problems);
  /** The list of parts as it stands: what is off is in brackets. */
  const partList = async () => (await page.locator(".model-parts button").evaluateAll((all) => all.map((b) => (b.getAttribute("aria-checked") === "true" ? b.innerText : `(${b.innerText})`).replace(/\s+/g, " ")))).join(", ");
  await check("parts: the one under the pointer is marked, a click hides it, the list brings it back, and a skin is made without it", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    await page.click('.preview-side [role="radio"]:has-text("Parts")');
    await page.locator(".model-parts button").first().waitFor();
    expect((await partList()) === "mock body 50%, mock head 17%, mock gun 17%, mock holster not in view", await partList());
    const whole = await colors();
    const save = page.locator('.color-save button[type="submit"]');
    expect(await save.isDisabled(), "nothing to save yet");
    const box = await stage().boundingBox();
    await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.16);
    await page.locator('.model-parts .marked:has-text("mock head")').waitFor();
    await page.locator("text=This is mock head.").waitFor();
    await page.mouse.move(box.x + box.width * 0.02, box.y + box.height * 0.5);
    await page.locator(".model-parts .marked").waitFor({ state: "detached" });
    await clickModel(0.5, 0.16);
    await page.locator('.model-parts button[aria-checked="false"]:has-text("mock head")').waitFor();
    const headless = await colors();
    expect(headless.share < whole.share * 0.95 && headless.gray > whole.gray, `less of it is seen: ${whole.share} -> ${headless.share}`);
    await page.click('.model-parts button:has-text("mock gun")');
    expect((await colors()).gray === 0, "the gun is gone, too");
    expect((await partList()) === "mock body 50%, (mock head 17%), (mock gun 17%), mock holster not in view", await partList());
    // Pointing at a hidden one shows where it would be.
    const look = async () => {
      await page.waitForTimeout(120);
      return page.evaluate(async (bytes) => {
        const image = await createImageBitmap(new Blob([Uint8Array.from(bytes)], { type: "image/png" }));
        const canvas = document.createElement("canvas");
        [canvas.width, canvas.height] = [image.width, image.height];
        const pen = canvas.getContext("2d");
        pen.drawImage(image, 0, 0);
        return Array.from(pen.getImageData(Math.round(image.width * 0.5), Math.round(image.height * 0.16), 1, 1).data);
      }, Array.from(await stage().screenshot()));
    };
    await page.mouse.move(box.x + 5, box.y + box.height + 40);
    const nothing = await look();
    await page.locator('.model-parts button:has-text("mock head")').hover();
    const shade = await look();
    expect(Math.max(...shade.map((v, i) => Math.abs(v - nothing[i]))) > 12, `a shade of it: ${nothing} -> ${shade}`);
    await page.click('button:has-text("Show all parts again")');
    expect(!(await partList()).includes("(") && (await save.isDisabled()), "all of it is there again");
    // All of it cannot go.
    for (const part of ["body", "head", "gun", "holster"]) await page.click(`.model-parts button:has-text("mock ${part}")`);
    await page.locator("text=Every part is hidden: something has to stay.").waitFor();
    expect(await save.isDisabled(), "so it cannot be saved");
    for (const part of ["body", "gun", "holster"]) await page.click(`.model-parts button:has-text("mock ${part}")`);
    await page.locator(".color-save:has-text('1 part hidden.')").waitFor();
    expect((await page.locator('.color-save label:has-text("pictures of")').count()) === 0, "there are no colors for the pictures");
    await page.fill(".color-save .input", "Headless");
    await save.click();
    await page.locator('.toast:has-text("Headless\\" was made and is switched on")').waitFor();
    const [asked] = await paints();
    expect(asked.hidden.join() === "models/mock/mock_head.vmat" && asked.recolor.changes.length === 0 && asked.instead === true && asked.replace === null, JSON.stringify({ ...asked, cover: null }));
    await page.click('.toast:has-text("Headless") button:has-text("Open")');
    await page.locator('text=Made with DCMM from "Noir Detective Haze" by hiding 1 part of the model').waitFor();
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
    expect((await page.locator('.mod-card:has-text("Headless") .flag:has-text("Parts"), .mod-row:has-text("Headless") .badge:has-text("Parts")').count()) === 1, "the library says what was changed");
  });
  await check("parts: a skin made here gets them back, and colors as well", async () => {
    await openMod("Headless");
    await page.click('.installed-head button:has-text("3D preview")');
    await shown(0, "mod", 0);
    const bare = (await colors()).share;
    await page.click('.preview-side [role="radio"]:has-text("Parts")');
    await shown(0, "mod", 0, "plain");
    await page.locator(".model-parts button").first().waitFor();
    expect((await partList()).includes("(mock head 17%)") && (await colors()).share === bare, "it is hidden, but can be had back");
    const save = page.locator('.color-save button[type="submit"]');
    expect(await save.isDisabled(), "nothing new to save");
    await page.click('.model-parts button:has-text("mock head")');
    await page.click('.model-parts button:has-text("mock gun")');
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    const main = page.locator('.colors .field:has-text("Main colors") .swatch');
    await main.first().waitFor();
    expect((await main.count()) === 1, "the color of a hidden part is not offered");
    await main.first().click();
    await page.click('.color-change-more button[aria-label="Make it #2f7bd0"]');
    await page.click('.preview-side [role="radio"]:has-text("View")');
    await page.locator("text=What you changed is shown, but not saved yet.").waitFor();
    const both = await colors();
    expect(both.main === "blue" && both.gray === 0, `blue, and without the gun: ${JSON.stringify(both)}`);
    await page.click('.preview-side [role="radio"]:has-text("Parts")');
    await page.locator(".color-save:has-text('1 color changed, 1 part hidden.')").waitFor();
    await save.click();
    await page.locator('.toast:has-text("Headless\\" was changed")').waitFor();
    const again = (await paints()).at(-1);
    expect(again.replace === again.from.id && again.hidden.join() === "models/mock/mock_gun.vmat" && again.recolor.changes[0].to === "#2f7bd0", JSON.stringify({ ...again, cover: null }));
    await page.locator('text=Made with DCMM from "Noir Detective Haze" by changing its colors and hiding 1 part of the model').waitFor();
    await page.click('.installed-head button:has-text("3D preview")');
    await shown(0, "mod", 0);
    const saved = await colors();
    expect(saved.main === "blue" && saved.gray === 0, "as it was saved");
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
  });
  await page.context().close();
  page = await openApp(browser, "?onepiece", problems);
  await check("parts: a model in one piece has none to hide", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    await page.click('.preview-side [role="radio"]:has-text("Parts")');
    await page.locator("text=This model is made in one piece, so nothing of it can be hidden.").waitFor();
    await clickModel(0.5, 0.42);
    expect((await page.locator(".model-parts").count()) === 0 && (await page.locator('.color-save button[type="submit"]').isDisabled()), "a click does nothing");
  });
  await page.context().close();

  // ---- pictures of a hero --------------------------------------------------------------
  page = await openApp(browser, "", problems);
  /** A picture 400 wide and 200 high, red on the left and blue on the right, as a file. */
  const redBlue = async () => {
    const url = await page.evaluate(() => {
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [400, 200];
      const pen = canvas.getContext("2d");
      pen.fillStyle = "#ff0000";
      pen.fillRect(0, 0, 200, 200);
      pen.fillStyle = "#0000ff";
      pen.fillRect(200, 0, 200, 200);
      return canvas.toDataURL("image/png");
    });
    return { name: "red-blue.png", mimeType: "image/png", buffer: Buffer.from(url.split(",")[1], "base64") };
  };
  /** The color at a place of the frame, given as shares of it. */
  const inFrame = (x, y) =>
    page.locator(".pics-frame canvas").evaluate(
      (canvas, [x, y]) => {
        const [r, g, b, a] = canvas.getContext("2d").getImageData(Math.floor(canvas.width * x), Math.floor(canvas.height * y), 1, 1).data;
        return a < 128 ? "nothing" : r > 200 && b < 60 && g < 60 ? "red" : b > 200 && r < 60 ? "blue" : r > 180 && g > 90 && b < 90 ? "orange" : `${r},${g},${b}`;
      },
      [x, y],
    );
  /** Waits until these places of the frame have these colors: it is drawn a moment after a change. */
  const frameShows = async (why, ...places) => {
    let seen = [];
    for (let i = 0; i < 100; i++) {
      seen = [];
      for (const [x, y] of places) seen.push(await inFrame(x, y));
      if (places.every(([, , want], k) => (want.startsWith("!") ? seen[k] !== want.slice(1) : seen[k] === want))) return;
      await page.waitForTimeout(50);
    }
    expect(false, `${why}: ${seen.join(", ")}`);
  };
  const yours = async () => (await page.locator(".pics-list li:has(.badge) strong").allInnerTexts()).join("|");
  const heroRequests = () => page.evaluate(() => window.__dcmmPreview.heroRequests.map((r) => ({ ...r, cover: r.cover?.slice(0, 22), pictures: r.pictures.map((p) => ({ kind: p.kind, bytes: atob(p.pixels).length, first: [0, 1, 2, 3].map((i) => atob(p.pixels).charCodeAt(i)) })) })));
  await check("hero pictures: one of your own is placed in the frame, used for all, and saved as a mod", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero pictures")');
    await page.locator('.modal .chip:has-text("Infernus")').click();
    await page.locator('.modal h2:has-text("Pictures of Infernus")').waitFor();
    await page.locator(".pics-frame canvas").waitFor();
    expect((await page.locator(".pics-list strong").allInnerTexts()).join("|") === "Card|Card, hurt|Card, gloating|Small portrait|Minimap|Top bar|Weapon", "all the game has");
    await frameShows("the game's own first", [0.5, 0.45, "orange"], [0.02, 0.02, "nothing"]);
    const save = page.locator('.pics-save button[type="submit"]');
    expect(await save.isDisabled(), "nothing to save yet");
    await page.setInputFiles('input[aria-label="Picture file"]', await redBlue());
    await page.locator(".pics-tools").waitFor();
    expect((await yours()) === "Card", await yours());
    await frameShows("it fills the frame, the middle in the middle", [0.1, 0.5, "red"], [0.9, 0.5, "blue"]);
    // To the right by more than half the frame: only the red half is left in it.
    const box = await page.locator(".pics-frame").boundingBox();
    await page.mouse.move(box.x + box.width * 0.2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.8, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    await frameShows("it was moved", [0.98, 0.5, "red"]);
    await page.click('button[aria-label="Mirror it"]');
    await frameShows("and mirrored", [0.02, 0.5, "blue"]);
    await page.click('button[aria-label="Mirror it"]');
    // The wheel zooms out until its edges show; round cuts the corners off.
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    for (let i = 0; i < 8; i++) await page.mouse.wheel(0, 100);
    await frameShows("smaller than the frame", [0.5, 0.02, "nothing"]);
    await page.getByLabel("Zoom", { exact: true }).fill("0");
    await page.getByLabel("Round").check();
    await frameShows("round", [0.02, 0.02, "nothing"], [0.5, 0.02, "!nothing"]);
    await page.click('button:has-text("Use it for all of them")');
    expect((await yours()) === "Card|Card, hurt|Card, gloating|Small portrait|Minimap|Top bar", await yours());
    await page.fill('.pics-save input[aria-label="Name of the mod"]', "Two colors");
    await save.click();
    await page.locator('.toast:has-text("Two colors\\" was made and is switched on")').waitFor();
    const [asked] = await heroRequests();
    expect(asked.hero === "Infernus" && asked.name === "Two colors" && asked.replace === null && asked.drop.length === 0 && asked.cover === "data:image/jpeg;base64", JSON.stringify(asked));
    expect(asked.pictures.map((p) => `${p.kind} ${p.bytes}`).join() === "card 425600,hurt 425600,gloat 425600,small 65536,minimap 10000,topBar 96000", JSON.stringify(asked.pictures));
    expect(asked.pictures[1].first.join() === "255,0,0,255", "red, green, blue, opacity: the corner of one that fills its frame");
  });
  await check("hero pictures: a mod made of them is changed: one is new, one goes back to the game's", async () => {
    await page.click('.toast:has-text("Two colors") button:has-text("Open")');
    await page.locator("text=Made with DCMM: pictures of Infernus you chose").waitFor();
    expect((await page.locator('.modal button:has-text("Find on GameBanana")').count()) === 0, "there is no page to look for");
    await page.click('.installed-head button:has-text("Change pictures")');
    await page.locator(".pics-frame canvas").waitFor();
    await page.waitForFunction(() => document.querySelectorAll(".pics-list li .badge").length === 6);
    await page.locator('.pics-list button:has-text("Small portrait")').click();
    await frameShows("as they were saved", [0.02, 0.02, "red"]);
    await page.locator('.pics-main button:has-text("The game\'s own")').click();
    await frameShows("back to the game's", [0.5, 0.45, "orange"]);
    await page.locator('.pics-list button:has-text("Weapon")').click();
    await page.setInputFiles('input[aria-label="Picture file"]', await redBlue());
    await page.locator(".pics-tools").waitFor();
    expect((await page.locator('button:has-text("Use it for all of them")').count()) === 0, "a weapon is no picture of the hero");
    await page.click('.pics-save button:has-text("Save the pictures")');
    await page.locator('.toast:has-text("Two colors\\" has its new pictures")').waitFor();
    const asked = (await heroRequests()).at(-1);
    expect(asked.replace?.startsWith("local-pictures") && asked.drop.join() === "small" && asked.pictures.map((p) => p.kind).join() === "weapon", JSON.stringify(asked));
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
  });
  await check("hero pictures: from the 3D view, pasted, a file that is none, and a question before they are lost", async () => {
    await openMod("Midnight Haze");
    await page.click('.installed-head button:has-text("3D preview")');
    await shown(0, "mod", 0);
    await page.click('.preview-tools button[aria-label="Use this view as a picture of Haze"]');
    await page.locator('.modal h2:has-text("Pictures of Haze")').waitFor();
    await page.locator(".pics-tools").waitFor();
    expect((await yours()) === "Card", "the card is the view");
    // The empty space around the figure is cut off: its head is at the upper edge.
    await page.waitForFunction(() => {
      const canvas = document.querySelector(".pics-frame canvas");
      const { data } = canvas.getContext("2d").getImageData(0, 0, canvas.width, 12);
      return [...data].filter((v, i) => i % 4 === 3 && v > 128).length > 40;
    });
    await page.locator('.pics-list button:has-text("Minimap")').click();
    const file = await redBlue();
    await page.evaluate((bytes) => {
      const data = new DataTransfer();
      data.items.add(new File([Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0))], "x.png", { type: "image/png" }));
      window.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data }));
    }, file.buffer.toString("base64"));
    await page.locator('.pics-list li:has-text("Minimap") .badge').waitFor();
    await frameShows("pasted", [0.1, 0.5, "red"]);
    await page.setInputFiles('input[aria-label="Picture file"]', { name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("no picture") });
    await page.locator('.toast:has-text("This file could not be read as a picture.")').waitFor();
    await frameShows("the one before stays", [0.1, 0.5, "red"]);
    await page.keyboard.press("Escape");
    await page.locator('.modal h2:has-text("Close without saving?")').waitFor();
    await page.locator('.modal:has(h2:has-text("Close without saving?")) button.btn-danger').click();
    await page.locator(".pics").waitFor({ state: "detached" });
    expect((await page.locator(".preview3d").count()) === 1, "the preview is still there");
  });
  await check("colors: the hero's pictures get them, too, if wanted", async () => {
    await page.click('.preview-side [role="radio"]:has-text("Colors")');
    await page.locator(".color-save").waitFor();
    await page.getByLabel("Strength", { exact: true }).fill("0");
    expect((await page.locator(".painted-card").count()) === 0, "only if wanted");
    await page.getByLabel(/The same colors for the pictures of Haze/).check();
    await page.locator(".painted-card").waitFor();
    await page.waitForFunction(() => {
      const canvas = document.querySelector(".painted-card");
      const [r, g, b, a] = canvas.getContext("2d").getImageData(canvas.width / 2, canvas.height * 0.45, 1, 1).data;
      return canvas.width === 280 && a === 255 && Math.abs(r - g) < 4 && Math.abs(g - b) < 4;
    });
    await page.locator('.color-save button[type="submit"]').click();
    await page.locator('.toast:has-text("Midnight Haze (my version)\\" was made")').waitFor();
    expect((await paints()).at(-1).pictures === true, "the request says so");
  });
  await page.context().close();
  // ---- sounds of a hero ----------------------------------------------------------------
  page = await openApp(browser, "", problems);
  /** A tone as a WAV file: `loud` is its highest point, 1 is all there is. */
  const tone = (name, { hertz = 440, seconds = 0.5, loud = 0.9, channels = 1, rate = 44100 } = {}) => {
    const count = Math.round(seconds * rate);
    const wav = Buffer.alloc(44 + count * channels * 2);
    wav.write("RIFF", 0);
    wav.writeUInt32LE(wav.length - 8, 4);
    wav.write("WAVEfmt ", 8);
    [[16, 16, 4], [20, 1, 2], [22, channels, 2], [24, rate, 4], [28, rate * channels * 2, 4], [32, channels * 2, 2], [34, 16, 2]].forEach(([at, v, size]) => wav.writeUIntLE(v, at, size));
    wav.write("data", 36);
    wav.writeUInt32LE(count * channels * 2, 40);
    for (let i = 0; i < count; i++) for (let c = 0; c < channels; c++) wav.writeInt16LE(Math.round(Math.sin((i * hertz * 2 * Math.PI) / rate) * loud * 32767), 44 + (i * channels + c) * 2);
    return { name, mimeType: "audio/wav", buffer: wav };
  };
  const soundRequests = () => page.evaluate(() => window.__dcmmPreview.soundRequests.map((r) => ({ ...r, cover: r.cover?.slice(0, 22) })));
  const heard = () => page.evaluate(() => window.__dcmmPreview.heardSounds.splice(0));
  const soundRow = (name) => page.locator(`.snd-list li:has(strong:text-is("${name}"))`);
  await check("hero sounds: in groups as the game has them, each can be heard", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero sounds")');
    await page.locator('.modal .chip:has-text("Haze")').click();
    await page.locator('.modal h2:has-text("Sounds of Haze")').waitFor();
    await page.locator(".snd-list li").first().waitFor();
    expect((await page.locator(".snd-groups button").allInnerTexts()).map((t) => t.replace(/\s+/g, " ")).join("|") === "Sleep Dagger 3|Weapon 3|Voice lines 300", (await page.locator(".snd-groups button").allInnerTexts()).join("|"));
    expect(await page.locator('.pics-save button[type="submit"]').isDisabled(), "nothing to save yet");
    // One of several is played each time; a sound that repeats plays until it is stopped.
    await page.click('.snd-groups button:has-text("Weapon")');
    await page.locator('.snd-details:has-text("one of 3 sounds each time")').waitFor();
    await page.locator(".snd-details canvas").waitFor();
    await heard();
    for (let i = 0; i < 2; i++) {
      await soundRow("Fire").locator('button[aria-label="Play Fire"]').click();
      await soundRow("Fire").locator('button[aria-label="Stop Fire"]').waitFor();
      await soundRow("Fire").locator('button[aria-label="Play Fire"]').waitFor();
    }
    expect((await heard()).join() === "game sounds/weapons/haze/fire_02.vsnd_c", "the first was there already, then the second");
    await page.click('.snd-groups button:has-text("Sleep Dagger")');
    await soundRow("Sleep").locator(".snd-row").click();
    await page.locator('.snd-details:has-text("Also heard with items and the game itself: it changes there, too.")').waitFor();
    await soundRow("Projectile loop").locator("button.mini").click();
    await page.waitForTimeout(900);
    await soundRow("Projectile loop").locator('button[aria-label="Stop Projectile loop"]').click();
    await soundRow("Projectile loop").locator('button[aria-label="Play Projectile loop"]').waitFor();
  });
  await check("hero sounds: two of your own take turns, as loud as the game's, and become a mod", async () => {
    await page.click('.snd-groups button:has-text("Weapon")');
    await page.setInputFiles('input[aria-label="Sound files"]', [tone("bang.wav", { loud: 0.9 }), tone("pop.wav", { loud: 0.05, channels: 2, rate: 48000, seconds: 1 })]);
    await page.locator(".snd-clip").nth(1).waitFor();
    expect((await page.locator(".snd-clip").allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim()).join("|") === "bang.wav (0.5 s) Play|pop.wav (1.0 s) Play", (await page.locator(".snd-clip").allInnerTexts()).join("|"));
    await soundRow("Fire").locator('.badge:has-text("Yours")').waitFor();
    // The one after a shot stays silent, the third is left.
    await soundRow("Fire, tail").locator(".snd-row").click();
    await page.click('.snd-details button:has-text("Silence")');
    await page.locator('.snd-details:has-text("Nothing is heard.")').waitFor();
    expect(await soundRow("Fire, tail").locator("button.mini").isDisabled(), "there is nothing to play");
    await page.locator('.snd-middle button:has-text("Silence the others")').waitFor();
    await page.locator('.pics-save:has-text("3 of your own, 1 silent")').waitFor();
    await page.fill('.pics-save input[aria-label="Name of the mod"]', "Bang and pop");
    await page.click('.pics-save button:has-text("Save as a mod")');
    await page.locator('.toast:has-text("Bang and pop\\" was made and is switched on")').waitFor();
    const [asked] = await soundRequests();
    const at = (n) => `sounds/weapons/haze/${n}.vsnd_c`;
    expect(asked.hero === "Haze" && asked.name === "Bang and pop" && asked.replace === null && asked.drop.length === 0 && asked.cover === "data:image/jpeg;base64", JSON.stringify(asked));
    expect(JSON.stringify(asked.sounds.map((s) => s.files)) === JSON.stringify([[at("fire_01"), at("fire_03")], [at("fire_02")], [at("fire_tail_01")]]) && asked.sounds[2].own === null, JSON.stringify(asked.sounds));
    // The game's is a tone of a quarter of what there is: both are now as loud, whatever they were.
    const [bang, pop] = asked.sounds.map((s) => s.own);
    expect(bang.channels === 1 && bang.count === 22050 && Math.abs(bang.peak / 8192 - 1) < 0.04, JSON.stringify(bang));
    expect(pop.channels === 2 && Math.abs(pop.count - 44100) < 50 && Math.abs(pop.peak / 8192 - 1) < 0.04, JSON.stringify(pop));
  });
  await check("hero sounds: a mod made of them is changed: one is new, one goes back to the game's", async () => {
    await page.click('.toast:has-text("Bang and pop") button:has-text("Open")');
    await page.locator("text=Made with DCMM: 4 sounds of Haze").waitFor();
    expect((await page.locator('.modal button:has-text("Find on GameBanana")').count()) === 0, "there is no page to look for");
    await page.click('.installed-head button:has-text("Change sounds")');
    await page.locator('.snd-groups button.active:has-text("Weapon")').waitFor();
    await page.locator('.pics-save:has-text("3 of your own, 1 silent")').waitFor();
    expect(await page.locator('.pics-save button[type="submit"]').isDisabled(), "nothing was changed yet");
    await heard();
    await page.click('.snd-details button[aria-label="Play the mod\'s 2"]');
    await page.waitForFunction(() => window.__dcmmPreview.heardSounds.includes("mod sounds/weapons/haze/fire_02.vsnd_c"));
    await page.click('.snd-details button:has-text("The game\'s own")');
    await page.locator('.pics-save:has-text("1 silent")').waitFor();
    expect((await soundRow("Fire").locator(".badge").count()) === 0, "the game's is back");
    // That can be taken back, and is done again.
    await page.click('.snd-details button:has-text("As it was")');
    await soundRow("Fire").locator('.badge:has-text("Yours")').waitFor();
    await page.click('.snd-details button:has-text("The game\'s own")');
    // Louder than a sound can be: it is held down, not cut off.
    await soundRow("Reload start").locator(".snd-row").click();
    await page.setInputFiles('input[aria-label="Sound files"]', tone("loud.wav", { loud: 0.8 }));
    await page.getByLabel("As loud as the game's own").uncheck();
    await page.getByLabel("Volume of this sound").fill("6");
    await page.locator('.snd-gain output:has-text("+6 dB")').waitFor();
    await page.click('.pics-save button:has-text("Save the sounds")');
    await page.locator('.toast:has-text("Bang and pop\\" has its new sounds")').waitFor();
    const asked = (await soundRequests()).at(-1);
    expect(asked.replace?.startsWith("local-sounds") && asked.drop.length === 3 && asked.drop.every((f) => f.includes("fire_0")) && asked.cover === undefined, JSON.stringify(asked));
    expect(asked.sounds.length === 1 && asked.sounds[0].files.join() === "sounds/weapons/haze/reload_01.vsnd_c" && asked.sounds[0].own.peak > 28500 && asked.sounds[0].own.peak <= 29197, JSON.stringify(asked.sounds));
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
  });
  await check("hero sounds: found by what is said, silenced together; a file that is none; a question before they are lost", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero sounds")');
    await page.locator('.modal .chip:has-text("Haze")').click();
    await page.click('.snd-groups button:has-text("Voice lines")');
    expect((await page.locator(".snd-list li").count()) === 121, "not all 300 are drawn at once");
    await page.click('.snd-more button:has-text("Show more (180 left)")');
    await page.waitForFunction(() => document.querySelectorAll(".snd-list li").length === 300);
    await page.getByLabel("Search the sounds").fill("sweet DREAMS");
    await page.waitForFunction(() => document.querySelectorAll(".snd-list li").length === 75);
    expect(await page.locator('.snd-groups button:has-text("Weapon")').isDisabled(), "nothing in the others");
    await page.click('.snd-middle button:has-text("Silence all")');
    await page.locator('.pics-save:has-text("75 silent")').waitFor();
    await page.click('.snd-middle button:has-text("Let them be heard")');
    await page.locator('.pics-save:has-text("Nothing is chosen yet.")').waitFor();
    await page.getByLabel("Search the sounds").fill("nothing like it");
    await page.locator("text=Nothing of Haze is called that.").waitFor();
    await page.getByLabel("Search the sounds").fill("");
    await page.setInputFiles('input[aria-label="Sound files"]', { name: "notes.txt", mimeType: "text/plain", buffer: Buffer.from("no sound") });
    await page.locator('.toast:has-text("notes.txt could not be read as a sound.")').waitFor();
    await page.click('.snd-details button:has-text("Silence")');
    await page.keyboard.press("Escape");
    await page.locator('.modal h2:has-text("Close without saving?")').waitFor();
    await page.locator('.modal:has(h2:has-text("Close without saving?")) button.btn-danger').click();
    await page.locator(".snd").waitFor({ state: "detached" });
  });
  await check("hero sounds: loudness as ITU-R BS.1770 has it, and nothing gets louder than it can be", async () => {
    const found = await page.evaluate(async () => {
      const { loudness, louder } = await window.__dcmmPreview.soundTools();
      const tone = (hertz, loud, seconds) => Float32Array.from({ length: 44100 * seconds }, (_, i) => Math.sin((i * hertz * 2 * Math.PI) / 44100) * loud);
      // Quiet with a loud moment in the middle.
      const burst = tone(300, 0.1, 1).map((v, i) => (Math.abs(i - 22050) < 2000 ? v * 9 : v));
      const up = louder([burst, tone(200, 0.05, 1)], 4);
      const most = (from, to, c = 0) => up[c].slice(from, to).reduce((m, v) => Math.max(m, Math.abs(v)), 0);
      return { full: loudness([tone(997, 1, 2)]), low: loudness([tone(30, 1, 2)]), short: loudness([tone(997, 1, 0.05)]), silent: loudness([new Float32Array(9000)]), middle: most(0, 44100), before: most(0, 15000), other: most(21000, 23000, 1), same: louder([burst], 1)[0] === burst };
    });
    // A full tone of 997 Hz is -3.01 LKFS, which counts 0.691 less than this.
    expect(Math.abs(found.full + 2.32) < 0.03, `997 Hz: ${found.full}`);
    expect(found.low < found.full - 3, `low tones count less: ${found.low}`);
    expect(Math.abs(found.short - (found.full - 6)) < 0.5, `a quarter of the time is 6 dB less: ${found.short}`);
    expect(found.silent === null || found.silent === -Infinity, `silence: ${found.silent}`);
    expect(found.middle > 0.85 && found.middle <= 0.8911 && Math.abs(found.before - 0.4) < 0.001, `held down only where it is too loud: ${JSON.stringify(found)}`);
    expect(found.other > 0.03 && found.other < 0.06 && found.same, `both channels alike: ${JSON.stringify(found)}`);
  });
  await page.context().close();
  page = await openApp(browser, "?nosounds", problems);
  await check("hero sounds: when the game has none, the window says so", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero sounds")');
    await page.locator('.modal .chip:has-text("Haze")').click();
    await page.locator('.modal .notice:has-text("The sounds of Haze could not be found: no sounds of haze were found in the game")').waitFor();
    await page.keyboard.press("Escape");
  });
  await page.context().close();
  // ---- colors of a hero's effects --------------------------------------------------------
  page = await openApp(browser, "", problems);
  const effectRequests = () => page.evaluate(() => window.__dcmmPreview.effectRequests);
  /** The effects of the group that is open: name, and what its colors become. */
  const fxRows = async () => (await page.locator(".fx-list li").evaluateAll((rows) => rows.map((r) => `${r.firstElementChild.textContent.trim()} | ${[...r.querySelectorAll(".fx-strip")].map((s) => s.title).join(" / ")}`))).join("\n");
  /** The colors in the picture of all effects: red, green and blue of its left and its right half. */
  const impression = () =>
    page.evaluate(() => {
      const canvas = document.querySelector(".fx-impression canvas");
      const pen = canvas.getContext("2d");
      return [0, canvas.width / 2].map((left) => {
        const { data } = pen.getImageData(left, 0, canvas.width / 2, canvas.height);
        const sum = [0, 0, 0];
        for (let i = 0; i < data.length; i += 4) for (let c = 0; c < 3; c++) sum[c] += data[i + c];
        return sum;
      });
    });
  await check("effects: all abilities in one color, one of them in another, saved as a mod", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero effects")');
    await page.locator('.modal .chip:has-text("Haze")').click();
    await page.locator('.modal h2:has-text("Colors of Haze\'s abilities")').waitFor();
    await page.locator(".fx-list li").first().waitFor();
    const groups = async () => (await page.locator(".snd-groups button").evaluateAll((all) => all.map((b) => b.innerText.replace(/\s+/g, " ") + (b.querySelector(".snd-changed") ? "*" : "")))).join(", ");
    expect((await groups()) === "All of them 7, Sleep Dagger 3, Smoke Bomb 2, Weapon 1, Other 1", await groups());
    const save = page.locator('.modal button[type="submit"]');
    expect(await save.isDisabled(), "nothing to save yet");
    expect((await fxRows()).startsWith("Sleep Dagger: Impact flash | #f9ae75, #c36920, #9c3f10\nSleep Dagger: Trail | #f77e3d, #613216, #000000\n"), await fxRows());
    const before = await impression();
    expect(Math.abs(before[0][0] / before[1][0] - 1) < 0.02, "both sides are the same");
    // Everything green: grays stay, and so does the black an effect goes out with.
    await page.click('button[aria-label="Everything in #2f9a63"]');
    const rows = await fxRows();
    const became = rows.split("\n").flatMap((r) => [...r.matchAll(/becomes ([#0-9a-f, ]+)/g)].flatMap((m) => m[1].split(", ")));
    expect(became.length === 12 && became.every((hex) => { const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)); return g >= r - 3 && g >= b - 3; }), rows);
    expect(/Trail \| .* becomes .*, #000000$/m.test(rows), "black stays black");
    const after = await impression();
    expect(after[1][1] > after[1][0] * 1.1 && after[0][0] === before[0][0], `the right side is green now: ${after}`);
    expect((await groups()).startsWith("All of them 7*, Sleep Dagger 3,"), await groups());
    // One ability gets its own.
    await page.click('.snd-groups button:has-text("Smoke Bomb")');
    await page.locator("text=Colored like all of them.").waitFor();
    await page.click('button:has-text("Give it colors of its own")');
    await page.click('.modal button:has-text("All colors as they were")');
    expect(!(await fxRows()).includes("becomes"), "as the game has it");
    await page.click('.colors button[aria-label^="Change #2d6fd7"], .colors button[aria-label^="Change #3"]');
    await page.click('.color-change-more button[aria-label="Make it #c8323c"]');
    await page.getByLabel("Light up what the open color touches").check();
    expect((await page.locator(".fx-strip.away").count()) === 1, "the white one is not touched");
    expect((await groups()) === "All of them 7*, Sleep Dagger 3, Smoke Bomb 2*, Weapon 1, Other 1", await groups());
    await page.click('.snd-groups button:has-text("All of them")');
    await page.locator("text=1 ability with colors of its own is left alone.").waitFor();
    await page.fill('input[aria-label="Name of the mod"]', "Green Haze");
    await save.click();
    await page.locator("text=Painting 3 of 7").waitFor();
    await page.locator('.toast:has-text("Green Haze\\" was made and is switched on")').waitFor();
    const [asked] = await effectRequests();
    expect(asked.hero === "Haze" && Object.keys(asked.colors).sort().join() === "ability2,all" && asked.colors.all.all.one === true && asked.colors.all.changes.length === 0 && asked.colors.ability2.changes[0].to === "#c8323c" && asked.replace === null, JSON.stringify({ ...asked, cover: null }));
    expect(asked.cover.startsWith("data:image/jpeg;base64,"), "with a picture of it");
  });
  await check("effects: a mod made here is changed again, and a question comes before colors are lost", async () => {
    await page.click('.toast:has-text("Green Haze") button:has-text("Open")');
    await page.locator("text=Made with DCMM: the abilities of Haze in other colors").waitFor();
    await page.click('.installed-head button:has-text("Change colors")');
    await page.locator(".fx-list li").first().waitFor();
    const save = page.locator('.modal button[type="submit"]');
    expect((await save.innerText()) === "Save the colors" && (await save.isDisabled()), "nothing new to save");
    await page.click('.snd-groups button:has-text("Smoke Bomb")');
    expect((await changed()).endsWith("becomes #c8323c"), "its own colors are there again");
    await page.click('button:has-text("Color it like all of them")');
    await page.locator("text=Colored like all of them.").waitFor();
    await page.keyboard.press("Escape");
    await page.locator('.modal h2:has-text("Close without saving?")').waitFor();
    await page.click('.modal:has(h2:has-text("Close without saving?")) button:has-text("Cancel")');
    await save.click();
    await page.locator('.toast:has-text("Green Haze\\" has its new colors")').waitFor();
    const again = (await effectRequests()).at(-1);
    expect(Object.keys(again.colors).join() === "all" && again.replace !== null, JSON.stringify({ ...again, cover: null }));
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
    expect((await page.locator('.skin-options:has-text("Green Haze"), .hero-card:has-text("Haze"):has-text("other mod")').count()) > 0, "it is listed with the hero's other mods");
  });
  await check("colors: a whole skin in one color", async () => {
    await openMod("Noir Detective Haze");
    await page.click('.installed-head button:has-text("Change look")');
    await shown(0, "mod", 0);
    await page.locator('.colors .field:has-text("Main colors") .swatch').first().waitFor();
    await page.click('button[aria-label="Everything in #2f7bd0"]');
    const blue = await colors();
    expect(blue.main === "blue" && blue.gray > 0.01, `the body is blue, the gun stays gray: ${JSON.stringify(blue)}`);
    expect(await page.getByLabel("One hue for all of them").isChecked(), "and the sliders say how");
    await page.getByLabel("One hue for all of them").uncheck();
    expect((await page.getByLabel("Hue", { exact: true }).inputValue()) === "0", "back to turning each");
    await page.click('button:has-text("All colors as they were")');
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
  });
  await page.context().close();
  const effectsLogged = [];
  page = await openApp(browser, "?noeffects", effectsLogged);
  await check("effects: a hero without effects of its own says so", async () => {
    await nav(page, "Hero Skins");
    await page.click('.page-head button:has-text("Hero effects")');
    await page.locator('.modal .chip:has-text("Haze")').click();
    await page.locator("text=The effects of Haze could not be found: the game has no effects that belong to this hero alone").waitFor();
    expect(await page.locator('.modal button[type="submit"]').isDisabled(), "there is nothing to save");
  });
  await page.context().close();
  problems.push(...effectsLogged.filter((line) => !line.includes("no effects that belong")));

  // ---- windows over windows ------------------------------------------------------------
  page = await openApp(browser, "", problems);
  await check("windows: only the one on top can be reached, with the keyboard too, and each gives the focus back", async () => {
    const reachable = () => page.evaluate(() => [...document.querySelectorAll('[role="dialog"]')].filter((d) => !d.closest("[inert]")).map((d) => d.querySelector("h2")?.textContent).join("|"));
    const inert = () => page.evaluate(() => document.querySelectorAll("[inert]").length);
    /** Where the focus goes when Tab is pressed again and again. */
    const walk = async (times) => {
      const places = new Set();
      for (let i = 0; i < times; i++) {
        await page.keyboard.press("Tab");
        places.add(
          await page.evaluate(() => {
            const at = document.activeElement;
            if (!at || at === document.body || at === document.documentElement) return "none";
            return at.closest(".titlebar") ? "title bar" : (at.closest('[role="dialog"]')?.querySelector("h2")?.textContent ?? `page: ${at.outerHTML.slice(0, 80)}`);
          }),
        );
      }
      return [...places].filter((place) => place !== "none" && place !== "title bar").join("|");
    };
    expect((await inert()) === 0, "nothing is out of reach without a window");
    await openMod("Midnight Haze");
    expect((await reachable()) === "Midnight Haze", `one window: ${await reachable()}`);
    expect(await page.locator("main.page").evaluate((main) => !!main.closest("[inert]")), "the page under it is out of reach");
    expect(await page.locator(".titlebar").evaluate((bar) => !bar.closest("[inert]")), "the title bar is not");
    await page.click('.modal button:has-text("3D preview")');
    await shown(0, "mod", 0);
    expect((await reachable()) === "Midnight Haze in 3D", `the one on top: ${await reachable()}`);
    const walked = await walk(45);
    expect(walked === "Midnight Haze in 3D", `Tab stays in it: ${walked}`);
    await page.keyboard.press("Escape");
    await page.locator(".preview3d").waitFor({ state: "detached" });
    expect((await reachable()) === "Midnight Haze", "the one under it is back");
    expect((await page.evaluate(() => document.activeElement?.textContent)) === "3D preview", "with the focus where it was");
    // A question over it, and "no": the window is in reach again.
    await page.locator('.modal-foot button:has-text("Remove")').click();
    await page.locator('[role="dialog"]:not([inert] *) button:has-text("Cancel")').click();
    expect((await reachable()) === "Midnight Haze", `after the question: ${await reachable()}`);
    await page.keyboard.press("Escape");
    await page.locator('[role="dialog"]').waitFor({ state: "detached" });
    expect((await inert()) === 0, "and everything after the last one");
  });
  await page.context().close();
  // ---- opening a map -----------------------------------------------------------------
  page = await openApp(browser, "?mapmod", problems);
  const openMapMod = async () => {
    await nav(page, "Mods Library");
    await page.locator('.mod-row:has-text("Rooftop Arena") .row-title, .mod-row:has-text("Rooftop Arena") .truncate, .mod-card:has-text("Rooftop Arena") .mod-name').first().click();
    await page.locator('.modal .play-map').waitFor();
  };
  await check("maps: a map mod's page opens its map, and the launch window has what friends need to join", async () => {
    await openMapMod();
    const box = page.locator(".play-map");
    expect((await box.locator("strong").innerText()) === "rooftop_arena" && (await box.locator("code").innerText()) === "map rooftop_arena", "the map is named, and the command for an open game");
    await box.locator('button:has-text("Launch map")').click();
    const dialog = page.locator(".modal:has(.launch-steps)");
    await dialog.locator('h2:has-text("Opening rooftop_arena")').waitFor();
    // Nobody asks about map mods when a map is what was asked for.
    await dialog.locator('[data-step="map"][data-state="active"]').waitFor({ timeout: 15_000 });
    await dialog.locator("text=If Deadlock shows its menu instead of the map").waitFor();
    await dialog.locator('h2:has-text("rooftop_arena is open")').waitFor({ timeout: 15_000 });
    expect((await dialog.locator(".invite-friends code").innerText()) === "connect [A:1:3695290372:49365]", "the command friends type");
    await dialog.locator('.invite-friends button:has-text("Copy invitation")').click();
    await page.locator('.toast:has-text("Invitation copied")').waitFor();
    const text = await page.evaluate(() => navigator.clipboard.readText().catch(() => null));
    if (text !== null) expect(text.includes("rooftop_arena") && text.includes("connect [A:1:3695290372:49365]") && /https:\/\/gamebanana\.com\//.test(text), `the invitation: ${text}`);
    // It stays until it is closed: there is something to copy.
    await page.waitForTimeout(3000);
    await dialog.locator('button:has-text("Close")').click();
    await dialog.waitFor({ state: "detached" });
    expect((await page.evaluate(() => window.__dcmmPreview.launchedMaps)).join() === "rooftop_arena", "the game was asked to open the map");
    expect(await page.locator('.play-map button:has-text("Launch map")').isDisabled(), "not while Deadlock runs");
  });
  await page.context().close();
  page = await openApp(browser, "?mapmod&maptwo&mapquiet", problems);
  await check("maps: one of several maps; a mod that is off is switched on; without an address the launch still ends well", async () => {
    await openMapMod();
    await page.click('.modal .toggle[aria-label="Disable mod"]');
    await page.locator('.play-map button:has-text("Enable and launch map")').waitFor();
    await page.selectOption('select[aria-label="Map"]', "rooftop_night");
    await page.click('.play-map button:has-text("Enable and launch map")');
    const dialog = page.locator(".modal:has(.launch-steps)");
    await dialog.locator('[data-step="map"][data-state="active"]').waitFor({ timeout: 15_000 });
    expect((await page.locator('.toggle[aria-label="Disable mod"]').count()) === 1, "the mod is on");
    await dialog.locator("text=DCMM found no address to invite friends with").waitFor({ timeout: 15_000 });
    expect((await dialog.locator(".console-command code").innerText()) === "map rooftop_night" && (await dialog.locator(".invite-friends").count()) === 0, "the command stays, there is nothing to invite with");
    expect((await page.evaluate(() => window.__dcmmPreview.launchedMaps)).join() === "rooftop_night", "the chosen map");
  });
  await page.context().close();
  page = await openApp(browser, "?mapmod&mapunnamed&mapquiet", problems);
  await check("maps: a name can be typed when no map is found, but only one the console takes; Cancel ends the search for the address", async () => {
    await openMapMod();
    const button = page.locator('.play-map button:has-text("Launch map")');
    expect(await button.isDisabled(), "no name yet");
    await page.fill('.play-map input', "street test; quit");
    await page.locator("text=Use letters, numbers, - and _ only.").waitFor();
    expect(await button.isDisabled(), "that is no name");
    await page.fill('.play-map input', "street_test");
    await button.click();
    const dialog = page.locator(".modal:has(.launch-steps)");
    await dialog.locator('[data-step="map"][data-state="active"]').waitFor({ timeout: 15_000 });
    await dialog.locator('button:has-text("Cancel")').click();
    await dialog.locator("text=DCMM stopped looking for the map's address").waitFor();
    // An ordinary launch has no step for a map.
    await dialog.locator('button:has-text("Close")').click();
    await page.evaluate(() => window.__dcmmPreview.closeGame());
    await page.keyboard.press("Escape");
    await page.locator('.titlebar button:has-text("Launch without mods")').click({ timeout: 15_000 });
    await dialog.waitFor();
    expect((await dialog.locator('[data-step="map"]').count()) === 0, "no map this time");
  });
  await page.context().close();

  // ---- the launch dialog -----------------------------------------------------------
  page = await openApp(browser, "", problems);
  const stepState = (id) => page.locator(`.launch-step[data-step="${id}"]`).getAttribute("data-state");

  await check("launch: the dialog shows each step, then that Deadlock is running, and closes by itself", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Starting Deadlock with mods")');
    const steps = await page.locator(".launch-step").evaluateAll((items) => items.map((i) => i.getAttribute("data-step")));
    expect(steps.join(",") === "check,gameinfo,apply,steam,wait", `the steps are ${steps.join(",")}`);
    expect(await page.locator('.titlebar button:has-text("Launch without mods")').isDisabled(), "the other launch waits");
    await page.waitForSelector('.launch-step[data-step="apply"][data-state="done"]');
    const detail = await page.locator('.launch-step[data-step="apply"] .launch-detail').innerText();
    expect(/mod files? in place/.test(detail), `the apply step says "${detail}"`);
    await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
    expect((await stepState("steam")) === "done", "Steam was asked before the wait");
    await page.waitForSelector('.modal h2:has-text("Deadlock is running")', { timeout: 10_000 });
    expect((await stepState("wait")) === "done", "the wait ended");
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 8000 });
    // While the game runs, Stop game takes the launch buttons' place.
    await page.waitForSelector('.titlebar button:has-text("Stop game")');
    expect((await page.locator('.titlebar button:has-text("Launch without mods"), .titlebar button:has-text("Launch modded")').count()) === 0, "no launch buttons while the game runs");
  });
  await page.context().close();

  // The game was started outside DCMM and the interface has not seen it yet.
  page = await openApp(browser, "?gamerunning&nowatch", problems);
  await check("launch: with Deadlock already running nothing is changed and the dialog says so", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Deadlock is already running")');
    expect((await stepState("check")) === "failed", "the first step is the one that stopped the launch");
    for (const id of ["gameinfo", "apply", "steam", "wait"]) expect((await stepState(id)) === "pending", `${id} was not done`);
    await page.waitForSelector('.modal .notice:has-text("nothing was changed")');
    await page.click('.modal-foot button:has-text("Close")');
    await page.waitForSelector(".launch-steps", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "", problems);
  await check("launch: hiding the dialog keeps the launch going; its button shows it again", async () => {
    await page.click('.titlebar button:has-text("Launch without mods")');
    await page.waitForSelector('.modal h2:has-text("Starting Deadlock without mods")');
    const steps = await page.locator(".launch-step").evaluateAll((items) => items.map((i) => i.getAttribute("data-step")));
    expect(steps.join(",") === "check,gameinfo,steam,wait", `without mods the steps are ${steps.join(",")}`);
    await page.click('.modal-foot button:has-text("Hide")');
    await page.waitForSelector(".launch-steps", { state: "detached" });
    // Still going: the button brings the dialog back.
    await page.click('.titlebar button:has-text("Launch without mods")');
    await page.waitForSelector(".launch-steps");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".launch-steps", { state: "detached" });
    // Hidden, the outcome arrives as a message.
    await page.waitForSelector('.toast:has-text("Deadlock is running.")', { timeout: 10_000 });
    await page.waitForFunction(() => document.querySelector(".statusbar")?.textContent?.includes("Mods off"));
  });
  await page.context().close();

  {
    // A failing launch writes an error to the log; that one line is expected.
    const logged = [];
    page = await openApp(browser, "?launchfails", logged);
    await check("launch: a failing step is marked with its reason and nothing after it is done", async () => {
      await page.click('.titlebar button:has-text("Launch modded")');
      await page.waitForSelector('.modal h2:has-text("Deadlock was not started")');
      expect((await stepState("check")) === "done", "the check passed");
      expect((await stepState("gameinfo")) === "failed", "the gameinfo step failed");
      for (const id of ["apply", "steam", "wait"]) expect((await stepState(id)) === "pending", `${id} was not done`);
      const reason = await page.locator('.launch-step[data-step="gameinfo"] .launch-detail').innerText();
      expect(reason.includes("could not be written"), `the step says "${reason}"`);
      expect((await page.locator('.modal .notice:has-text("could not be written")').count()) === 0, "the reason is not said twice");
      await page.waitForSelector('.modal .notice:has-text("The launch stopped at the step marked above.")');
      await page.click('.modal-foot button:has-text("Close")');
      await page.waitForSelector(".launch-steps", { state: "detached" });
      expect(!(await page.locator('.titlebar button:has-text("Launch modded")').isDisabled()), "the launch can be tried again");
    });
    const unexpected = logged.filter((line) => !(line.startsWith("[console]") && line.includes("launch with mods: gameinfo.gi could not be written")));
    expect(logged.length - unexpected.length === 1, `the failed launch should be logged once, got ${logged.length - unexpected.length}`);
    problems.push(...unexpected);
    await page.context().close();
  }

  page = await openApp(browser, "?launchpause", problems);
  await check("launch: Cancel stops the launch before Steam is asked", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.launch-step[data-step="check"][data-state="done"]');
    await page.click('.modal-foot button:has-text("Cancel")');
    await page.waitForSelector('.modal h2:has-text("Launch cancelled")');
    await page.waitForSelector('.modal .notice:has-text("Steam was not asked to start Deadlock")');
    expect((await stepState("steam")) === "pending", "Steam was never asked");
    expect((await stepState("wait")) === "pending", "nothing is waited for");
    expect((await page.locator('.launch-step[data-state="failed"] .launch-detail:has-text("cancelled")').count()) === 1, "the step where it stopped says cancelled");
    await page.click('.modal-foot button:has-text("Close")');
    await page.waitForSelector(".launch-steps", { state: "detached" });
    expect(!(await page.locator('.titlebar button:has-text("Launch modded")').isDisabled()), "a new launch is possible");
  });
  await page.context().close();

  page = await openApp(browser, "?launchslow", problems);
  await check("launch: Cancel while waiting for the game only stops the waiting, and says so", async () => {
    await page.click('.titlebar button:has-text("Launch without mods")');
    await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
    await page.click('.modal-foot button:has-text("Cancel")');
    await page.waitForSelector('.modal h2:has-text("Launch cancelled")');
    await page.waitForSelector('.modal .notice:has-text("Steam already has the request, so Deadlock may still open")');
    expect((await stepState("steam")) === "done", "Steam had been asked");
    await page.click('.modal-foot button:has-text("Close")');
    await page.waitForSelector(".launch-steps", { state: "detached" });
    // The cancelled wait does not come back as "still waiting" later.
    await page.waitForTimeout(4500);
    expect((await page.locator(".launch-steps").count()) === 0 && (await page.locator('.toast:has-text("has not opened")').count()) === 0, "the old wait stays cancelled");
  });

  await check("launch: when Deadlock does not show up the dialog says so and goes on waiting, and much later it stops", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
    await page.waitForSelector('.modal h2:has-text("Still waiting for Deadlock")', { timeout: 12_000 });
    await page.waitForSelector('.modal .notice:has-text("have a look at the Steam window. DCMM goes on waiting.")');
    expect((await stepState("steam")) === "done", "Steam was asked");
    expect((await stepState("wait")) === "active", "it still looks for the game");
    expect((await page.locator('.modal-foot button:has-text("Cancel")').count()) === 1, "the waiting can be stopped");
    await page.waitForSelector('.modal .notice:has-text("DCMM has stopped watching, but the game can still open")', { timeout: 12_000 });
    expect((await stepState("wait")) === "failed", "the wait is marked as not finished");
    await page.click('.modal-foot button:has-text("Close")');
    await page.waitForSelector(".launch-steps", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?steamsteps", problems);
  await check("launch: the window says what Steam is doing, asks to look for Windows' question, and closes by itself when the game opens late", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    const detail = (text) => page.locator('.launch-step[data-step="wait"][data-state="active"] .launch-detail').filter({ hasText: text }).waitFor();
    await detail("Steam is checking the game");
    await detail("Steam is installing an update of the game");
    await detail("Steam is installing what Deadlock needs");
    await page.waitForSelector('.modal .notice:has-text("Windows may be asking whether Steam may make changes to this PC")');
    await page.waitForSelector('.modal h2:has-text("Still waiting for Deadlock")');
    // Later than DCMM used to wait.
    await page.waitForSelector('.modal h2:has-text("Deadlock is running")', { timeout: 9000 });
    expect((await stepState("wait")) === "done", "the game is there");
    expect((await page.locator(".launch-step .launch-detail:has-text(\"Steam is\")").count()) === 0, "what Steam did is no longer said");
    expect((await page.locator(".modal .notice").count()) === 1, "only that it runs");
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 6000 });
  });
  await page.context().close();

  page = await openApp(browser, "?steamsteps", problems);
  await check("launch: with the window hidden, Windows' question comes as a message", async () => {
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.launch-step[data-step="wait"][data-state="active"]');
    await page.click('.modal-foot button:has-text("Hide")');
    await page.waitForSelector('.toast:has-text("Windows may be asking whether Steam may make changes to this PC")', { timeout: 9000 });
  });
  await page.context().close();

  // ---- while Deadlock runs: Stop game, and changes wait for it to close ---------------
  page = await openApp(browser, "?gamerunning", problems);
  await check("stop game: while Deadlock runs, Launch modded turns into Stop game, which asks first; the launch buttons come back after", async () => {
    const stop = page.locator('.titlebar button:has-text("Stop game")');
    await stop.waitFor();
    expect((await page.locator('.titlebar button:has-text("Launch without mods")').count()) === 0, "nothing to launch while the game runs");
    await stop.click();
    const ask = page.locator('.modal:has-text("Close Deadlock?")');
    await ask.waitFor();
    expect((await ask.innerText()).includes("A match in progress is left"), await ask.innerText());
    await page.keyboard.press("Escape");
    await ask.waitFor({ state: "detached" });
    await page.waitForTimeout(900);
    expect((await stop.count()) === 1, "Esc keeps the game running");
    await stop.click();
    await ask.waitFor();
    await ask.locator('button:has-text("Stop game")').click();
    await page.waitForSelector('.toast:has-text("Deadlock was closed.")');
    await page.waitForSelector('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.titlebar button:has-text("Launch without mods")');
  });
  await page.context().close();

  page = await openApp(browser, "?gamerunning", problems);
  await check("waiting: while Deadlock runs a change is saved and waits; Apply asks first; closing the game applies it; with the setting off it applies at once", async () => {
    await page.waitForSelector('.titlebar button:has-text("Stop game")');
    await toLibraryList(page);
    const toggleOf = (name) => page.locator(".mod-row").filter({ hasText: name }).locator(".toggle");
    await toggleOf("Minimal Health Bars").click();
    await page.waitForSelector('.toast:has-text("Deadlock is running: your changes are saved and go into the game when you close it.")');
    const apply = page.locator('.titlebar button:has-text("Apply 1 change")');
    await apply.waitFor();
    expect((await apply.getAttribute("title")).includes("Waiting for Deadlock to close"), await apply.getAttribute("title"));
    await apply.click();
    const ask = page.locator('.modal:has-text("Deadlock is running")');
    await ask.waitFor();
    await ask.locator('button:has-text("Cancel")').click();
    await ask.waitFor({ state: "detached" });
    expect((await apply.count()) === 1, "Cancel leaves the change waiting");
    // The game closes: the change goes in by itself.
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector('.toast:has-text("Deadlock is closed: your changes are in the game now.")');
    await apply.waitFor({ state: "detached" });

    // Running again: Apply anyway goes ahead at once.
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(true));
    await page.waitForSelector('.titlebar button:has-text("Stop game")');
    await toggleOf("Minimal Health Bars").click();
    await apply.waitFor();
    await apply.click();
    await ask.waitFor();
    await ask.locator('button:has-text("Apply anyway")').click();
    await page.waitForSelector('.toast:has-text("Mods applied to the game folder")');
    await apply.waitFor({ state: "detached" });

    // With the setting off, a change goes in at once as before.
    await settingsSection(page, "Mods");
    const wait = page.locator('.toggle[aria-label="Wait for Deadlock to close before changing its files"]');
    expect((await wait.getAttribute("aria-checked")) === "true", "waiting is on by default");
    await wait.click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Wait for Deadlock to close before changing its files"]')?.getAttribute("aria-checked") === "false");
    await toLibraryList(page);
    await toggleOf("Minimal Health Bars").click();
    await page.waitForTimeout(600);
    expect((await page.locator('.titlebar button:has-text("Apply")').count()) === 0, "nothing waits with the setting off");
  });
  await page.context().close();

  // ---- mods that change the same list -------------------------------------------------
  page = await openApp(browser, "?sharedlists", problems);
  await check("shared lists: two mods with the same list of the game: only one counts, until their changes are put together", async () => {
    await toLibraryList(page);
    const before = await page.locator('.statusbar button:has-text("conflict")').innerText();
    await openMod("Brass Automaton Abrams");
    const row = page.locator('.conflict-list li:has-text("Neon Infernus")');
    const said = await row.innerText();
    expect(/Wins over|Overridden by/.test(said) && said.includes("list of heroes") && said.includes("only one counts"), `the page says: ${said}`);
    await row.locator('button:has-text("Put them together")').click();
    await row.locator('.badge:has-text("Together with")').waitFor();
    const now = await row.innerText();
    expect(now.includes("DCMM puts their changes together") && !now.includes("shared file") && (await row.locator("button").count()) === 0, `the page says: ${now}`);
    expect((await page.locator('.modal p:has-text("the mod higher up counts")').count()) === 1, "it says whose value counts");
    await page.keyboard.press("Escape");
    await page.locator(".installed-head").waitFor({ state: "detached" });
    // One conflict less, and none of these two left in the filter.
    const left = await page.locator('.statusbar button:has-text("conflict")').innerText().catch(() => "0 conflicts");
    expect(parseInt(left, 10) === parseInt(before, 10) - 1, `${before} -> ${left}`);
    // It is a setting, and can be turned off again.
    await settingsSection(page, "Mods");
    const toggle = page.locator('.toggle[aria-label="Put changes to the same list together"]');
    expect((await toggle.getAttribute("aria-checked")) === "true", "the setting is on");
    await toggle.click();
    await toLibraryList(page);
    await page.waitForFunction((text) => [...document.querySelectorAll(".statusbar button")].some((b) => b.innerText.trim() === text), before.trim());
  });
  await page.context().close();

  // ---- pictures of skins that have none --------------------------------------------------
  page = await openApp(browser, "?covers&moving", problems);
  await check("covers: skins without a picture get one of their model, for the variant that is in use", async () => {
    await toLibraryList(page);
    const picture = (name) => page.locator(".mod-row").filter({ hasText: name }).locator(".thumb img");
    await picture("My Old Haze Skin").waitFor();
    await picture("Seven in Red or Green").waitFor();
    const red = await picture("Seven in Red or Green").getAttribute("src");
    expect(red.startsWith("data:image/jpeg;base64,") && red.length > 4000, `a picture: ${red.slice(0, 60)}`);
    // The mock's skins are red with the first file, and green with the second.
    const middle = (src) =>
      page.evaluate(async (src) => {
        const image = new Image();
        image.src = src;
        await image.decode();
        const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
        const pen = canvas.getContext("2d");
        pen.drawImage(image, 0, 0);
        let sum = [0, 0, 0];
        const { data } = pen.getImageData(0, 0, image.width, image.height);
        for (let i = 0; i < data.length; i += 4) if (Math.max(data[i], data[i + 1], data[i + 2]) - Math.min(data[i], data[i + 1], data[i + 2]) > 60) sum = sum.map((v, c) => v + data[i + c]);
        return { size: [image.width, image.height], most: sum.indexOf(Math.max(...sum)) };
      }, src);
    expect(JSON.stringify(await middle(red)) === '{"size":[512,288],"most":0}', `red: ${JSON.stringify(await middle(red))}`);
    await page.waitForFunction(() => localStorage.getItem("dcmm.covers.failed")?.includes(":"));
    expect(JSON.stringify(await page.evaluate(() => window.__dcmmPreview.covers())) === '{"My Old Haze Skin":1,"Seven in Red or Green":1}', "and the others have none");
    expect((await page.locator(".mod-row").filter({ hasText: "Empty Props" }).locator(".thumb-empty").count()) === 1, "nothing to see in the props");

    // The other variant gets a picture of its own; going back takes the first one.
    await page.locator(".mod-row").filter({ hasText: "Seven in Red or Green" }).locator(".row-open").click();
    const use = (name) => page.locator('.modal .toggle[aria-label*="' + name + '"]');
    await use("green").click();
    await use("red").click();
    await page.waitForFunction(() => window.__dcmmPreview.covers()["Seven in Red or Green"] >= 2);
    await page.locator('.installed-head .thumb img').waitFor();
    const green = await page.locator(".installed-head .thumb img").getAttribute("src");
    expect(green !== red && (await middle(green)).most === 1, `green: ${JSON.stringify(await middle(green))}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await check("covers: the setting switches that off", async () => {
    await settingsSection(page, "Mods");
    const toggle = page.locator('.toggle[aria-label="Make pictures of skins that have none"]');
    expect((await toggle.getAttribute("aria-checked")) === "true", "on to begin with");
    await toggle.click();
    await page.waitForFunction(() => window.__dcmmPreview.settings().makeCovers === false);
    // A skin that is added now stays without one, until the setting is on again.
    const made = () => page.evaluate(() => window.__dcmmPreview.covers()["Untouched"] ?? 0);
    await page.evaluate(() => window.__dcmmPreview.bareSkin("Untouched"));
    await page.waitForTimeout(600);
    expect((await made()) === 0, "none is made while it is off");
    await toggle.click();
    await page.waitForFunction(() => window.__dcmmPreview.covers()["Untouched"] === 1, null, { timeout: 30000 });
  });
  await page.context().close();
  page = await openApp(browser, "?covers&gamerunning", problems);
  await check("covers: nothing is drawn while Deadlock runs", async () => {
    await page.waitForTimeout(700);
    expect(JSON.stringify(await page.evaluate(() => window.__dcmmPreview.covers())) === "{}", "none was made");
    await page.evaluate(() => window.__dcmmPreview.closeGame());
    await page.waitForFunction(() => Object.keys(window.__dcmmPreview.covers()).length === 2, null, { timeout: 30000 });
  });
  await page.context().close();

  // ---- fonts of a mod ------------------------------------------------------------------
  page = await openApp(browser, "?fonts", problems);
  await check("fonts: a mod's page shows its fonts, what became of them, and a switch for them", async () => {
    await toLibraryList(page);
    const open = async (name) => {
      await page.locator(".mod-row").filter({ hasText: name }).locator(".row-open").click();
      await page.waitForSelector(".mod-fonts");
    };
    await open("Gothic HUD");
    const rows = page.locator(".mod-fonts .mod-font");
    await page.waitForSelector('.mod-font-sample[data-shown="true"]');
    const texts = (await rows.allInnerTexts()).map((t) => t.replace(/\s+/g, " "));
    expect(texts.length === 2 && /Gothic Bold gothic-bold\.ttf In the game/.test(texts[0]) && /Gothic Black retaildemo-bold\.otf In place of the game's own/.test(texts[1]), texts.join(" | "));
    expect(/1 font has the name of one of the game's own/.test(await page.locator(".mod-fonts .notice").innerText()), "what that means is said");
    // The line is drawn in the font itself.
    const used = await page.locator(".mod-font-sample").first().evaluate((el) => ({ family: getComputedStyle(el).fontFamily, there: [...document.fonts].some((f) => f.status === "loaded" && getComputedStyle(el).fontFamily.includes(f.family.replaceAll('"', ""))) }));
    expect(used.there && used.family.includes("mod-font-"), JSON.stringify(used));

    const toggle = page.locator('.toggle[aria-label="Use the fonts of this mod"]');
    await toggle.click();
    await page.locator(".mod-font", { hasText: "Not in the game now" }).first().waitFor();
    expect((await toggle.getAttribute("aria-checked")) === "false" && (await page.locator(".mod-fonts .notice").count()) === 0, "kept out");
    await toggle.click();
    await page.locator(".mod-font", { hasText: "In the game" }).first().waitFor();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.evaluate(() => [...document.fonts].filter((f) => f.family.includes("mod-font-")).length)) === 0, "the window forgets them again");

    // A mod below with one of the same name, and more of them than are shown.
    await open("Fancy Timer");
    await rows.first().waitFor();
    expect(/"Gothic HUD" is higher up and has one of this name/.test(await rows.first().innerText()), await rows.first().innerText());
    expect((await rows.count()) === 4, "four at first");
    await page.click('.mod-fonts button:has-text("Show all 5")');
    expect((await rows.count()) === 5, "then all");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.locator(".mod-row").filter({ hasText: "Neon Infernus" }).locator(".row-open").click();
    await page.waitForSelector(".modal .installed-head");
    expect((await page.locator(".mod-fonts").count()) === 0, "nothing for a mod without fonts");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await check("fonts: those in a chosen folder go with a local mod", async () => {
    await page.click('button:has-text("Add local mod")');
    await page.evaluate(() => { window.__dcmmNextPick = ["D:\\Mods\\HUD with fonts"]; });
    await page.click('.modal button:has-text("Choose a folder")');
    const line = page.locator(".local-fonts");
    await line.waitFor();
    expect(/1 font in the folder goes with the mod: gothic-bold\.ttf\./.test(await line.innerText()), await line.innerText());
    await page.click('.modal .segmented button:has-text("separate mods")');
    expect((await line.count()) === 0, "not for separate mods");
    await page.keyboard.press("Escape");
  });
  await page.context().close();

  // ---- making mods ---------------------------------------------------------------------
  const makingLogged = [];
  page = await openApp(browser, "", makingLogged);
  const pickNext = (path) => page.evaluate((p) => void (window.__dcmmNextPick = [p]), path);
  const followCard = (name) => page.locator(".follow-card").filter({ hasText: name });
  await check("making mods: a folder is followed as a new mod, and each build goes into the library", async () => {
    await page.click('.sidebar button:has-text("Making Mods")');
    await page.locator('.empty:has-text("Nothing is followed yet")').waitFor();
    // One without anything the game reads says so, and the dialog stays.
    await pickNext("C:\\Deadlock CSDK\\game\\citadel_addons\\empty");
    await page.click('button:has-text("Follow a folder")');
    await page.click('.modal-foot button:has-text("Follow")');
    await page.locator('.toast:has-text("have to be compiled first")').waitFor();
    await page.click('.modal-foot button:has-text("Cancel")');

    await pickNext("C:\\Deadlock CSDK\\game\\citadel_addons\\winter_haze");
    await page.click('button:has-text("Follow a folder")');
    const dialog = page.locator('.modal:has-text("Follow winter_haze")');
    await dialog.waitFor();
    expect((await dialog.locator("input").inputValue()) === "Winter haze", "the folder's name is suggested");
    expect((await dialog.locator("select option").allInnerTexts()).join(", ") === "A new mod, hit_sounds", `only local mods are offered: ${await dialog.locator("select option").allInnerTexts()}`);
    await dialog.locator("input").fill("My Winter Haze");
    await dialog.locator('button:has-text("Follow")').click();
    const card = followCard("My Winter Haze");
    await card.waitFor();
    await dialog.waitFor({ state: "detached" });
    const said = await card.innerText();
    expect(said.includes("Up to date") && said.includes("Build 1") && said.includes("12 other files in the folder left out") && said.includes("citadel_addons\\winter_haze"), said);

    const id = await page.evaluate(() => window.__dcmmPreview.follows()[0].modId);
    await page.evaluate((id) => window.__dcmmPreview.build(id), id);
    await card.locator('.badge:has-text("Changing")').waitFor();
    await card.locator('.badge:has-text("Up to date")').waitFor();
    expect((await card.innerText()).includes("Build 2"), await card.innerText());
    await page.locator(".toast").filter({ hasText: 'Build 2 of "My Winter Haze" is in your library' }).waitFor();
    // One that cannot be read leaves the last one in use.
    await page.evaluate((id) => window.__dcmmPreview.build(id, { problem: "the VPK ends before its list of files does" }), id);
    await card.locator('.notice:has-text("could not be taken: the VPK ends before its list of files does. Build 2 is still in use.")').waitFor();
    await card.locator('button:has-text("Take again")').click();
    await card.locator('.muted:has-text("Build 3")').waitFor();
    expect((await card.locator(".notice").count()) === 0, "a good build puts that right");
    await card.locator('button:has-text("Earlier builds")').click();
    expect((await card.locator(".game-version-list li").allInnerTexts()).map((t) => t.slice(0, 7)).join() === "Build 2,Build 1", "the earlier ones, newest first");
    await page.evaluate((id) => window.__dcmmPreview.build(id, { gone: true }), id);
    await card.locator('.notice:has-text("There is nothing to take right now")').waitFor();
  });
  await check("making mods: following can be paused and ended, and a VPK can go into a mod that is there", async () => {
    const card = followCard("My Winter Haze");
    await card.locator('button:has-text("Pause")').click();
    await card.locator('.badge:has-text("Paused")').waitFor();
    const id = await page.evaluate(() => window.__dcmmPreview.follows()[0].modId);
    await page.evaluate((id) => window.__dcmmPreview.build(id), id);
    await page.waitForTimeout(300);
    expect((await card.innerText()).includes("Build 3"), "nothing is taken while it is paused");
    await card.locator('button:has-text("Go on")').click();
    await card.locator('.muted:has-text("Build 4")').waitFor();

    // The mod that was added from this very file is suggested.
    await pickNext("C:\\Users\\you\\Downloads\\hit_sounds.vpk");
    await page.click('button:has-text("Follow a VPK")');
    const dialog = page.locator('.modal:has-text("Follow hit_sounds.vpk")');
    await dialog.waitFor();
    expect((await dialog.locator("select option:checked").innerText()) === "hit_sounds" && (await dialog.locator("input").count()) === 0, "it is chosen already");
    expect((await dialog.innerText()).includes('The files of "hit_sounds" are replaced by each new version'), await dialog.innerText());
    await dialog.locator('button:has-text("Follow")').click();
    await followCard("hit_sounds").locator('.muted:has-text("Build 1")').waitFor();
    // The same file for another mod is refused.
    await pickNext("C:\\Users\\you\\Downloads\\hit_sounds.vpk");
    await page.click('button:has-text("Follow a VPK")');
    await dialog.locator("select").selectOption({ label: "A new mod" });
    await dialog.locator('button:has-text("Follow")').click();
    await page.locator('.toast:has-text("followed already, for another mod")').waitFor();
    await dialog.locator('button:has-text("Cancel")').click();

    await followCard("hit_sounds").locator('button:has-text("Stop following")').click();
    await followCard("hit_sounds").waitFor({ state: "detached" });
    await card.locator(".follow-open").click();
    await page.locator('.modal h2:has-text("My Winter Haze")').waitFor();
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await toLibraryList(page);
    expect((await page.locator('.mod-row:has-text("hit_sounds")').count()) === 1, "the mod stays");
  });
  await page.context().close();
  // Two requests that are refused on purpose are in the log.
  problems.push(...makingLogged.filter((line) => !/have to be compiled first|followed already/.test(line)));

  page = await openApp(browser, "?gamerunning", problems);
  await check("making mods: while Deadlock runs a build waits, and the game can be restarted with it", async () => {
    await page.click('.sidebar button:has-text("Making Mods")');
    await page.evaluate(() => void (window.__dcmmNextPick = ["C:\\addons\\coat"]));
    await page.click('button:has-text("Follow a folder")');
    await page.click('.modal-foot button:has-text("Follow")');
    const card = page.locator(".follow-card");
    await card.waitFor();
    const id = await page.evaluate(() => window.__dcmmPreview.follows()[0].modId);
    await page.evaluate((id) => window.__dcmmPreview.build(id), id);
    await card.locator('.badge:has-text("Waits for Deadlock")').waitFor();
    await card.locator('button:has-text("Restart Deadlock with it")').click();
    const question = page.locator('.modal:has-text("Restart Deadlock with the new build?")');
    expect((await question.innerText()).includes("a match in progress is left"), await question.innerText());
    await question.locator('button:has-text("Restart Deadlock")').click();
    await card.locator('.muted:has-text("Build 2")').waitFor();
    await page.locator('.modal:has-text("Launching Deadlock")').or(page.locator(".launch-steps")).first().waitFor();
  });
  await page.context().close();

  // ---- mods made for an older version of the game ------------------------------------
  page = await openApp(browser, "?outdated", problems);
  await check("health: a launch with outdated mods asks first: Cancel stops, Launch as they are goes on, Fix and launch fixes them", async () => {
    const question = '.modal h2:has-text("Fix 2 outdated mods first?")';
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector(question);
    const message = await page.locator(".modal p").innerText();
    expect(message.includes('"Minimal Health Bars"') && message.includes('"Clean Minimap"'), `the question names both mods: ${message}`);
    await page.click('.modal-foot button:has-text("Cancel")');
    await page.waitForSelector(question, { state: "detached" });
    expect((await page.locator(".launch-steps").count()) === 0, "Cancel starts no launch");

    // Going on without fixing starts the launch and changes nothing about the mods.
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.click('.modal-foot button:has-text("Launch as they are")');
    await page.waitForSelector('.modal h2:has-text("Starting Deadlock with mods")');
    await page.waitForSelector('.modal h2:has-text("Deadlock is running")', { timeout: 10_000 });
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 8000 });
    await toLibraryList(page);
    expect((await page.locator('.mod-row .badge:has-text("Outdated")').count()) === 2, "both mods are still outdated");

    // Asked again next time (once the pretend game is closed); this time
    // they are fixed first.
    await page.evaluate(() => window.__dcmmPreview.setGameRunning(false));
    await page.waitForSelector('.titlebar button:has-text("Launch modded")');
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.click('.modal-foot button:has-text("Fix and launch")');
    await page.waitForSelector('.modal h2:has-text("Deadlock is running")', { timeout: 10_000 });
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 8000 });
    await page.waitForFunction(() => document.querySelectorAll('.mod-row .badge').length > 0 && [...document.querySelectorAll(".mod-row .badge")].filter((b) => b.textContent.includes("Fixed")).length === 2);
    expect((await page.locator('.notice:has-text("made for an older version of Deadlock")').count()) === 0, "nothing is left to fix, so the banner is gone");
  });
  await page.context().close();

  page = await openApp(browser, "?outdated", problems);
  await check("health: outdated mods are marked and listed; a mod's page explains it; Fix N mods and Use original files work", async () => {
    await toLibraryList(page);
    const banner = '.notice:has-text("made for an older version of Deadlock")';
    await page.waitForSelector(banner);
    expect((await page.locator(`${banner} button:has-text("Fix 2 mods")`).count()) === 1, "the banner offers to fix both");
    expect((await page.locator('.mod-row:has-text("Minimal Health Bars") .badge:has-text("Outdated")').count()) === 1, "Minimal Health Bars is marked");
    expect((await page.locator('.mod-row:has-text("Neon Infernus") .badge:has-text("Outdated")').count()) === 0, "a current mod is not marked");

    // "Show them" lists only the outdated mods, through a filter of their own.
    await page.click(`${banner} button:has-text("Show them")`);
    await page.waitForFunction(() => document.querySelectorAll(".mod-row").length === 2);
    expect((await rowNames()).sort().join(",") === "Clean Minimap,Minimal Health Bars", `the filter shows ${await rowNames()}`);
    expect((await page.locator('.segmented button:has-text("Outdated (2)")').count()) === 1, "the filter says how many");

    // The mod's page says what is wrong and names the file.
    await page.click('.mod-row:has-text("Minimal Health Bars") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("older version of Deadlock") && said.includes("37 lines"), `the page says: ${said}`);
    const file = await page.locator(".game-version-list li").first().innerText();
    expect(file.includes("citadel_mods_english.txt") && file.includes("37 lines missing"), `the file line says: ${file}`);
    await page.click('.game-version button:has-text("Use original files")');
    await page.waitForSelector('.game-version .notice:has-text("You chose to use its files as they are")');
    expect((await page.locator('.installed-head .badge:has-text("Original files")').count()) === 1, "the head of the page shows the choice");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForSelector('.mod-row:has-text("Minimal Health Bars") .badge:has-text("Original files")');

    // The banner now offers the one that is left.
    await page.click(`${banner} button:has-text("Fix 1 mod")`);
    await page.waitForSelector('.mod-row:has-text("Clean Minimap") .badge:has-text("Fixed")');
    await page.waitForSelector(banner, { state: "detached" });
    await page.waitForSelector('.toast:has-text("1 mod fixed")');
    // Cards carry the same marks.
    await page.click('.view-toggle button[aria-label="Grid view"]');
    await page.waitForSelector('.mod-card:has-text("Clean Minimap") .flag-success:has-text("Fixed")');
    await page.waitForSelector('.mod-card:has-text("Minimal Health Bars") .health-mark:has-text("Original files")');
    await page.click('.view-toggle button[aria-label="List view"]');
    await page.click('.segmented button:has-text("All")');
  });
  await page.context().close();

  page = await openApp(browser, "?outdated", problems);
  await check("health: fixing automatically is a setting: undecided mods count as fixed while it is on", async () => {
    await toLibraryList(page);
    await page.waitForFunction(() => [...document.querySelectorAll(".mod-row .badge")].filter((b) => b.textContent.includes("Outdated")).length === 2);
    await settingsSection(page, "Mods");
    const toggle = page.locator('.toggle[aria-label="Fix outdated mods automatically"]');
    expect((await toggle.getAttribute("aria-checked")) === "false", "off by default");
    await toggle.click();
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Fix outdated mods automatically"]')?.getAttribute("aria-checked") === "true");
    await toLibraryList(page);
    await page.waitForFunction(() => [...document.querySelectorAll(".mod-row .badge")].filter((b) => b.textContent.includes("Fixed")).length === 2);
    expect((await page.locator('.notice:has-text("made for an older version of Deadlock")').count()) === 0, "no banner while fixing automatically");
    // Off again: nothing was decided for them, so they are offered again.
    await settingsSection(page, "Mods");
    await page.locator('.toggle[aria-label="Fix outdated mods automatically"]').click();
    await toLibraryList(page);
    await page.waitForSelector('.notice:has-text("made for an older version of Deadlock") button:has-text("Fix 2 mods")');
  });
  await page.context().close();

  page = await openApp(browser, "?oldskins", problems);
  await check("health: old skins: footsteps and camera points are fixed; a camera DCMM cannot convert needs an update", async () => {
    await toLibraryList(page);
    await page.waitForSelector('.mod-row:has-text("Neon Infernus") .badge:has-text("Outdated")');
    await page.waitForSelector('.mod-row:has-text("Brass Automaton Abrams") .badge:has-text("Outdated")');
    await page.waitForSelector('.mod-row:has-text("Midnight Haze") .badge:has-text("Needs update")');
    // Only what DCMM can fix is offered in the banner.
    await page.waitForSelector('.notice:has-text("made for an older version of Deadlock") button:has-text("Fix 2 mods")');
    expect((await page.locator('.segmented button:has-text("Outdated (3)")').count()) === 1, "all three count as outdated in the filter");

    await page.click('.mod-row:has-text("Neon Infernus") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("plays no footstep sounds") && said.includes("can fix the footstep sounds"), `the page says: ${said}`);
    // One model with both problems is spoken of as one model.
    expect(said.includes("a model plays no footstep sounds and has its camera and aim points") && !said.includes("and a model has"), `the page says: ${said}`);
    expect(said.includes("can fix the footstep sounds and the camera and aim points"), `the page says: ${said}`);
    const file = await page.locator(".game-version-list li").first().innerText();
    expect(file.includes("infernus.vmdl_c") && file.includes("no footstep sounds"), `the model line says: ${file}`);
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.installed-head .badge:has-text("Fixed")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Brass Automaton Abrams") .row-open');
    await page.waitForSelector(".game-version");
    const camera = await page.locator(".game-version .notice").innerText();
    expect(camera.includes("camera and aim points") && camera.includes("can fix the camera and aim points"), `the page says: ${camera}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Midnight Haze") .row-open');
    await page.waitForSelector(".game-version");
    const stuck = await page.locator(".game-version .notice").innerText();
    expect(stuck.includes("cannot convert these points"), `the page says: ${stuck}`);
    expect((await page.locator(".game-version button").count()) === 0, "nothing to fix, so no Fix button");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // The camera DCMM can fix is offered before a launch; nothing else is.
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Fix an outdated mod first?")');
    const asked = await page.locator(".modal p").innerText();
    expect(asked.includes('"Brass Automaton Abrams"') && !asked.includes("Midnight Haze"), `the question names: ${asked}`);
    await page.click('.modal-foot button:has-text("Cancel")');
  });
  await page.context().close();

  // ---- the look at the mods after an update of the game -----------------------------------
  page = await openApp(browser, "?outdated&looking=4", problems);
  await check("after an update of the game the window is there at once; which mods are old is said when they were looked at, and a launch waits for it", async () => {
    await toLibraryList(page);
    const outdated = page.locator('.mod-row .badge:has-text("Outdated")');
    expect((await outdated.count()) === 0, "nothing is said yet");
    await page.locator('.looking:has-text("Comparing ")').waitFor();
    // Whoever launches right away is asked about the old ones all the same.
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.locator('.toast:has-text("DCMM compares your mods with the new files of the game first")').waitFor();
    expect((await page.locator(".modal").count()) === 0, "the question does not come before the answer is known");
    await page.waitForSelector('.modal h2:has-text("Fix 2 outdated mods first?")');
    await page.click('.modal-foot button:has-text("Cancel")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await outdated.count()) === 2 && (await page.locator(".looking").count()) === 0, "now it is known");
  });
  await page.context().close();

  page = await openApp(browser, "?stiffskins", problems);
  await check("health: a skin that does not move gets the game's animations, or it is said why it cannot", async () => {
    await toLibraryList(page);
    const badge = page.locator('.mod-row:has-text("Noir Detective Haze") .badge:has-text("Outdated")');
    await badge.waitFor();
    expect((await badge.getAttribute("title")).includes("a skin that does not move"), await badge.getAttribute("title"));
    const banner = await page.locator('.notice:has-text("made for an older version of Deadlock")').innerText();
    expect(banner.includes("1 mod was made for an older version of Deadlock, so in the game a skin does not move"), banner);
    const stuck = await page.locator('.mod-row:has-text("Midnight Haze") .badge:has-text("Needs update")').getAttribute("title");
    expect(stuck.includes("DCMM cannot give it the game's animations"), stuck);
    // It is spoken of before a launch, too.
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Fix an outdated mod first?")');
    const asked = await page.locator(".modal p").innerText();
    expect(asked.includes('"Noir Detective Haze"') && asked.includes("so in the game a skin does not move and its camera is stuck. DCMM") && !asked.includes("silent"), `the question says: ${asked}`);
    await page.click('.modal-foot button:has-text("Cancel")');
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Noir Detective Haze") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("a skin does not move, as it is from before the game's present animations. DCMM can fix the animations, camera and footstep sounds without"), `the page says: ${said}`);
    const line = await page.locator(".game-version-list li").first().innerText();
    expect(line.includes("haze.vmdl_c") && line.includes("does not move") && !line.includes("not fixable"), `the line says: ${line}`);
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.installed-head .badge:has-text("Fixed")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Midnight Haze") .row-open');
    await page.waitForSelector(".game-version");
    const why = await page.locator(".game-version").innerText();
    expect(why.includes("DCMM cannot give it the present ones: the hero's body was changed since: the skin would be stretched by 3.1% of its height at the joints. An update"), `the page says: ${why}`);
    expect(why.includes("does not move (not fixable)") && (await page.locator(".game-version button").count()) === 0, "nothing to press");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?formerskins", problems);
  await check("health: a skin for a hero's former model takes the place of the present one, or it is said why it cannot", async () => {
    await toLibraryList(page);
    const badge = page.locator('.mod-row:has-text("Neon Infernus") .badge:has-text("Outdated")');
    await badge.waitFor();
    expect((await badge.getAttribute("title")).includes("made for a former model of Infernus"), await badge.getAttribute("title"));
    const banner = await page.locator('.notice:has-text("made for an older version of Deadlock")').innerText();
    expect(banner.includes("1 mod was made for an older version of Deadlock, so in the game a skin does not show") && !banner.includes("silent"), banner);
    const stuck = await page.locator('.mod-row:has-text("Brass Automaton Abrams") .badge:has-text("Needs update")').getAttribute("title");
    expect(stuck.includes("DCMM cannot put it in the place of the present model; an update of the mod would"), stuck);

    await page.click('.mod-row:has-text("Neon Infernus") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("a skin does not show, as it is for a former model of Infernus that the game no longer uses. DCMM can put the skin in the place of the hero's present model, with the animations of that one, without changing the mod files."), `the page says: ${said}`);
    const line = await page.locator(".game-version-list li").first().innerText();
    expect(line.includes("infernus.vmdl_c") && line.includes("former model of Infernus") && !line.includes("not fixable"), `the line says: ${line}`);
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.installed-head .badge:has-text("Fixed")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Brass Automaton Abrams") .row-open');
    await page.waitForSelector(".game-version");
    const why = await page.locator(".game-version").innerText();
    expect(why.includes("DCMM cannot put it in the place of the hero's present model: the hero's body was changed since: the skin would be stretched by 3.1% of its height at the joints. An update"), `the page says: ${why}`);
    expect(why.includes("former model of Abrams (not fixable)") && (await page.locator(".game-version button").count()) === 0, "nothing to press");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?oldskeletons", problems);
  await check("health: an old copy of a skeleton makes way for the game's, and the mod's own animations go along; without the copy they need an update", async () => {
    await toLibraryList(page);
    const badge = page.locator('.mod-row:has-text("Noir Detective Haze") .badge:has-text("Outdated")');
    await badge.waitFor();
    expect((await badge.getAttribute("title")).includes("an old copy of a skeleton"), await badge.getAttribute("title"));
    const banner = await page.locator('.notice:has-text("made for an older version of Deadlock")').innerText();
    expect(banner.includes("so in the game a hero's animations move the wrong bones") && !banner.includes("silent"), banner);
    const stuck = await page.locator('.mod-row:has-text("Midnight Haze") .badge:has-text("Needs update")').getAttribute("title");
    expect(stuck.includes("3 animations for an older skeleton") && stuck.includes("DCMM cannot carry its animations over; an update of the mod would"), stuck);

    await page.click('.mod-row:has-text("Noir Detective Haze") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("it brings an old copy of a skeleton, so the game's animations move the wrong bones. DCMM can fix the skeleton without changing the mod files."), `the page says: ${said}`);
    const line = await page.locator(".game-version-list li").first().innerText();
    expect(line.includes("haze.vnmskel_c") && line.includes("old copy, 2 bones missing"), `the line says: ${line}`);
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.installed-head .badge:has-text("Fixed")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    // Animations of the mod's own for its old copy are carried over with it.
    await page.locator('.mod-row:has-text("Neon Infernus") .badge:has-text("Outdated")').waitFor();
    await page.click('.mod-row:has-text("Neon Infernus") .row-open');
    await page.waitForSelector(".game-version");
    const both = await page.locator(".game-version .notice").innerText();
    expect(both.includes("2 animations of its own are for an older skeleton"), `the page says: ${both}`);
    expect(both.includes("DCMM can fix the skeleton and the mod's own animations without changing the mod files."), `the page says: ${both}`);
    const moved = await page.locator(".game-version-list li").first().innerText();
    expect(moved.includes("old copy, 1 bone missing, 2 animations for other bones") && !moved.includes("not fixable"), `the line says: ${moved}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Midnight Haze") .row-open');
    await page.waitForSelector(".game-version");
    const why = await page.locator(".game-version").innerText();
    expect(why.includes("3 animations of its own are for an older skeleton. DCMM cannot carry the mod's own animations over to the present skeleton. An update"), `the page says: ${why}`);
    expect(why.includes("3 animations for other bones (not fixable)") && (await page.locator(".game-version button").count()) === 0, "nothing to press");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?oldlayouts", problems);
  await check("health: a HUD mod whose layouts lack what came to the game since says which parts", async () => {
    await toLibraryList(page);
    const badge = page.locator('.mod-row:has-text("Clean Minimap") .badge:has-text("Needs update")');
    await badge.waitFor();
    const title = await badge.getAttribute("title");
    expect(title.includes("2 old layouts of the interface") && title.includes("DCMM cannot put the new parts into its layouts; an update of the mod would"), title);
    await page.click('.mod-row:has-text("Clean Minimap") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(said.includes("2 of its layouts of the interface lack 9 parts that came with later updates, so what they show can be missing. DCMM cannot put new parts into the mod's layouts. An update"), said);
    const rows = await page.locator(".game-version-list li").allInnerTexts();
    expect(rows.length === 2 && /hud_minimap\.vxml_c\s+8 parts missing, the first since Oct 2, 2026\s+DraftPanel, FlexSlot, PingWheel \(a template\), Rank in PlayerDot, SafeToLeave, SoulTimer and 2 more/.test(rows[0]), rows[0]);
    expect(/hud\.vxml_c\s+1 part missing, all of them new\s+PersonalBest/.test(rows[1]), rows[1]);
    expect((await page.locator(".game-version button").count()) === 0, "nothing to press");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
  });
  await page.context().close();

  page = await openApp(browser, "?lostfiles", problems);
  await check("health: files a mod needs that are gone from the game, or in a mod that is off, are named", async () => {
    await toLibraryList(page);
    const title = (name, label) => page.locator(`.mod-row:has-text("${name}") .badge:has-text("${label}")`).getAttribute("title");
    const lost = await title("Neon Infernus", "Needs update");
    expect(lost.includes("2 files it needs are missing") && lost.includes("DCMM cannot bring those back; an update of the mod would"), lost);
    const other = await title("Noir Detective Haze", "Needs another mod");
    expect(other.includes("in a mod that is switched off"), other);
    // Nothing DCMM could fix, so no banner and no question before a launch.
    expect((await page.locator('.notice:has-text("made for an older version of Deadlock")').count()) === 0, "nothing to fix");

    await page.click('.mod-row:has-text("Neon Infernus") .row-open');
    const said = await page.locator(".lost-files").innerText();
    expect(said.includes("2 files this mod needs are neither in it nor in the game any more, so parts of it can be missing or look plain."), `the page says: ${said}`);
    expect(said.includes("neon_noise.vtex_c") && said.includes("for inferno_coat.vmat_c") && (await page.locator(".game-version").count()) === 1, `the page says: ${said}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });

    await page.click('.mod-row:has-text("Noir Detective Haze") .row-open');
    const held = page.locator(".lost-files");
    expect((await held.innerText()).includes('"Midnight Haze" has 11 files this mod needs, but is switched off.') && (await held.innerText()).includes("and 6 more files"), await held.innerText());
    expect((await page.locator('.installed-head .badge:has-text("Needs another mod")').count()) === 1, "the page has the same badge as the list");
    await held.locator('button:has-text("Switch it on")').click();
    await page.locator('.modal:has-text("Two skins for Haze") button:has-text("Use both")').click();
    await held.waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator('.mod-row:has-text("Noir Detective Haze") .badge:has-text("Needs another mod")').count()) === 0, "it has all it needs now");
  });
  await page.context().close();

  page = await openApp(browser, "?oldtables", problems);
  await check("health: old lists of heroes and abilities: what is missing, what the mod changes itself, and the fix", async () => {
    await toLibraryList(page);
    const badge = page.locator('.mod-row:has-text("Neon Infernus") .badge:has-text("Outdated")');
    await badge.waitFor();
    expect((await badge.getAttribute("title")).includes("an old list of heroes"), await badge.getAttribute("title"));
    await page.click('.mod-row:has-text("Neon Infernus") .row-open');
    await page.waitForSelector(".game-version");
    const said = await page.locator(".game-version .notice").innerText();
    expect(/its list of heroes is from .*2026.* \(8 heroes missing, 312 old values\)/.test(said) && said.includes("DCMM can fix the list of heroes without"), `the page says: ${said}`);
    const row = page.locator(".game-version-list li").first();
    const line = await row.innerText();
    expect(line.includes("heroes.vdata_c") && line.includes("8 heroes missing, 312 old values"), `the line says: ${line}`);
    expect(line.includes("changes 3 values in it (Infernus, Haze)") && line.includes("One of them points to a file the game no longer has"), `the line says: ${line}`);
    expect((await row.locator(".nowrap").getAttribute("title")) === "Missing: Rat King, Chessmaster, Artist and more", "a few of the missing ones are named");
    await page.click('.game-version button:has-text("Fix")');
    await page.waitForSelector('.installed-head .badge:has-text("Fixed")');
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // A copy of which nobody can tell the version, and which changes nothing.
    await page.click('.mod-row:has-text("Clean Minimap") .row-open');
    await page.waitForSelector(".game-version");
    const old = await page.locator(".game-version").innerText();
    expect(old.includes("its list of abilities and items is old (1 ability or item missing)") && old.includes("changes nothing in it itself"), `the page says: ${old}`);
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    // Before a launch the question names what it means.
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Fix an outdated mod first?")');
    const asked = await page.locator(".modal p").innerText();
    expect(asked.includes("new heroes, abilities or items can be missing or have old values") && !asked.includes("raw names"), `the question says: ${asked}`);
    await page.click('.modal-foot button:has-text("Cancel")');
  });
  await page.context().close();

  page = await openApp(browser, "?outdated&autofix", problems);
  await check("health: with fixing automatically on, outdated mods are fixed without a question", async () => {
    await toLibraryList(page);
    await page.waitForFunction(() => [...document.querySelectorAll(".mod-row .badge")].filter((b) => b.textContent.includes("Fixed")).length === 2);
    expect((await page.locator('.notice:has-text("made for an older version of Deadlock")').count()) === 0, "no banner: nothing waits for a decision");
    await page.click('.titlebar button:has-text("Launch modded")');
    await page.waitForSelector('.modal h2:has-text("Starting Deadlock with mods")');
    expect((await page.locator('.modal h2:has-text("outdated")').count()) === 0, "no question before the launch");
    await page.waitForSelector('.modal h2:has-text("Deadlock is running")', { timeout: 10_000 });
    await page.waitForSelector(".launch-steps", { state: "detached", timeout: 8000 });
  });
  await page.context().close();

  // ---- collections (last: the bulk download adds mods to the preview library) --------
  page = await openApp(browser, "", problems);
  await check("collections: the tab lists GameBanana's collections with search, order and a size filter", async () => {
    await nav(page, "Mods Store");
    await page.click('.tabs[aria-label="Section"] .tab:has-text("Collections")');
    await page.waitForSelector(".collection-grid .collection-card");
    const cards = () =>
      page.locator(".collection-grid:not(.loading) .collection-card").evaluateAll((list) =>
        list.map((c) => ({ name: c.querySelector(".mod-name").textContent.trim(), items: Number(c.querySelector(".collection-size").textContent.replace(/\D+/g, "")) })),
      );
    const until = async (what, test) => {
      const end = Date.now() + 5000;
      let last = [];
      while (Date.now() < end) {
        last = await cards();
        if (test(last)) return last;
        await page.waitForTimeout(100);
      }
      throw new Error(`the collections never showed ${what}: ${JSON.stringify(last.slice(0, 4))}`);
    };
    // Preview data: 60 collections; the mature ones are flagged and show no picture.
    await until("the first page", (list) => list.length === 24);
    await page.waitForSelector('.pager:has-text("Page 1 of 3")');
    const mature = page.locator(".collection-grid .collection-card").filter({ has: page.locator('.flag:has-text("NSFW")') });
    expect((await mature.count()) >= 1 && (await mature.locator("img").count()) === 0, "a mature collection is flagged and its picture is not shown");

    await page.fill('input[aria-label="Search collections"]', "winter");
    await until("only the Winter packs", (list) => list.length > 0 && list.every((c) => c.name.startsWith("Winter")));
    await page.fill('input[aria-label="Search collections"]', "");
    await page.selectOption('select[aria-label="Order of collections"]', "name");
    await until("names in order", (list) => list.length >= 20 && list.every((c, i) => i === 0 || list[i - 1].name.localeCompare(c.name) <= 0));
    await page.selectOption('select[aria-label="Order of collections"]', "default");

    // GameBanana cannot filter by size: DCMM reads on and drops the small ones.
    await page.selectOption('select[aria-label="Collection size"]', "25");
    await until("only large collections", (list) => list.length >= 20 && list.every((c) => c.items >= 25));
    await page.waitForSelector('.pager:has-text("looked at")');
    const asked = (await page.evaluate(() => window.__dcmmPreview.collectionQueries)).at(-1);
    expect(asked.perPage === 50, `with a size filter the list is read 50 at a time: ${JSON.stringify(asked)}`);
    await page.selectOption('select[aria-label="Collection size"]', "0");
    await until("every size again", (list) => list.some((c) => c.items < 10));
  });

  await check("collections: a collection lists its mods and downloads the ones with a single file together", async () => {
    // "Classic pack 3" holds 12 items: 11 mods and one request DCMM cannot install.
    await page.fill('input[aria-label="Search collections"]', "Classic pack 3");
    await page.waitForFunction(() => document.querySelectorAll(".collection-grid:not(.loading) .collection-card").length >= 1 && [...document.querySelectorAll(".collection-card .mod-name")].every((n) => n.textContent.includes("Classic pack 3")));
    await page.locator('.collection-card:has(.mod-name:text-is("Classic pack 3"))').click();
    await page.waitForSelector('.collection-title:has-text("Classic pack 3")');
    await page.waitForFunction(() => /^11 mods · \d+ in your library/.test(document.querySelector(".collection-count")?.textContent?.trim() ?? ""));
    // Each shows up once it is known what GameBanana's scan says.
    await page.waitForFunction(() => document.querySelectorAll(".collection-page .mod-grid .mod-card").length === 11);
    await page.waitForSelector('.collection-page:has-text("1 item of this collection is not listed")');
    expect((await page.locator(".collection-description").innerText()).includes("Classic pack 3"), "the description is shown");
    const have = Number((await page.locator(".collection-count").innerText()).match(/· (\d+) in your library/)[1]);
    expect(have >= 1, "some of its mods are already installed in the preview");

    // The search narrows the list; the selection decides what is downloaded.
    const firstName = (await page.locator(".collection-page .mod-card .mod-name").first().innerText()).trim();
    await page.fill('input[aria-label="Search this collection"]', firstName);
    await page.waitForFunction((n) => document.querySelectorAll(".collection-page .mod-grid .mod-card").length >= 1 && document.querySelectorAll(".collection-page .mod-grid .mod-card").length < 11, firstName);
    await page.fill('input[aria-label="Search this collection"]', "");
    await page.waitForFunction(() => document.querySelectorAll(".collection-page .mod-grid .mod-card").length === 11);

    const button = page.locator('.collection-page .toolbar button:has-text("Download")');
    expect((await button.innerText()).trim() === `Download ${11 - have} mods`, `the button counts what is not installed: ${await button.innerText()}`);
    await button.click();
    await page.waitForSelector(".modal .modal-foot");
    const question = (await page.locator(".modal").innerText()).replace(/\s+/g, " ");
    expect(question.includes(`${11 - have} mods will be downloaded into your active profile`) && question.includes("already in your library"), `the question says what will happen: ${question}`);
    await page.click(`.modal-foot button:has-text("Download ${11 - have} mods")`);
    await page.waitForSelector(".collection-outcome", { timeout: 15_000 });
    const outcome = (await page.locator(".collection-outcome").innerText()).replace(/\s+/g, " ");
    const queued = Number(outcome.match(/(\d+) mods? queued for download/)?.[1] ?? -1);
    const left = Number(outcome.match(/(\d+) mods? left for you to decide/)?.[1] ?? 0);
    expect(queued >= 1 && queued + left === 11 - have, `every mod is either queued or left for its own page: ${outcome}`);
    expect(left >= 1 && (await page.locator(".collection-outcome button").count()) === left, "the mods with several files have a button to their page");
    const downloads = await page.evaluate(() => window.__dcmmPreview.stored?.("downloads") ?? null);
    void downloads;

    // Back to the list, which is as it was left.
    await page.click('.collection-header button:has-text("Back to Collections")');
    await page.waitForSelector(".collection-grid .collection-card");
    expect((await page.inputValue('input[aria-label="Search collections"]')) === "Classic pack 3", "the collection search is still there");
  });

  // ---- pages of one's own on the profile ---------------------------------------------------
  await check("own pages: a page is made, its tiles are added, widened, dragged and taken away, and it is there again later", async () => {
    await page.context().close();
    page = await openApp(browser, "?player", problems);
    await toProfile(page);
    await page.waitForSelector(".player-tabs");
    await page.click('.player-tabs button[aria-label="New page of your own"]');
    const tiles = () => page.locator(".own-tile").evaluateAll((all) => all.map((t) => `${t.dataset.tile} ${/wide-(\d)/.exec(t.className)?.[1]}`));
    await page.waitForSelector(".own-tile");
    expect((await tiles()).join() === "won 1,kda 1,streak 1,rank 1,form 4,best 2,days 2", (await tiles()).join());
    await page.fill('input[aria-label="Name of this page"]', "Evenings");
    await page.click('.own-more button:has-text("One hero")');
    await page.click('button[aria-label="Remove Rank"]');
    await page.click('button[aria-label="Width of Form"]');
    expect((await tiles()).join() === "won 1,kda 1,streak 1,form 2,best 2,days 2,hero 2", (await tiles()).join());
    // Another hero than the first of the list.
    const heroes = page.locator('select[aria-label="Hero of this tile"]');
    const second = await heroes.locator("option").nth(1).innerText();
    await heroes.selectOption({ index: 1 });
    await page.waitForFunction((name) => document.querySelector(".own-hero")?.textContent?.includes(name), second);
    // Dragged by its grip to where the first one is.
    await page.locator(".own-head").scrollIntoViewIfNeeded();
    const from = await page.locator('button[aria-label="Move KDA"]').boundingBox();
    const to = await page.locator('.own-tile[data-tile="won"]').boundingBox();
    await page.mouse.move(from.x + 5, from.y + 5);
    await page.mouse.down();
    await page.mouse.move(from.x - 20, from.y - 20, { steps: 3 });
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 12 });
    await page.mouse.up();
    await page.waitForFunction(() => document.querySelector(".own-tile")?.getAttribute("data-tile") === "kda");
    // The click that ends a drag is no click, and neither is one right behind it.
    await page.waitForTimeout(150);
    await page.click('.own-head button:has-text("Done")');
    await page.waitForSelector(".own-tools", { state: "detached" });
    // Kept, and shown again after a look at something else.
    await page.waitForTimeout(600);
    await nav(page, "Dashboard");
    await toProfile(page);
    await page.waitForSelector('.player-tabs [role="tab"][aria-selected="true"]:has-text("Evenings")');
    await page.waitForSelector(".own-tile");
    expect((await tiles()).join() === "kda 1,won 1,streak 1,form 2,best 2,days 2,hero 2", (await tiles()).join());
    expect((await page.locator(".own-hero").innerText()).includes(second), "with the hero that was chosen");
    // The kind of match counts for it as well.
    const before = await page.locator(".win-ring").innerText();
    await page.click('.segmented button:has-text("Ranked")');
    await page.waitForFunction((b) => document.querySelector(".win-ring")?.innerText !== b, before);
  });

  await check("own pages: every tile shows something, and a page can be deleted", async () => {
    await page.click('.segmented button:has-text("All (")');
    await page.click('button:has-text("Change this page")');
    for (const name of ["Souls a minute", "Time played", "Most wins in a row", "Most played heroes", "Last 13 weeks", "Newest matches", "Items", "On your team", "Rank"]) await page.locator(".own-more button").filter({ has: page.locator(`strong:text-is("${name}")`) }).click();
    await page.click('.own-head button:has-text("Done")');
    await page.waitForFunction(() => document.querySelectorAll(".own-page .spinner-box").length === 0);
    const empty = await page.locator(".own-tile").evaluateAll((all) => all.filter((t) => t.innerText.replace(/\s/g, "").length < 6).map((t) => t.dataset.tile));
    expect(empty.length === 0, `tiles without content: ${empty}`);
    // A match opens from its tile.
    await page.locator('.own-tile[data-tile="matches"] .match-open').first().click();
    await page.waitForSelector(".modal");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".modal", { state: "detached" });
    await page.click('button:has-text("Change this page")');
    await page.click('button:has-text("Delete this page")');
    await page.click('.modal-foot button:has-text("Delete")');
    await page.waitForSelector('.player-tabs [role="tab"][aria-selected="true"]:has-text("Overview")');
    expect((await page.locator('.player-tabs [role="tab"]').count()) === 4, "only DCMM's own are left");
  });

  // ---- a party's line-ups ----------------------------------------------------------------
  await check("party: every line-up of what the players offer is rated, best first, and none has a hero twice", async () => {
    await page.context().close();
    page = await openApp(browser, "?player", problems);
    await nav(page, "Stats");
    await page.click('.tabs [role="tab"]:has-text("Party")');
    await page.waitForSelector(':text("Who wants to play what?")');
    /** Gives a player their next hero, by its place in the window. */
    const offer = async (player, nth) => {
      await page.locator(".party-player").nth(player).locator(".party-hero.empty").click();
      const name = (await page.locator(".party-choice button:not(:disabled)").nth(nth).innerText()).trim();
      await page.locator(".party-choice button:not(:disabled)").nth(nth).click();
      await page.waitForSelector(".party-choice", { state: "detached" });
      return name;
    };
    await page.fill('input[aria-label="Name of player 2"]', "Friend");
    // The connected account's most played heroes, and two of a friend's: one is the same.
    await page.click('.party-player button:has-text("My most played")');
    const mine = await page.locator('.party-player').nth(0).locator(".party-hero").evaluateAll((all) => all.map((b) => (b.getAttribute("aria-label") ?? "").replace(/, offered by You$/, "")));
    expect(mine.length === 3 && mine.every((m) => m && !m.startsWith("Add")), mine.join());
    await page.locator(".party-player").nth(1).locator(".party-hero.empty").click();
    await page.click(`.party-choice button:has-text("${mine[0]}")`);
    let other = await offer(1, 2);
    if (mine.includes(other)) other = await offer(1, 5);
    const table = page.locator('table[aria-label="Your line-ups"]');
    await table.locator("tbody tr").first().waitFor();
    await page.waitForFunction(() => document.querySelectorAll('table[aria-label="Your line-ups"] tbody tr').length >= 5);
    const rows = await table.locator("tbody tr").evaluateAll((all) => all.map((r) => [...r.children].map((c) => c.textContent.trim())));
    expect(rows.every((r) => r[0] !== r[1]), "nobody has the other's hero");
    const shares = rows.map((r) => Number.parseFloat(r[2]));
    expect(shares.every((s, i) => i === 0 || shares[i - 1] >= s), `best first: ${shares}`);
    expect((await table.locator("th").allInnerTexts()).slice(0, 2).join().toLowerCase() === "you,friend", "whose hero it is");
    expect(/^[\d,.]+k?$/i.test(rows[0][3]), `how often two were seen: ${rows[0][3]}`);
    // A third player: estimates, more than are shown at once.
    await page.click('button:has-text("Add a player")');
    await offer(2, 6);
    await offer(2, 8);
    await page.waitForFunction(() => document.querySelector('table[aria-label="Your line-ups"] tbody tr')?.children.length === 5);
    expect((await table.locator("tbody tr td:last-child").allInnerTexts()).every((t) => t === "estimated"), "larger ones are estimates");
    await page.click('button:has-text("Show all")');
    expect((await table.locator("tbody tr").count()) > 8, "all of them");
    // It is there again after a visit to another page, and somebody can be taken out.
    await nav(page, "Dashboard");
    await nav(page, "Stats");
    await table.locator("tbody tr").first().waitFor();
    expect((await page.inputValue('input[aria-label="Name of player 2"]')) === "Friend", "the party is remembered");
    await page.click('button[aria-label="Take Player 3 out of the party"]');
    await page.waitForFunction(() => document.querySelector('table[aria-label="Your line-ups"] tbody tr')?.children.length === 4);
  });

  await check("party: a hero can be taken back, and players who want the same one get no line-up", async () => {
    const heroes = (player) => page.locator(".party-player").nth(player).locator(".party-hero:not(.empty):not(.none)");
    const clear = async (player, keep) => {
      while ((await heroes(player).count()) > keep) {
        await heroes(player).last().click();
        await page.click('.modal-foot button:has-text("None here")');
        await page.waitForSelector(".modal", { state: "detached" });
      }
    };
    await clear(0, 1);
    await clear(1, 1);
    await page.waitForSelector('.notice:has-text("want the same heroes")');
    await clear(1, 0);
    await page.waitForSelector(':text("Who wants to play what?")');
  });

  // ---- gameinfo.gi changed outside DCMM -----------------------------------------------
  await check("performance: settings somebody changed in gameinfo.gi by hand are told at the start, and become a config or stay as they are", async () => {
    await page.context().close();
    page = await openApp(browser, "?edited", problems);
    await page.click('.toast:has-text("gameinfo.gi was changed outside DCMM (2 settings)") button:has-text("Look at it")');
    const notice = page.locator('.notice:has-text("gameinfo.gi was changed outside DCMM")');
    await notice.waitFor();
    expect((await notice.innerText()).includes("r_shadows 0, fps_max 300"), await notice.innerText());
    await notice.locator('button:has-text("Keep as a config")').click();
    await page.waitForSelector('.toast:has-text("My changes of 26 December 2026")');
    await notice.waitFor({ state: "detached" });
    expect((await page.locator(".page-inner").innerText()).includes("My changes of 26 December 2026"), "it is in the list");
    // The other answer: nothing is kept.
    await page.context().close();
    page = await openApp(browser, "?edited", problems);
    await nav(page, "Performance");
    await page.click('.notice button:has-text("Leave it")');
    await page.waitForSelector('.notice:has-text("changed outside")', { state: "detached" });
    expect(!(await page.locator(".page-inner").innerText()).includes("My changes"), "nothing is kept");
  });

  // ---- marks of updates -----------------------------------------------------------------
  await check("library: mods with an update are marked, also those that are off, unless the setting says not to", async () => {
    await page.context().close();
    page = await openApp(browser, "", problems);
    await nav(page, "Mods Library");
    const marks = () => page.locator('.mod-card .flag-accent:has-text("Update"), .mod-row .badge:has-text("Update")').count();
    await page.waitForSelector(".mod-card, .mod-row");
    expect((await marks()) > 0, "marked to begin with");
    await settingsSection(page, "Mods");
    await page.click('.toggle[aria-label="Mark mods that have an update"]');
    await nav(page, "Mods Library");
    await page.waitForSelector(".mod-card, .mod-row");
    expect((await marks()) === 0, "no marks");
    await toLibraryList(page);
    await page.waitForSelector(".mod-row");
    expect((await marks()) === 0, "none in the list either");
    expect((await page.locator(".statusbar").innerText()).includes("update"), "the status bar still counts them");
  });

  // ---- extras -----------------------------------------------------------------------
  await check("extras: one that is put away leaves the menu, its shortcut and its settings stay out of the way, and what is in the game is named", async () => {
    await page.context().close();
    page = await openApp(browser, "?player&plugins", problems);
    const menu = () => page.locator(".nav .nav-item").evaluateAll((all) => all.map((b) => b.getAttribute("aria-label")));
    // The page of a plugin comes a moment after DCMM's own.
    await page.waitForFunction(() => document.querySelectorAll(".nav .nav-item").length > 12);
    const all = await menu();
    expect(all.includes("Crosshairs") && all.includes("Server Browser") && all.length > 12, all.join());
    // A crosshair goes into the game first.
    await nav(page, "Crosshairs");
    await page.click('button:has-text("Use in game")');
    await page.waitForSelector('.notice:has-text("Your crosshair is in the game.")');
    await settingsSection(page, "Extras");
    await page.click('.toggle[aria-label="Crosshairs"]');
    await page.waitForFunction(() => !document.querySelector('.nav-item[aria-label="Crosshairs"]'));
    await page.waitForSelector('.extra-left:has-text("Your crosshair is still in the game")');
    await page.click('.toggle[aria-label="Server Browser"]');
    await page.click('.toggle[aria-label="Server Picker"]');
    await page.waitForFunction(() => ![...document.querySelectorAll(".nav-title")].some((t) => t.textContent === "Servers"));
    expect((await menu()).length === all.length - 3, "nothing else went");
    // Its shortcut does nothing, another one works.
    await page.keyboard.press("Control+6");
    await page.waitForTimeout(150);
    expect((await page.locator('.page-head:has-text("Crosshairs")').count()) === 0, "the shortcut leads nowhere");
    // What leads to the page still opens it.
    await page.click('.extra-left button:has-text("Open the page")');
    await page.waitForSelector('.page-head:has-text("Crosshairs")');
    await settingsSection(page, "Extras");
    await page.click('.toggle[aria-label="Crosshairs"]');
    await page.waitForSelector('.nav-item[aria-label="Crosshairs"]');
  });

  await check("extras: only mods puts everything away and pauses the rest, and brings back what was there", async () => {
    const menu = () => page.locator(".nav .nav-item").evaluateAll((all) => all.map((b) => b.getAttribute("aria-label")).join());
    const before = await menu();
    expect((await page.locator(".titlebar .player-button, .titlebar [aria-label^='Your profile']").count()) > 0 || (await page.locator(".titlebar img").count()) > 0, "the profile's picture is there");
    await page.click('.toggle[aria-label="Only mods"]');
    await page.waitForFunction(() => document.querySelectorAll(".nav .nav-item").length === 5);
    expect((await menu()) === "Dashboard,Downloads,Settings,Mods Library,Mods Store", await menu());
    expect(await page.locator('.toggle[aria-label="Stats"]').isDisabled(), "they are not switched one by one now");
    await settingsSection(page, "Discord");
    await page.waitForSelector('.extra-left:has-text("Paused")');
    await page.click('.extra-left button:has-text("Extras")');
    await page.click('.toggle[aria-label="Only mods"]');
    await page.waitForFunction((n) => document.querySelectorAll(".nav .nav-item").length === n, before.split(",").length);
    expect((await menu()) === before, "as it was, with the two that were away before");
  });

  // ---- mods only when launched from DCMM ------------------------------------------------
  await check("mods only when launched from DCMM: the game's own file is back once the game closes, and nothing calls that a fault", async () => {
    await page.context().close();
    page = await openApp(browser, "", problems);
    const status = (label) => page.locator(".statusbar").locator(`:text("${label}")`);
    const load = page.locator('.toggle[aria-label="Load mods"]');
    await settingsSection(page, "Game");
    expect((await load.getAttribute("aria-checked")) === "true", "mods are on to begin with");
    await page.click('.toggle[aria-label="Mods only when launched from DCMM"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Load mods"]')?.getAttribute("aria-checked") === "false");
    expect(await load.isDisabled(), "DCMM switches it by itself now");
    expect((await status("Mods on when launched from DCMM").count()) === 1 && (await status("Mods off").count()) === 0, "the status bar does not warn");
    await nav(page, "Dashboard");
    await page.waitForSelector('.page-head:has-text("Dashboard")');
    expect((await page.locator('.notice:has-text("Mods are switched off")').count()) === 0, "neither does the dashboard");
    // A launch puts them in, the end of the game takes them out.
    await page.evaluate(() => window.__dcmmPreview.launchedWithMods());
    await status("Mods on").first().waitFor();
    await page.waitForFunction(() => !document.querySelector(".statusbar")?.textContent?.includes("Mods on when launched"));
    await page.evaluate(() => window.__dcmmPreview.tellRunning(false));
    await page.waitForFunction(() => document.querySelector(".statusbar")?.textContent?.includes("Mods on when launched from DCMM"));
    // Without the setting they are on for a start from Steam as well, at once.
    await settingsSection(page, "Game");
    await page.click('.toggle[aria-label="Mods only when launched from DCMM"]');
    await page.waitForFunction(() => document.querySelector('.toggle[aria-label="Load mods"]')?.getAttribute("aria-checked") === "true");
    expect(!(await load.isDisabled()), "the switch is the player's again");
  });

  // ---- groups of mods -------------------------------------------------------------------
  await page.context().close();
  page = await openApp(browser, "", problems);
  /** The groups of the active profile: each name with how many mods are in it. */
  const groupsNow = () => page.evaluate(() => window.__dcmmPreview.groups());
  const section = (name) => page.locator(`.mod-group[aria-label="${name}"]`);

  await check("groups: a mod goes into a new group from its menu, and Undo takes it out again", async () => {
    await toLibraryList(page);
    await page.selectOption('select[aria-label="Order"]', "groups");
    await page.waitForSelector('.group-tools:has-text("right-click a mod and choose Group")');
    expect((await page.locator(".group-head").count()) === 0, "without a group there are no headings");
    const name = (await page.locator(".mod-row .mod-name, .mod-row .row-name").first().innerText()).trim();
    await page.locator(".mod-row").first().click({ button: "right" });
    await page.click('.context-menu button:has-text("Group")');
    await page.waitForSelector(".modal .group-choice");
    expect(await page.locator('.modal-foot button:has-text("Save")').isDisabled(), "a new group needs a name");
    await page.fill('.modal input[aria-label="Name of a new group"]', "Announcers");
    await page.keyboard.press("Enter");
    await page.waitForSelector(".modal", { state: "detached" });
    await section("Announcers").locator(`.mod-row:has-text("${name}")`).waitFor();
    expect((await groupsNow()) === "Announcers:1", await groupsNow());
    expect((await page.locator('.group-head:has-text("In no group")').count()) === 1, "the others are listed below");
    await page.click('.toast button:has-text("Undo")');
    await page.waitForSelector(".group-head", { state: "detached" });
    expect((await groupsNow()) === "", "nothing is left of it");
  });

  await check("groups: several mods go in together, and one switch is for all of them", async () => {
    await page.click('.toolbar button:has-text("Select")');
    for (const i of [0, 1, 2]) await page.locator(".mod-row .row-select").nth(i).click();
    await page.click('.selection-bar button:has-text("Group")');
    await page.fill('.modal input[aria-label="Name of a new group"]', "Try these");
    await page.click('.modal-foot button:has-text("Save")');
    await page.waitForSelector(".modal", { state: "detached" });
    await page.click('.selection-bar button[aria-label="Leave selection mode"]');
    const group = section("Try these");
    expect((await group.locator(".mod-row").count()) === 3, "three mods in it");
    const all = group.locator('.group-actions button[role="switch"]');
    if ((await all.getAttribute("aria-checked")) === "true") {
      await all.click();
      await group.locator(':text("0 of 3 on")').waitFor();
    }
    await all.click();
    await group.locator(':text("3 of 3 on")').waitFor();
    await all.click();
    await group.locator(':text("0 of 3 on")').waitFor();
    expect((await page.locator(".mod-group .mod-row .toggle.on").count()) === (await page.evaluate(() => window.__dcmmPreview.enabledMods().length)), "the others stay as they were");
  });

  await check("groups: a mod is dragged into another group; its place in the load order stays", async () => {
    const order = () => page.evaluate(() => window.__dcmmPreview.loadOrder());
    const before = JSON.stringify(await order());
    // A message would lie over the row that is dragged.
    for (const close of await page.locator('.toast button[aria-label="Dismiss"]').all()) await close.click({ timeout: 2000 }).catch(() => {});
    await page.waitForSelector(".toast", { state: "detached", timeout: 15_000 });
    const loose = section("Mods in no group").locator(".mod-row").first();
    const name = (await loose.locator(".mod-name, .row-name").first().innerText()).trim();
    const from = await loose.locator(".drag-handle").boundingBox();
    const to = await section("Try these").locator(".group-head").boundingBox();
    await page.mouse.move(from.x + 6, from.y + 10);
    await page.mouse.down();
    await page.mouse.move(from.x + 8, from.y - 6, { steps: 4 });
    await page.waitForTimeout(120);
    await page.mouse.move(to.x + 60, to.y + 12, { steps: 15 });
    await page.waitForSelector('.mod-group.over[aria-label="Try these"]');
    await page.mouse.up();
    await section("Try these").locator(`.mod-row:has-text("${name}")`).waitFor();
    expect((await groupsNow()) === "Try these:4", await groupsNow());
    expect(JSON.stringify(await order()) === before, "the load order did not change");
    await page.waitForSelector('.toast:has-text("is in \\"Try these\\" now")');
  });

  await check("groups: they are renamed, put in order, folded, and one of a group can come at random", async () => {
    await page.click('.group-tools button:has-text("New group")');
    await page.fill('.modal input.input', "Sounds");
    await page.click('.modal-foot button:has-text("Create")');
    await section("Sounds").locator('.group-empty:has-text("Nothing in it yet.")').waitFor();
    await page.click('button[aria-label="Move Sounds up"]');
    await page.waitForFunction(() => document.querySelector(".mod-group")?.getAttribute("aria-label") === "Sounds");
    await page.click('button[aria-label="Rename Sounds"]');
    await page.fill('.modal input.input', "Voices");
    await page.keyboard.press("Enter");
    await section("Voices").waitFor();
    const group = section("Try these");
    await group.locator(".group-fold").click();
    await group.locator(".mod-row").first().waitFor({ state: "detached" });
    expect((await group.locator(".group-fold").getAttribute("aria-expanded")) === "false", "folded");
    await page.click('button[aria-label="One mod of Try these at random at every launch"]');
    await group.locator('.badge:has-text("One at random")').waitFor();
    expect((await group.locator('.group-actions button[role="switch"]').count()) === 0, "a group that is shuffled has no switch for all");
    await page.click('.group-tools button:has-text("Copy to another profile")');
    const profile = await page.locator(".modal select option").first().innerText();
    await page.click('.modal-foot button:has-text("Copy")');
    await page.waitForSelector(`.toast:has-text("has the same groups now")`);
    expect((await page.evaluate((n) => window.__dcmmPreview.groups(n), profile)) === "Voices:0 Try these:4", "the other profile has them");
    await page.click('button[aria-label="Remove the group Voices"]');
    await section("Voices").waitFor({ state: "detached" });
    // A search shows only the groups with something in them, and the order is remembered.
    await page.fill('input[aria-label="Search installed mods"]', "zzzz");
    await page.waitForSelector(':text("No mods match")');
    await page.fill('input[aria-label="Search installed mods"]', "");
    expect((await page.evaluate(() => localStorage.getItem("dcmm.library-order"))) === "groups", "listed like this next time");
    await page.selectOption('select[aria-label="Order"]', "load");
  });

  // ---- other mod sites
  const cardNames = () => page.locator(".mod-grid .mod-card .mod-name").allInnerTexts();
  /** The cards once a list with `n` of them is there and nothing is loading. */
  const cards = async (n) => {
    await page.waitForFunction((want) => !document.querySelector(".mod-grid.loading") && document.querySelectorAll(".mod-grid .mod-card").length === want, n);
    return cardNames();
  };


  page = await openApp(browser, "", problems);
  await check("mod sources: a site shows the addresses it uses before it is added, and its mods in the store after", async () => {
    await page.click('nav button:has-text("Mods Store")');
    await page.waitForSelector(".mod-grid .mod-card");
    expect((await page.locator('select[aria-label="Where the mods come from"]').count()) === 0, "with GameBanana alone there is nothing to choose");
    await openPart("Mod sources");
    await page.waitForSelector(".settings-section:has-text('You have not added any')");
    // An address without https:// is completed; one that is no source says why.
    await page.fill(".site-add input", "mods.nightmarket.example/other-game.json");
    await page.click('.site-add button:has-text("Look at it")');
    await page.waitForSelector('.toast:has-text("the site is for another game")');
    expect((await page.locator(".site-look").count()) === 0, "nothing to add then");
    meant("the site is for another game");
    await page.fill(".site-add input", "mods.nightmarket.example/source.json");
    await page.press(".site-add input", "Enter");
    await page.waitForSelector(".site-look");
    const looked = (await page.locator(".site-look").innerText()).replace(/\s+/g, " ");
    for (const part of ["Night Market", "mods.nightmarket.example", "files.nightmarket.example", "pictures.nightmarket.example", "Nobody checks what this site offers", "asks you before it installs"]) {
      expect(looked.includes(part), `before adding it says "${part}": ${looked}`);
    }
    expect((await page.locator(".site-list").count()) === 0, "looking adds nothing");
    await page.click('.site-look button:has-text("Add this source")');
    await page.waitForSelector('.site-row:has-text("30 mods")');
    expect((await page.locator(".site-look").count()) === 0 && (await page.inputValue(".site-add input")) === "", "the form is empty again");
    await page.click('.site-row button:has-text("Open in the store")');
    const names = await cards(24);
    expect(names[0] === "Rainy Night Coat" && names[1] === "Brass Lungs", `newest first: ${names.slice(0, 3)}`);
    expect((await page.locator('select[aria-label="Where the mods come from"] option').allInnerTexts()).join() === "GameBanana,Night Market", "both can be chosen");
    await page.waitForSelector('.page-head:has-text("Mods from Night Market, a source you added.")');
    await page.selectOption('select[aria-label="Where the mods come from"]', "");
    await page.waitForSelector('.page-head:has-text("on GameBanana")');
    await page.selectOption('select[aria-label="Where the mods come from"]', { label: "Night Market" });
    await cards(24);
  });

  await check("mod sources: search, category, hero, order and pages work on the site's list", async () => {
    await page.click('.pager button:has-text("Next")');
    expect((await cards(6)).length === 6 && (await page.locator(".pager").innerText()).includes("Page 2 of 2"), "30 mods are two pages");
    await page.fill('input[aria-label="Search Night Market"]', "coat rain");
    const coats = await cards(3);
    expect(coats.every((n) => n.startsWith("Rainy Night Coat")) && (await page.locator(".pager").innerText()).includes("Page 1 of 1"), `every word, also in tags, from the first page on: ${coats}`);
    await page.click('button[aria-label="Clear search"]');
    await page.selectOption('select[aria-label="Category"]', "Voice Lines");
    expect((await cards(3)).every((n) => n.startsWith("Brass Lungs")), "one category");
    await page.selectOption('select[aria-label="Category"]', "");
    await page.selectOption('select[aria-label="Hero"]', "Mo & Krill");
    expect((await cards(3)).every((n) => n.startsWith("Copper Kettle")), "one hero");
    await page.click('.toolbar button:has-text("Reset")');
    await cards(24);
    await page.selectOption('select[aria-label="Sort order"]', "name");
    await page.waitForFunction(() => document.querySelector(".mod-grid:not(.loading) .mod-name")?.textContent === "Brass Lungs");
    const names = await cards(24);
    expect(names.join() === [...names].sort((a, b) => a.localeCompare(b)).join(), `by name: ${names.slice(0, 4)}`);
    await page.fill('input[aria-label="Search Night Market"]', "nothing like it");
    await page.waitForSelector('.empty:has-text("Nothing found")');
    await page.click('.empty button:has-text("Show everything")');
    await cards(24);
  });

  await check("mod sources: pictures are veiled when the site calls a mod NSFW or does not say, and hidden ones are counted", async () => {
    const card = (name) => page.locator(`.mod-card:has(.mod-name:text-is("${name}"))`);
    expect((await card("Velvet Hook").locator(".mod-card-veil").innerText()).startsWith("NSFW\n"), "marked by the site");
    expect((await card("Window Seat").locator(".mod-card-veil").innerText()).includes("NSFW?"), "the site does not say");
    expect((await card("Rainy Night Coat").locator(".mod-card-veil").count()) === 0, "called harmless");
    await card("Window Seat").locator(".veil-show").click();
    await page.waitForFunction(() => document.querySelectorAll(".mod-card-veil").length === 1);
    await page.click('.nsfw-list button:has-text("NSFW Shown")');
    await page.click('[role="menuitemradio"]:has-text("NSFW Hidden")');
    await page.waitForFunction(() => document.querySelector(".pager")?.textContent?.includes("28 results · 1 left out"));
    await page.click('.nsfw-list button:has-text("NSFW Hidden")');
    await page.click('[role="menuitemradio"]:has-text("NSFW Only")');
    expect((await cards(1))[0] === "Velvet Hook", "only what is marked");
    await page.click('.toolbar button:has-text("Reset")');
    await cards(24);
  });

  await check("mod sources: DCMM asks before it installs from a site, until told not to", async () => {
    await page.click('.mod-card button[aria-label="Install Rainy Night Coat"]');
    const question = page.locator('.modal:has-text("Install from \\"Night Market\\"?")');
    await question.waitFor();
    const text = (await question.innerText()).replace(/\s+/g, " ");
    for (const part of ["Nobody checks what this site offers, neither GameBanana nor DCMM", '"Rainy Night Coat" (2.3 MB)', "files.nightmarket.example or mods.nightmarket.example", "only if you trust"]) expect(text.includes(part), `the question says "${part}": ${text}`);
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    await page.waitForTimeout(300);
    expect((await page.locator('.mod-card:has(.mod-name:text-is("Rainy Night Coat")) .flag:has-text("Installed")').count()) === 0 && (await page.locator('.toast:has-text("Downloading")').count()) === 0, "Cancel fetches nothing");
    // Yes for this one mod: the next one asks again.
    await page.click('.mod-card button[aria-label="Install Rainy Night Coat"]');
    await question.locator('.modal-foot button:has-text("Install")').click();
    await page.waitForSelector('.mod-card:has(.mod-name:text-is("Rainy Night Coat")) .flag:has-text("Installed")', { timeout: 20_000 });
    await page.click('.mod-card button[aria-label="Install Brass Lungs"]');
    await question.waitFor();
    await question.locator(".confirm-tick input").check();
    await question.locator('.modal-foot button:has-text("Install")').click();
    await page.waitForSelector('.site-head:has-text("You said DCMM need not ask")');
    await page.waitForSelector('.mod-card:has(.mod-name:text-is("Brass Lungs")) .flag:has-text("Installed")', { timeout: 20_000 });
    // From here on without a question, until the switch in Settings is on again.
    await page.click('.mod-card button[aria-label="Install Paper Lanterns"]');
    await page.waitForSelector('.mod-card:has(.mod-name:text-is("Paper Lanterns")) .flag:has-text("Installed")', { timeout: 20_000 });
    await page.click('nav button:has-text("Downloads")');
    await page.waitForSelector('.dl-row:has-text("rainy-night-coat.zip · from Night Market")');
    await page.click('nav button:has-text("Mods Store")');
    await page.click('.site-head button:has-text("Mod sources")');
    await page.click('.site-row button[role="switch"][aria-label="Ask before installing from Night Market"]');
    await page.waitForSelector('.site-row button[role="switch"][aria-label="Ask before installing from Night Market"][aria-checked="true"]');
    await page.click('.site-row button:has-text("Open in the store")');
    await cards(24);
    await page.waitForSelector('.site-head:has-text("DCMM asks before it installs a mod from here")');
  });

  await check("mod sources: a mod's page has its text without the code in it, its files and what changed", async () => {
    await page.click('.mod-card button[aria-label="Open Rainy Night Coat"]');
    await page.waitForSelector(".modal .gb-details");
    const rich = page.locator(".modal .rich").first();
    expect((await rich.locator("strong").first().innerText()) === "rainy nights" && (await rich.locator("li li").innerText()) === "even upside down" && (await rich.locator("table td").count()) === 4, "bold, lists and tables");
    expect((await rich.locator("script").count()) === 0 && (await rich.innerText()).includes('<script>alert("no")</script>'), "code in it is only text");
    const before = await page.evaluate(() => window.__dcmmPreview.openedLinks.length);
    await rich.locator('a:has-text("my page")').click();
    await page.waitForFunction((n) => window.__dcmmPreview.openedLinks.length > n, before);
    expect((await page.evaluate(() => window.__dcmmPreview.openedLinks.at(-1))) === "https://nightmarket.example/coat", "links open outside");
    const all = (await page.locator(".modal .gb-info").innerText()).replace(/\s+/g, " ");
    for (const part of ["by ivy · from Night Market", "v1.2", "rainy-night-coat.zip", "2.3 MB · checked against its SHA-256", "Installed", "the rain falls down now", "brass"]) expect(all.includes(part), `the page says "${part}": ${all.slice(0, 600)}`);
    // Its earlier versions are read when somebody wants them.
    await page.click('section[aria-label="Earlier versions"] button:has-text("Show them")');
    const versions = page.locator(".site-versions > li");
    await versions.nth(1).waitFor();
    expect((await versions.nth(0).innerText()).includes("Newest") && (await versions.nth(1).innerText()).includes("change 2"), "newest first, with what changed");
    await page.click('section[aria-label="Earlier versions"] button:has-text("Show more")');
    await versions.nth(2).waitFor();
    expect((await page.locator('section[aria-label="Earlier versions"] button').count()) === 0, "that is all of them");
    await page.click('.modal button:has-text("In your library")');
    await page.waitForSelector('.modal .source-line:has-text("From Night Market, a mod source you added: rainy-night-coat.zip")');
    await page.click('.modal-foot button:has-text("Its page")');
    await page.waitForSelector(".modal .gb-details .file-row");
    await page.click('.modal button[aria-label="Close"]');
    // Several files: the card opens the page, where each has a button.
    await page.click('.mod-card button[aria-label="Install Two Files"]');
    await page.waitForSelector(".modal .file-row");
    expect((await page.locator(".modal .file-row").count()) === 2, "both files are listed");
    await page.click('.modal button[aria-label="Close"]');
    // One that is listed and cannot be had.
    expect(await page.locator('.mod-card button[aria-label="Install Soft Souls HUD"]').isDisabled(), "not available");
  });

  await check("mod sources: in the library a mod names its site, and is fetched again from there", async () => {
    await page.click('nav button:has-text("Mods Library")');
    const card = page.locator('.mod-card:has(.mod-name:text-is("Rainy Night Coat"))');
    await card.locator('.flag:text-is("Night Market")').waitFor();
    await card.click({ button: "right" });
    await page.waitForSelector('.context-menu [role="menuitem"]:has-text("Reinstall")');
    expect(!(await page.locator('.context-menu [role="menuitem"]:has-text("Copy link")').isDisabled()), "it has a page on the web");
    await page.click('.context-menu [role="menuitem"]:has-text("Reinstall")');
    const question = page.locator('.modal:has-text("Reinstall \\"Rainy Night Coat\\"?")');
    await question.waitFor();
    const text = (await question.innerText()).replace(/\s+/g, " ");
    expect(text.includes("Nobody checks what this site offers") && text.includes("takes the place of the file you have"), `both are said: ${text}`);
    await question.locator('.modal-foot button:has-text("Reinstall")').click();
    await page.waitForSelector('.toast:has-text("Rainy Night Coat")');
    await page.waitForFunction(() => [...document.querySelectorAll(".toast")].some((t) => /(Installed|Updated|Reinstalled) "Rainy Night Coat"/.test(t.textContent ?? "")), null, { timeout: 20_000 });
    expect((await page.locator('.mod-card:has(.mod-name:text-is("Rainy Night Coat"))').count()) === 1, "still one mod");
  });

  await check("mod sources: a newer version is found with the other updates, asked about, and takes the old one's place", async () => {
    await page.evaluate(() => window.__dcmmPreview.siteNews());
    await page.click('nav button:has-text("Mods Library")');
    await page.click('button:has-text("Check for updates")');
    // Three mods of the site, and the one of GameBanana that has an update from the start.
    await page.waitForSelector('button:has-text("Update all (4)")');
    await page.click('button:has-text("Update all (4)")');
    const dialog = page.locator('.modal:has-text("Update mods")');
    const row = dialog.locator('.update-row:has-text("Rainy Night Coat")');
    expect((await row.innerText()).includes("rainy-night-coat.zip · v1.2") && (await row.innerText()).includes("rainy-night-coat.zip · v1.3"), await row.innerText());
    await row.locator('button:has-text("What\'s new")').click();
    await row.locator('.update-notes:has-text("the rain falls down now")').waitFor();
    await dialog.locator('button:has-text("Update 4 mods")').click();
    const question = page.locator('.modal:has-text("Update 3 mods from")');
    await question.waitFor();
    const text = (await question.innerText()).replace(/\s+/g, " ");
    for (const part of ['Update 3 mods from "Night Market"?', "Nobody checks what this site offers", '"Rainy Night Coat"', "Only the other one", "Do not ask again for mods from"]) expect(text.includes(part), `the question says "${part}": ${text}`);
    // Without the ones nobody checks: only the mod from GameBanana is fetched.
    await question.locator('button:has-text("Only the other one")').click();
    await page.waitForSelector('button:has-text("Update all (3)")', { timeout: 20_000 });
    // One by itself, from its page.
    await page.click('.mod-card .mod-name:text-is("Brass Lungs")');
    await page.click('.modal-foot button:has-text("Update")');
    const single = page.locator('.modal:has-text("Update \\"Brass Lungs\\" from \\"Night Market\\"?")');
    await single.waitFor();
    expect((await single.locator('button:has-text("Only the other")').count()) === 0, "there is no other one");
    await single.locator(".confirm-tick input").check();
    await single.locator('.modal-foot button:has-text("Update")').click();
    await page.waitForSelector('button:has-text("Update all (2)")', { timeout: 20_000 });
    await page.click('.modal button[aria-label="Close"]');
    // The site is trusted now: the rest comes without a question.
    await page.click('button:has-text("Update all (2)")');
    await dialog.locator('button:has-text("Update 2 mods")').click();
    await page.waitForSelector('button:has-text("Update all")', { state: "detached", timeout: 20_000 });
    expect((await page.locator('.mod-card:has(.flag:text-is("Night Market"))').count()) === 3, "still three mods");
    await page.click('.mod-card .mod-name:text-is("Rainy Night Coat")');
    await page.waitForSelector('.modal .badge:has-text("v1.3")');
    await page.click('.modal button[aria-label="Close"]');
  });

  await check("mod sources: switched off or removed, a site leaves the store, and its mods stay", async () => {
    await openPart("Mod sources");
    await page.click('.site-row button[role="switch"][aria-label="Switch Night Market off"]');
    await page.waitForSelector('.site-row:has-text("Off")');
    await page.click('nav button:has-text("Mods Store")');
    await page.waitForSelector('.page-head:has-text("on GameBanana")');
    await openPart("Mod sources");
    await page.click('.site-row button:has-text("Remove")');
    await page.waitForSelector('.modal:has-text("3 mods from it stay in your library")');
    await page.click('.modal-foot button:has-text("Remove")');
    await page.waitForSelector(".settings-section:has-text('You have not added any')");
    await page.click('nav button:has-text("Mods Library")');
    const card = page.locator('.mod-card:has(.mod-name:text-is("Rainy Night Coat"))');
    await card.click({ button: "right" });
    await page.click('.context-menu [role="menuitem"]:has-text("Reinstall")');
    await page.waitForSelector('.toast:has-text("is not among your mod sources any more")');
  });

  await check("mod sources: a list that cannot be read says why, and the one from before stays", async () => {
    await page.context().close();
    page = await openApp(browser, "?sites&sitefail", problems);
    await openPart("Mod sources");
    await page.locator('.site-row:has-text("Night Market") button:has-text("Read again")').click();
    await page.waitForSelector('.site-problem:has-text("answered with HTTP 503"):has-text("The list from before is still there.")');
    await page.locator('.site-row:has-text("Night Market") button:has-text("Open in the store")').click();
    await cards(24);
    await page.waitForSelector('.notice-warning:has-text("The site\'s list could not be read: mods.nightmarket.example answered with HTTP 503")');
    // A site that says nothing about NSFW is not simply empty when that is hidden.
    await page.selectOption('select[aria-label="Where the mods come from"]', { label: "Empty Stage" });
    await cards(4);
    await page.click('.nsfw-list button:has-text("NSFW Shown")');
    await page.click('[role="menuitemradio"]:has-text("NSFW Hidden")');
    await page.waitForSelector('.empty:has-text("4 mods left out because the site does not say whether they are NSFW")');
    meant("answered with HTTP 503");
  });

  await check("mod sources: a site that wants to use other addresses has to be looked at again", async () => {
    await page.context().close();
    page = await openApp(browser, "?sites&sitemoved", problems);
    await openPart("Mod sources");
    const row = page.locator('.site-row:has-text("Night Market")');
    await row.locator('button[role="switch"][aria-label="Ask before installing from Night Market"]').click();
    await row.locator('button[role="switch"][aria-checked="false"]').waitFor();
    await row.locator('button:has-text("Read again")').click();
    await row.locator('.site-problem:has-text("The site uses other web addresses now")').waitFor();
    await row.locator('button:has-text("Look at it again")').click();
    await page.waitForSelector('.site-look:has-text("cdn.elsewhere.example")');
    await page.click('.site-look button:has-text("Take over what is new")');
    await row.locator('.site-problem').waitFor({ state: "detached" });
    // Other addresses are another question of trust.
    await row.locator('button[role="switch"][aria-label="Ask before installing from Night Market"][aria-checked="true"]').waitFor();
    meant("The site uses other web addresses now");
  });
  await check("mod sources: the parts an author offers are chosen, installed and changed", async () => {
    await page.context().close();
    page = await openApp(browser, "?sites", problems);
    await openPart("Mod sources");
    await page.locator('.site-row:has-text("Night Market") button:has-text("Open in the store")').click();
    await page.click('.mod-card .mod-name:text-is("Lamplighter")');
    const parts = page.locator(".site-parts");
    await parts.waitFor();
    const text = (await parts.innerText()).replace(/\s+/g, " ");
    for (const part of ["Always with it: The coat", "Light choose 1", "Extras up to 2", "lamplighter.zip · 7.7 MB"]) expect(text.includes(part), `"${part}" in ${text}`);
    const tick = (label) => parts.locator(`label:has-text("${label}") input`);
    expect((await tick("Warm light").isChecked()) && !(await tick("Hat").isChecked()), "the author's own choice comes first");
    await tick("Cold light").check();
    await tick("Hat").check();
    await parts.locator(':text("lamplighter.zip and lamplighter-extras.zip")').waitFor();
    // Two of three extras are allowed.
    await tick("Cane").check();
    await tick("Scarf").click();
    expect(!(await tick("Scarf").isChecked()), "a third extra is not taken");
    await tick("Cane").uncheck();
    await parts.locator('button:has-text("Install")').click();
    await page.click('.modal:has-text("Install from") .modal-foot button:has-text("Install")');
    await parts.locator('.badge:has-text("In use")').waitFor({ timeout: 20_000 });
    const used = () => page.evaluate(() => window.__dcmmPreview.unitsOf("Lamplighter"));
    expect((await used()) === "base/coat.vpk cold/light.vpk hat.vpk", await used());
    // Another choice from the files that are there: nothing is downloaded.
    await tick("Warm light").check();
    await tick("Hat").uncheck();
    await parts.locator(':text("All files for it are in your library.")').waitFor();
    await parts.locator('button:has-text("Use these parts")').click();
    await page.waitForSelector('.toast:has-text("uses other parts now")');
    await parts.locator('.badge:has-text("In use")').waitFor();
    expect((await used()) === "base/coat.vpk warm/light.vpk", await used());
    await page.click('.modal button[aria-label="Close"]');
  });

  await check("mod sources: a button on a website leads to a mod, and to its source first", async () => {
    const follow = (link) => page.evaluate((l) => window.__dcmmPreview.followLink(l), link);
    const url = "https://mods.nightmarket.example/source.json";
    const wanted = { site: "a1b2c3d4e5f60718", listing: "night-market-10", file: "hat" };
    await nav(page, "Dashboard");
    await follow({ kind: "source", url, wanted });
    await page.waitForSelector('.modal .file-row.meant:has-text("two-files-hat.rar")');
    await page.click('.modal button[aria-label="Close"]');
    // Removed, it has to be looked at and added first; then the mod opens.
    await openPart("Mod sources");
    await page.locator('.site-row:has-text("Night Market") button:has-text("Remove")').click();
    await page.click('.modal-foot button:has-text("Remove")');
    await nav(page, "Dashboard");
    await follow({ kind: "source", url, wanted });
    await page.waitForSelector('.site-look:has-text("Night Market")');
    await page.click('.site-look button:has-text("Add this source")');
    await page.waitForSelector('.modal .file-row.meant:has-text("two-files-hat.rar")');
    await page.click('.modal button[aria-label="Close"]');
    // One that is switched off says so, and a link to a source alone opens it in the store.
    await openPart("Mod sources");
    await page.click('.site-row button[role="switch"][aria-label="Switch Night Market off"]');
    await page.waitForSelector('.site-row button[role="switch"][aria-label="Switch Night Market on"]');
    await follow({ kind: "source", url, wanted });
    await page.waitForSelector('.toast:has-text("is switched off. Switch it on, then use the link again.")');
    await page.click('.site-row button[role="switch"][aria-label="Switch Night Market on"]');
    await page.waitForSelector('.site-row button[role="switch"][aria-label="Switch Night Market off"]');
    await follow({ kind: "source", url, wanted: null });
    await page.waitForSelector('.page-head:has-text("Mods from Night Market")');
  });
  await page.context().close();

  // ---- plugins --------------------------------------------------------------

  await check("plugins: off until somebody wants them, and added only after a look", async () => {
    page = await openApp(browser, "", problems);
    await openPart("Plugins");
    expect((await page.locator('button:has-text("Look at a plugin")').count()) === 0, "nothing to add while they are off");
    await page.click('button[role="switch"][aria-label="Run plugins"]');
    await page.waitForSelector('.settings-section:has-text("There are none yet.")');
    const pick = async (path) => {
      await page.evaluate((p) => (window.__dcmmNextPick = [p]), path);
      await page.click('button:has-text("Look at a plugin")');
    };
    await pick("/x/holiday-photos.zip");
    await page.waitForSelector('.toast:has-text("there is no manifest.json in it")');
    meant("there is no manifest.json in it");
    await pick("/x/souls-diary.zip");
    const look = page.locator('section[aria-label="The plugin you looked at"]');
    await look.waitFor();
    const text = (await look.innerText()).replace(/\s+/g, " ");
    for (const part of ["Souls Diary", "Version 1.0.0 · by ivy", "Switch mods on and off, and change the profile", "Add mods it makes; DCMM asks you about each one", "Read Deadlock's own files of this kind: tables of heroes and items (.vdata_c)", "Exchange data with api.ivy.example, also what it sees of your mods", "nobody has checked it"]) expect(text.includes(part), `the look says "${part}": ${text}`);
    expect((await page.locator('nav button:has-text("Souls Diary")').count()) === 0, "a look adds nothing");
    await look.locator('button:has-text("Cancel")').click();
    await look.waitFor({ state: "detached" });
    await pick("/x/souls-diary.zip");
    await look.locator('button:has-text("Add this plugin")').click();
    await page.waitForSelector('.toast:has-text(\'"Souls Diary" was added\')');
    await look.waitFor({ state: "detached" });
    await page.waitForSelector('nav button:has-text("Souls Diary")');
  });

  await check("plugins: a page sees the mods, and does what it was allowed to", async () => {
    await page.click('nav button:has-text("Souls Diary")');
    await page.waitForSelector('.plugin-head:has-text("1.0.0 · by ivy · a plugin, not part of DCMM")');
    const frame = page.frameLocator('iframe[title="Souls Diary"]');
    await frame.locator('#mods li:text-is("Neon Infernus")').waitFor();
    const lines = frame.locator("#log");
    const says = async (part) => lines.filter({ hasText: part }).waitFor();
    await says("theme dark");
    // What it keeps for itself.
    const note = frame.locator('input[name="note"]');
    const press = (what) => frame.locator(`button[data-do="${what}"]`).click();
    await note.fill("Two wins");
    await press("save");
    await page.waitForSelector('.toast:has-text("Souls Diary: saved")');
    await page.waitForTimeout(100);
    expect((await note.inputValue()) === "", "the plugin emptied the field");
    await page.click('.plugin-head button:has-text("Reload")');
    await frame.locator('#mods li:text-is("Neon Infernus")').waitFor();
    expect((await note.inputValue()) === "Two wins", "the note is there after a new start");
    // A switch, which the page hears about itself. What was typed meanwhile stays.
    await note.fill("Two wins and a");
    await press("off");
    await says("switch: null");
    // It is told what happened, not only that something did.
    await says("mods +0 -0 on  off Neon Infernus");
    await frame.locator('#mods li:text-is("Neon Infernus")').waitFor({ state: "detached" });
    expect((await note.inputValue()) === "Two wins and a", "the text in the field stays when the page is shown again");
    await frame.locator('input[name="late"]').check();
    await says("late true true");
    // A mod is added only after the question.
    await press("make");
    const question = page.locator('.modal:has-text("Add a mod?")');
    await question.waitFor();
    expect((await question.innerText()).includes('The plugin "Souls Diary" made a mod, "Diary Cover" (7 B)'), await question.innerText());
    await question.locator('button:has-text("Cancel")').click();
    await says("make: false");
    // Another question right away is not put in front of anybody.
    await press("make");
    await says("make refused: one at a time; wait a moment");
    await page.waitForTimeout(3_100);
    await press("make");
    await question.locator('.modal-foot button:has-text("Add")').click();
    await says("make: true");
    await says("mods +1 -0");
    await frame.locator('#mods li:text-is("Diary Cover")').waitFor();
    // The game's own files: of the kind it named, and no other.
    await press("game");
    await says('tables: ["scripts/heroes.vdata_c","scripts/abilities.vdata_c"]');
    await says('a table: "the bytes of scripts/heroes.vdata_c"');
    await says("a sound refused: this is not one of the kinds of game files the plugin named");
    // Hosts: its own, and no other.
    await press("ask");
    await says('own host: {"status":200,"type":"application/json"');
    await says("other host refused: https://elsewhere.example is not one of the hosts the plugin named");
    // A link opens after a question that shows it whole.
    await page.waitForTimeout(3_100);
    await frame.locator('a:has-text("Website")').click();
    await page.waitForSelector('.modal:has-text("wants to open https://ivy.example/diary")');
    await page.click('.modal-foot button:has-text("Cancel")');
    meant("plugins: souls-diary asked for");
  });

  await check("plugins: one that may goes on behind the other pages, the others start anew", async () => {
    const frame = page.frameLocator('iframe[title="Souls Diary"]');
    await page.click('nav button:has-text("Dashboard")');
    await page.waitForSelector("main.page");
    expect(!(await page.locator(".plugin-stage").isVisible()), "its page is closed");
    await page.evaluate(() => window.__dcmmPreview.tellRunning(true));
    await page.click('nav button:has-text("Souls Diary")');
    // It heard of the game while its page was closed.
    await frame.locator("#log").filter({ hasText: /hidden\s+game true\s+shown/ }).waitFor();
    await page.evaluate(() => window.__dcmmPreview.tellRunning(false));
    await frame.locator("#log").filter({ hasText: "game false" }).waitFor();
    // A download on another page is told in its states, and the mod it brings.
    await nav(page, "Mods Store");
    const name = await installPlainFile(page);
    await page.click('nav button:has-text("Souls Diary")');
    await frame.locator("#log").filter({ hasText: `download ${name} done` }).waitFor({ timeout: 40_000 });
    await frame.locator("#log").filter({ hasText: /mods \+1 -0/ }).waitFor();
  });

  await check("plugins: what one was not allowed, it does not get", async () => {
    await openPart("Plugins");
    await page.evaluate(() => (window.__dcmmNextPick = ["/x/nosy.zip"]));
    await page.click('button:has-text("Look at a plugin")');
    const look = page.locator('section[aria-label="The plugin you looked at"]');
    await look.filter({ hasText: "Nothing but showing its page and remembering things for itself." }).waitFor();
    await look.locator('button:has-text("Add this plugin")').click();
    await page.click('nav button:has-text("Nosy")');
    const lines = page.frameLocator('iframe[title="Nosy"]').locator("#log");
    await lines.filter({ hasText: "150 at once" }).waitFor({ timeout: 15_000 });
    const log = await lines.innerText();
    expect(!log.includes("GOT IT"), log);
    // Its page has only what can do no harm.
    const got = await page.frameLocator('iframe[title="Nosy"]').locator("#plugin").evaluate((root) => ({
      others: root.querySelectorAll("script, style, iframe, form, svg a, [href], [action], [ping], [target], [formaction], [type=submit], [type=password]").length,
      acts: [...root.querySelectorAll("*")].flatMap((e) => [...e.attributes]).filter((a) => /^on|javascript:/i.test(a.name + a.value)).length,
      pictures: [...root.querySelectorAll("img")].map((i) => i.getAttribute("src")).join(),
      named: root.querySelectorAll("img[name]").length,
      links: [...root.querySelectorAll("[data-href]")].map((a) => a.id).join(),
      secret: root.querySelector("#secret").type,
    }));
    expect(got.others === 0 && got.acts === 0 && got.named === 0 && got.links === "web" && got.secret === "text" && !got.pictures.includes("example.com"), JSON.stringify(got));
    for (const part of ['mods: its manifest does not ask for "library.read"', 'switch: its manifest does not ask for "library.change"', 'game: its manifest does not ask for "game"', "fetch: it named no hosts", "file: only files of its package can be read", 'add: its manifest does not ask for "mods.add"', 'constructor: DCMM knows no "constructor"', "refused, it asks too often"]) expect(log.includes(part), `"${part}" in ${log}`);
    // One that never stops talking is stopped, and DCMM goes on.
    await page.frameLocator('iframe[title="Nosy"]').locator('button[data-do="flood"]').click();
    await page.frameLocator('iframe[title="Nosy"]').locator('.stopped:has-text("it sends more than DCMM can take")').waitFor();
    // Without "background" it ends when its page is closed.
    await page.click('nav button:has-text("Dashboard")');
    await page.waitForSelector('iframe[title="Nosy"]', { state: "detached" });
    expect((await page.locator('iframe[title="Souls Diary"]').count()) === 1, "the other one goes on");
    meant("plugins: nosy asked for", "plugins: nosy:");
  });

  await check("plugins: a newer version shows what it wants more, and removing asks first", async () => {
    await openPart("Plugins");
    await page.evaluate(() => (window.__dcmmNextPick = ["/x/souls-diary-2.zip"]));
    await page.click('button:has-text("Look at a plugin")');
    const look = page.locator('section[aria-label="The plugin you looked at"]');
    await look.filter({ hasText: "You have version 1.0.0. This one takes its place" }).waitFor();
    await look.locator('li:has-text("Exchange data with api.ivy.example and ads.example"):has(.badge:has-text("New"))').waitFor();
    expect((await look.locator(".badge").count()) === 1, "only the hosts are new");
    await look.locator('button:has-text("Change to 2.0.0")').click();
    await page.waitForSelector('.toast:has-text("is now version 2.0.0")');
    const row = page.locator('ul[aria-label="Your plugins"] li.site-row:has-text("Souls Diary")');
    await row.filter({ hasText: "Version 2.0.0" }).waitFor();
    // Switched off, it does not run and has no place in the menu.
    await row.locator('button[role="switch"][aria-label="Switch Souls Diary off"]').click();
    await page.waitForSelector('nav button:has-text("Souls Diary")', { state: "detached" });
    await page.waitForSelector('iframe[title="Souls Diary"]', { state: "detached" });
    await row.locator('button:has-text("Remove")').click();
    await page.waitForSelector('.modal:has-text("Your mods stay as they are.")');
    await page.click('.modal-foot button:has-text("Remove")');
    await row.waitFor({ state: "detached" });
    // The switch for all of them.
    await page.click('button[role="switch"][aria-label="Run plugins"]');
    await page.waitForSelector('nav button:has-text("Nosy")', { state: "detached" });
    expect((await page.locator("iframe.plugin-frame").count()) === 0, "nothing runs any more");
  });
  await page.context().close();

  // ---- what GameBanana's scan says --------------------------------------------

  await check("scans: a mod shows up once its scan is known, and one with a finding is left out", async () => {
    page = await openApp(browser, "?scans", problems);
    await nav(page, "Mods Store");
    await page.waitForSelector(".mod-grid .card-found");
    const places = await page.locator(".mod-grid > *").count();
    const left = page.locator(".card-found");
    expect((await left.innerText()).includes('GameBanana\'s virus scan found something in a file of this mod ("infected").'), await left.innerText());
    expect((await left.locator("img").count()) === 0, "nothing of the mod is shown");
    await page.waitForSelector('.mod-card .flag-warning[title="GameBanana has not finished scanning a file of this mod"]:has-text("Not scanned yet")');
    await page.waitForSelector('.mod-card .flag-warning[title*="Archive extraction failed (corrupt or password-protected)"]:has-text("Not scanned")');
    // The others say it quietly.
    expect((await page.locator(".mod-card .mod-scanned").count()) >= places - 4, "the mods that passed have the sign");
    await left.locator('button:has-text("Show it anyway")').click();
    const card = page.locator('.mod-card:has(.flag-danger:text-is("Virus found"))');
    await card.waitFor();
    expect(await card.locator(".card-action").isDisabled(), "it cannot be installed from its card");
    await card.locator(".mod-name").click();
    await page.waitForSelector('.file-row .scan-danger:has-text("Virus found")');
    await page.waitForSelector('.file-row .badge:has-text("Not downloaded")');
    expect((await page.locator('.file-row:not(.archived) button:has-text("Install")').count()) === 0, "nor from its page");
    await page.click('.modal button[aria-label="Close"]');
  });

  await check("scans: a file without a result is downloaded only after a question", async () => {
    const card = page.locator('.mod-card:has(.flag-warning:text-is("Not scanned yet"))');
    await card.locator(".mod-name").click();
    const row = page.locator(".file-row:not(.archived)").first();
    await row.locator('.scan-warning:has-text("Not scanned yet")').waitFor();
    await row.locator('button:has-text("Install")').click();
    const question = page.locator('.modal:has-text("Download a file that was not scanned?")');
    await question.waitFor();
    const text = (await question.innerText()).replace(/\s+/g, " ");
    for (const part of ["GameBanana has not finished scanning this file", "It is usually done within minutes.", "DCMM never runs anything from a mod"]) expect(text.includes(part), `the question says "${part}": ${text}`);
    await question.locator('button:has-text("Cancel")').click();
    await question.waitFor({ state: "detached" });
    expect((await row.locator('button:has-text("Install")').count()) === 1, "nothing was downloaded");
    await row.locator('button:has-text("Install")').click();
    await question.locator('button:has-text("Download anyway")').click();
    await row.locator('.badge:has-text("Installed")').waitFor({ timeout: 20_000 });
    await page.click('.modal button[aria-label="Close"]');
  });

  await check("scans: a download that was stopped for it says so, and can go on", async () => {
    // Asked for without the window's question, like the mods of a shared profile.
    const stopped = page.locator('.dl-row:has(.dl-error:has-text("says nothing good or bad about this file"))');
    await page.evaluate(() => window.__dcmmPreview.downloadUnasked(2));
    await nav(page, "Downloads");
    await stopped.waitFor();
    await stopped.locator('button:has-text("Retry")').click();
    await page.waitForTimeout(300);
    await stopped.locator('button:has-text("Download anyway")').click();
    await stopped.waitFor({ state: "detached" });
  });
  await page.context().close();
} finally {
  await browser.close();
  stopPreview();
}

console.log(`\n${passed} passed, ${problems.length} problem(s)`);
for (const problem of problems) console.log(`  ${problem}`);
process.exit(problems.length ? 1 : 0);
