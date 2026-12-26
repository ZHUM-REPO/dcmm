// A look at every page, by numbers: can all text be read in every theme that
// comes with DCMM, does anything stick out at the smallest window and the
// largest size of text, and does every control have a name for a screen reader?
//
//   node tests/ui/looks.mjs                      everything, some four minutes
//   node tests/ui/looks.mjs themes [name] ...    the contrast only, in these themes
//   node tests/ui/looks.mjs sizes [640x400] ...  the sizes only
//   node tests/ui/looks.mjs seasons              the contrast in the colors of the five seasons
//
// Like checks.mjs it wants a built app (npm run build).
import { launchBrowser, openApp, startPreview } from "./lib.mjs";

const [part = "all", ...chosen] = process.argv.slice(2);
// The smallest window, the same at 120 % and at 160 %, the largest size there is.
const SIZES = part === "sizes" && chosen.length > 0 ? chosen : ["1024x640", "853x533", "640x400"];

/** WCAG's contrast of every text that can be seen, for those below 4.5 to 1 (3 for large ones). */
function poorContrast() {
  const parse = (color) => {
    const rgb = color.match(/^rgba?\(([^)]+)\)/);
    if (rgb) {
      const [r, g, b, a = 1] = rgb[1].split(/[ ,/]+/).filter(Boolean).map(Number);
      return [r, g, b, a];
    }
    const srgb = color.match(/^color\(srgb ([\d.e-]+) ([\d.e-]+) ([\d.e-]+)(?: \/ ([\d.e-]+))?\)/);
    return srgb ? [srgb[1] * 255, srgb[2] * 255, srgb[3] * 255, srgb[4] === undefined ? 1 : Number(srgb[4])] : [0, 0, 0, 0];
  };
  const over = (top, under) => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3])).concat(1);
  const light = (color) => {
    const [r, g, b] = color.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const found = [];
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = texts.nextNode(); node; node = texts.nextNode()) {
    const el = node.parentElement;
    const text = node.textContent.trim();
    if (!text || !el || ["SCRIPT", "STYLE", "OPTION"].includes(el.tagName)) continue;
    const box = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (box.width < 2 || box.height < 2 || box.bottom < 0 || box.top > innerHeight || style.visibility === "hidden") continue;
    // On a picture nobody knows what is below; what is switched off may be faint.
    if (el.closest(".thumb, .banner, .featured, canvas, .wrapped, [disabled], [aria-disabled=true]")) continue;
    const layers = [];
    let faded = 1;
    let picture = false;
    for (let e = el; e; e = e.parentElement) {
      const s = getComputedStyle(e);
      faded *= Number(s.opacity);
      if (s.backgroundImage !== "none" && !s.backgroundImage.startsWith("linear-gradient(rgba(0, 0, 0, 0)")) picture = true;
      const ground = parse(s.backgroundColor);
      if (ground[3] > 0) layers.push(ground);
      if (ground[3] >= 0.999) break;
    }
    if (picture || faded === 0) continue;
    const under = layers.reverse().reduce((below, layer) => over(layer, below), [255, 255, 255, 1]);
    const ink = parse(style.color);
    ink[3] *= faded;
    const [a, b] = [light(over(ink, under)), light(under)];
    const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    const size = Number.parseFloat(style.fontSize);
    const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
    if (ratio < (large ? 3 : 4.45)) found.push(`${el.tagName.toLowerCase()}.${String(el.className.baseVal ?? el.className).split(" ").slice(0, 3).join(".")} "${text.slice(0, 30)}" ${ratio.toFixed(2)}`);
  }
  return [...new Set(found)];
}

