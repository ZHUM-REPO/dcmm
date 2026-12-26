// A monkey at the window: clicks, types and switches at random, with a stand-in
// backend that is slow and fails every so often. Nothing it does may leave a
// page that has crashed, an error nobody caught, or a window that is wider than
// its frame.
//
//   node tests/ui/monkey.mjs [seeds] [steps]     3 seeds, 250 steps each
//   MONKEY_SEED=7 node tests/ui/monkey.mjs       only this one, to see it again
//   MONKEY_SIZE=1024x640                         in the smallest window
//   MONKEY_QUERY="date=2026-12-27"               with more of the stand-in's switches
//
// Like checks.mjs it wants a built app (npm run build).
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { launchBrowser, openApp, startPreview } from "./lib.mjs";

const seeds = process.env.MONKEY_SEED ? [Number(process.env.MONKEY_SEED)] : Array.from({ length: Number(process.argv[2] ?? 3) }, (_, i) => i + 1);
const steps = Number(process.argv[3] ?? 250);
const flaky = process.env.MONKEY_FLAKY ?? "12";
const query = process.env.MONKEY_QUERY ? `&${process.env.MONKEY_QUERY}` : "";
const pictures = resolve(import.meta.dirname, "failures");

/** The same dice for the same seed. */
function dice(seed) {
  let state = seed * 48271;
  return (below) => {
    state = (state * 16807) % 2147483647;
    return Math.floor((state / 2147483647) * below);
  };
}

const TEXTS = ["a", "Haze", "  ", "<b>&\"'", "0", "-1", "99999999999", "https://gamebanana.com/mods/1", "ümläut 日本語", "x".repeat(300)];

/** What can be used right now: in the dialog on top, if there is one. */
const usable = (page) =>
  page.evaluate(() => {
    const layers = [...document.querySelectorAll(".modal, [role=dialog], [role=menu]")];
    const root = layers.at(-1) ?? document.body;
    const all = [...root.querySelectorAll('button, a[href], input, select, textarea, [role="button"], [role="tab"], [role="menuitem"], summary, th')];
    const seen = all.filter((e) => {
      const box = e.getBoundingClientRect();
      return box.width > 2 && box.height > 2 && !e.disabled && e.getAttribute("aria-disabled") !== "true" && getComputedStyle(e).visibility !== "hidden";
    });
    document.querySelectorAll("[data-monkey]").forEach((e) => e.removeAttribute("data-monkey"));
    return seen.map((e, i) => {
      e.setAttribute("data-monkey", String(i));
      const name = (e.getAttribute("aria-label") ?? e.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
      return { i, tag: e.tagName.toLowerCase(), type: e.getAttribute("type") ?? "", name, options: e instanceof HTMLSelectElement ? e.options.length : 0 };
    });
  });

const browser = await launchBrowser();
const stopPreview = await startPreview();
const found = [];
try {
  for (const seed of seeds) {
    const roll = dice(seed);
    const problems = [];
    const page = await openApp(browser, `?flaky=${flaky}&latency=150&seed=${seed}${query}`, problems);
    if (process.env.MONKEY_SIZE) {
      const [width, height] = process.env.MONKEY_SIZE.split("x").map(Number);
      await page.setViewportSize({ width, height });
    }
    page.setDefaultTimeout(1500);
    page.on("dialog", (d) => void d.dismiss().catch(() => {}));
    const did = [];
    const bad = [];
    for (let step = 0; step < steps; step++) {
      const things = await usable(page);
      if (things.length === 0) {
        bad.push(`step ${step}: nothing can be used`);
        break;
      }
      const thing = things[roll(things.length)];
      const target = page.locator(`[data-monkey="${thing.i}"]`);
      let what = `${thing.tag} "${thing.name}"`;
      try {
        if (roll(20) === 0) {
          what = "Escape";
          await page.keyboard.press("Escape");
        } else if (thing.tag === "select") {
          const index = roll(Math.max(1, thing.options));
          what += ` option ${index}`;
          await target.selectOption({ index }, { force: true });
        } else if (thing.tag === "textarea" || (thing.tag === "input" && /^(|text|search|number|url|password)$/.test(thing.type))) {
          const text = TEXTS[roll(TEXTS.length)];
          what += ` = ${JSON.stringify(text.slice(0, 20))}`;
          await target.fill(thing.type === "number" ? String(roll(500)) : text);
          if (roll(3) === 0) await page.keyboard.press("Enter");
        } else if (thing.tag === "input" && thing.type === "range") {
          await target.focus();
          await page.keyboard.press(roll(2) ? "ArrowRight" : "ArrowLeft");
        } else if (thing.type !== "file" && thing.type !== "color") {
          await target.click({ force: roll(4) === 0, noWaitAfter: true });
        }
      } catch {
        // It moved away or was covered: that is allowed.
        what += " (gone)";
      }
      did.push(what);
      if (page.isClosed()) {
        console.log(`   seed ${seed}: the monkey closed the window after ${did.length} steps`);
        break;
      }
      // Sometimes the next thing comes while the last is still being done.
      if (roll(3) > 0) await page.waitForTimeout(roll(200));
      const state = await page.evaluate(() => ({
        there: document.querySelector(".app") !== null,
        crashed: document.querySelector(".crash, [data-crash]") !== null,
        wide: document.documentElement.scrollWidth > window.innerWidth + 1,
      }));
      if (!state.there || state.crashed || state.wide) {
        const why = !state.there || state.crashed ? "the page has crashed" : "the page is wider than the window";
        bad.push(`step ${step}: ${why}`);
        mkdirSync(pictures, { recursive: true });
        await page.screenshot({ path: join(pictures, `monkey-${seed}-${step}.png`) }).catch(() => {});
        if (state.wide && state.there && !state.crashed) {
          await page.reload();
          await page.waitForSelector(".app", { timeout: 15000 });
        } else break;
      }
    }
    // What failed and was told is no fault; what nobody caught is one.
    const caught = (line) => /\[ui\] /.test(line) && !/unhandled|uncaught|crashed/.test(line);
    const faults = [...new Set(problems.filter((line) => !caught(line) && !/ERR_|Failed to load resource/.test(line)))];
    console.log(`${bad.length + faults.length === 0 ? "ok   " : "FAIL "} seed ${seed}: ${did.length} steps, ${faults.length} error(s) nobody caught`);
    for (const line of bad) console.log(`   ${line}`);
    for (const line of faults.slice(0, 12)) console.log(`   ${line.slice(0, 400)}`);
    if (bad.length > 0) console.log(`   before that: ${did.slice(-8).join(" > ")}`);
    found.push(...bad, ...faults);
    await page.context().close().catch(() => {});
  }
} finally {
  await browser.close();
  stopPreview();
}
process.exit(found.length > 0 ? 1 : 0);