/** What reaches past the right edge of the page, or of the dialog on top. */
function sticksOut() {
  const main = document.querySelector("main.page");
  const dialog = [...document.querySelectorAll(".modal")].at(-1);
  const roots = dialog
    ? [[dialog, dialog.getBoundingClientRect().right]]
    : [
        [main, main.getBoundingClientRect().left + main.clientWidth],
        [document.querySelector(".titlebar"), innerWidth],
        [document.querySelector(".statusbar"), innerWidth],
      ];
  const found = new Set();
  if (!dialog && main.scrollWidth > main.clientWidth + 1) found.add(`the page is ${main.scrollWidth} wide in ${main.clientWidth}`);
  for (const [root, edge] of roots) {
    if (!root) continue;
    for (const el of root.querySelectorAll("button, a, input, select, textarea, h1, h2, h3, p, span, td, th, img, label, dt, dd")) {
      const box = el.getBoundingClientRect();
      if (box.width === 0 || box.height === 0 || box.right <= edge + 1) continue;
      let reachable = false;
      for (let e = el.parentElement; e && e !== root; e = e.parentElement) {
        const s = getComputedStyle(e);
        // It can be scrolled to, ends in an ellipsis, or is a row of cards.
        if (["auto", "scroll"].includes(s.overflowX) || s.textOverflow === "ellipsis" || e.matches(".thumb, .banner, .featured, [class*=shelf]")) reachable = true;
      }
      if (!reachable) found.add(`${el.tagName.toLowerCase()}.${String(el.className.baseVal ?? el.className).split(" ").slice(0, 2).join(".")} "${(el.textContent || el.getAttribute("aria-label") || "").trim().slice(0, 24)}" by ${Math.round(box.right - edge)}`);
    }
  }
  return [...found].slice(0, 6);
}

/** Controls that a screen reader could only call "button". */
function nameless() {
  const found = new Set();
  for (const el of document.querySelectorAll("button, a[href], input, select, textarea, [role=button], [role=tab], [role=switch], [role=slider]")) {
    const box = el.getBoundingClientRect();
    if (!box.width || !box.height) continue;
    const field = el.matches("input, select, textarea");
    const named =
      ["aria-label", "title", "placeholder"].some((a) => el.getAttribute(a)) ||
      (el.getAttribute("aria-labelledby") ?? "").split(" ").some((id) => document.getElementById(id)?.textContent.trim()) ||
      (field ? [...(el.labels ?? [])].some((l) => l.textContent.trim()) : el.textContent.trim() || [...el.querySelectorAll("img")].some((i) => i.alt));
    if (!named) found.add(`${el.tagName.toLowerCase()}.${String(el.className).split(" ").slice(0, 3).join(".")}`);
  }
  return [...found];
}

const browser = await launchBrowser();
const stop = await startPreview();
let faults = 0;

/** Every page, the parts of the settings, and a dialog of most kinds. */
async function everywhere(page, look) {
  const open = (name) => page.locator(`.nav-item[aria-label="${name}"]`).evaluate((e) => e.click());
  const at = async (where) => {
    await page.waitForTimeout(400);
    await look(where);
  };
  const dialog = async (where, button) => {
    await button.first().evaluate((e) => e.click());
    await page.waitForSelector(".modal", { timeout: 5000 });
    await at(where);
    while (await page.locator(".modal").count()) {
      await page.keyboard.press("Escape");
      await page.waitForTimeout(250);
    }
  };
  const button = (text) => page.locator("main.page button", { hasText: text });
  const tab = async (name, label) => {
    await page.locator("main.page [role=tab]", { hasText: label }).first().evaluate((e) => e.click());
    await at(`${name} > ${label}`);
  };
  const pages = (await page.locator(".nav .nav-item").evaluateAll((list) => list.map((e) => e.getAttribute("aria-label")))).filter((name) => name !== "Settings");
  for (const name of pages) {
    await open(name);
    await at(name);
    if (name === "Mods Library") {
      for (const text of ["Find a broken mod", "Inspect a VPK", "Update all"]) await dialog(`${name} > ${text}`, button(text));
      await dialog(`${name} > a mod`, page.locator(".mod-card-open, .row-name"));
    }
    if (name === "Mods Store") await dialog(`${name} > a mod`, page.locator(".mod-card-open"));
    if (name === "Hero Skins") {
      await dialog(`${name} > a hero`, button("Haze"));
      await dialog(`${name} > Shuffle`, button("Shuffle"));
    }
    if (name === "Server Browser") {
      await tab(name, "Community servers");
      await dialog(`${name} > Join`, page.locator(".server-row", { hasText: "Hero wars" }).locator("button", { hasText: "Join" }));
      await tab(name, "Your list");
      await dialog(`${name} > Add server`, button("Add server"));
    }
    if (name === "Stats") for (const label of ["Party", "Live match"]) await tab(name, label);
  }
  await open("Settings");
  await page.waitForSelector(".settings-nav-item");
  for (const label of (await page.locator(".settings-nav-item").allInnerTexts()).map((t) => t.trim())) {
    await page.locator(`.settings-nav-item:text-is("${label}")`).evaluate((e) => e.click());
    await at(`Settings > ${label}`);
    if (label === "Application") {
      await button("Go through the setup again").evaluate((e) => e.click());
      for (let step = 1; step <= 7; step += 1) {
        await at(`Setup, step ${step}`);
        if (step < 7) await page.locator(".modal button", { hasText: "Next" }).evaluate((e) => e.click());
      }
      await page.keyboard.press("Escape");
      await page.waitForSelector(".modal", { state: "detached" });
    }
  }
}

/** A few pages and the window of each season, in its colors. */
async function seasons(browser) {
  const DAYS = { Halloween: "2026-10-20", Christmas: "2026-12-10", "New Year": "2026-12-29", "Lunar New Year": "2027-02-06", Easter: "2027-03-20" };
  for (const theme of ["nocturne", "newsprint"]) {
    for (const [name, day] of Object.entries(DAYS)) {
      const page = await openApp(browser, `?date=${day}&theme=${theme}`, []);
      const look = async (where) => {
        await page.waitForTimeout(400);
        say(`${name} on ${theme}, ${where}`, "hard to read", await page.evaluate(poorContrast));
      };
      await page.locator(".notice button", { hasText: "Dress up" }).click();
      for (const label of ["Dashboard", "Mods Library", "Mods Store", "Stats", "Settings"]) {
        await page.locator(`.nav-item[aria-label="${label}"]`).evaluate((e) => e.click());
        await look(label);
      }
      await page.locator(".season-status").click();
      await page.waitForSelector(".game");
      await look("its window");
      say(`${name} on ${theme}`, "without a name", await page.evaluate(nameless));
      await page.setViewportSize({ width: 640, height: 400 });
      await page.waitForTimeout(300);
      say(`${name}, its window at 640x400`, "sticks out", await page.evaluate(sticksOut));
      await page.context().close();
    }
    console.log(`the seasons on ${theme}: looked at`);
  }
}

const say = (where, what, list) => {
  if (list.length === 0) return;
  faults += list.length;
  console.log(`${where}: ${what}\n   ${list.join("\n   ")}`);
};

try {
  if (part === "all" || part === "seasons") await seasons(browser);
  if (part === "all" || part === "themes") {
    const page = await openApp(browser, "", []);
    await page.setViewportSize({ width: 1280, height: 900 });
    const toThemes = async () => {
      await page.locator('.nav-item[aria-label="Settings"]').evaluate((e) => e.click());
      await page.locator('.settings-nav-item:text-is("Themes")').evaluate((e) => e.click());
      await page.waitForSelector(".theme-card");
    };
    await toThemes();
    const names = (await page.locator(".theme-card .theme-name").allInnerTexts()).map((t) => t.split("\n")[0].trim());
    for (const [i, name] of names.entries()) {
      if (part === "themes" && chosen.length > 0 && !chosen.includes(name)) continue;
      await toThemes();
      await page.locator(".theme-card .theme-pick").nth(i).evaluate((e) => e.click());
      await everywhere(page, async (where) => {
        say(`${name}, ${where}`, "hard to read", await page.evaluate(poorContrast));
        if (i === 0) say(where, "without a name", await page.evaluate(nameless));
      });
      console.log(`${name}: looked at`);
    }
    await page.close();
  }
  if (part === "all" || part === "sizes") {
    for (const size of SIZES) {
      const [width, height] = size.split("x").map(Number);
      const page = await openApp(browser, "", []);
      await page.setViewportSize({ width, height });
      await everywhere(page, async (where) => say(`${size}, ${where}`, "sticks out", await page.evaluate(sticksOut)));
      console.log(`${size}: looked at`);
      await page.close();
    }
  }
  console.log(faults === 0 ? "nothing found" : `${faults} fault(s)`);
} finally {
  await browser.close();
  stop();
}
process.exitCode = faults === 0 ? 0 : 1;
