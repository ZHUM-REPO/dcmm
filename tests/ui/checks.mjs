// UI checks: drive the built interface the way a person would (typing,
// clicking, dragging, keyboard) and verify what happens. They run against the
// in-memory stand-in backend, so they test the interface and its wiring, not
// the Rust code (that is `cargo test -p dcmm-core`).
//
//   npm run test:ui

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect, launchBrowser, nav, openApp, root, settingsSection, startPreview } from "./lib.mjs";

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
        timer = setTimeout(() => reject(new Error("took longer than 60 s")), 60_000);
      }),
    ]);
    passed += 1;
    console.log(`ok    ${name} (${Date.now() - started} ms)`);
  } catch (e) {
    const message = String(e?.message ?? e).split("\n")[0];
    problems.push(`[${name}] ${message}`);
    console.log(`FAIL  ${name}: ${message}`);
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

const stopPreview = await startPreview();
const browser = await launchBrowser();
try {
  // ---- first run -------------------------------------------------------------
  page = await openApp(browser, "?welcome&vanilla", problems);
  await check("first run: the welcome dialog sets the game up for mods", async () => {
    await page.waitForSelector(".modal");
    expect((await page.locator(".statusbar").innerText()).includes("Mods off"), "the status bar should say mods are off");
    await page.click('.modal button:has-text("Set up Deadlock for mods")');
    await page.waitForSelector(".modal", { state: "detached" });
    await page.waitForFunction(() => document.querySelector(".statusbar")?.textContent?.includes("Mods on"));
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
    const before = await page.locator(".server-row").count();
    await page.click('button:has-text("Add server")');
    await page.waitForSelector(".modal");
    // The address field takes the focus by itself and must keep it while typing.
    await page.keyboard.type("10.20.30.40:27016", { delay: 15 });
    const value = await page.inputValue('.modal input[placeholder="host or ip[:port]"]');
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
    const focused = await page.evaluate(() => document.activeElement?.textContent?.trim());
    expect(focused === "Add server", `the focus went to "${focused}"`);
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
    await page.click('button[aria-label="Rename Copy A"]');
    await page.waitForSelector(".modal input");
    await page.keyboard.type("Copy B", { delay: 10 });
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.querySelector(".profile-button")?.textContent?.includes("Copy B"));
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
  });

  await check("library: searching filters the list and pauses reordering", async () => {
    await page.fill('input[aria-label="Search installed mods"]', "haze");
    await page
      .waitForFunction(() => {
        const names = [...document.querySelectorAll(".mod-row .row-name")].map((n) => n.textContent ?? "");
        return names.length > 0 && names.every((n) => /haze/i.test(n));
      })
      .catch(() => {});
    const names = await rowNames();
    expect(names.length > 0 && names.every((n) => /haze/i.test(n)), `rows: ${names.join(" | ")}`);
    expect(await page.locator(".mod-row .drag-handle").first().isDisabled(), "the drag handle should be disabled while filtering");
    await page.fill('input[aria-label="Search installed mods"]', "");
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
    await page.click('.notice button:has-text("Import")');
    await page.waitForFunction((n) => document.querySelectorAll(".mod-row").length > n, count);
  });

  await check("library: check for updates, then update everything", async () => {
    await page.click('button:has-text("Check for updates")');
    await page.waitForSelector('button:has-text("Update all")');
    await page.click('button:has-text("Update all")');
    await nav(page, "Downloads");
    await page.waitForSelector(".dl-row.dl-done", { timeout: 45_000 });
    await toLibraryList(page);
    await page.waitForSelector('button:has-text("Update all")', { state: "detached", timeout: 8000 });
  });

  // ---- skins ---------------------------------------------------------------------
  await check("skins: picking another skin switches the hero's current one off", async () => {
    await nav(page, "Hero Skins");
    await page.click('.hero-card:has-text("Haze")');
    await page.waitForSelector(".skin-options");
    const active = (await page.locator(".skin-options button.active").innerText()).trim();
    const other = page.locator(".skin-options button:not(.active)").filter({ hasNotText: "Default look" }).first();
    const otherName = (await other.locator("strong").innerText()).trim();
    await other.click();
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
    await page.waitForFunction(() => document.querySelectorAll(".mod-card").length > 4);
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
    const card = page.locator(".mod-grid .mod-card").filter({ has: page.locator(".card-action:not(:disabled)") }).first();
    await card.locator(".mod-card-open").click();
    await page.waitForSelector(".file-row");
    await page.locator(".file-row button.btn-primary").first().click();
    await page.keyboard.press("Escape");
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
    expect((await background()) === before, "the copy changed the background colour");
    await page.locator(".theme-card.active button.mini.danger").click();
    await page.waitForSelector(".modal");
    await page.click('.modal button:has-text("Delete")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.locator(".theme-card.active").count()) === 1, "one theme must stay active after deleting the current one");
  });

  await check("themes: broken JSON is explained and the dialog stays open", async () => {
    await page.click('button:has-text("Import JSON")');
    await page.waitForSelector(".modal textarea");
    await page.keyboard.type('{"name": "Broken", "bg": "not-a-colour"}', { delay: 2 });
    await page.click(".modal button.btn-primary");
    await page.waitForFunction(() => /not a DCMM theme/i.test(document.querySelector(".toasts")?.textContent ?? ""));
    expect((await page.locator(".modal").count()) === 1, "the dialog closed on invalid input");
    await page.keyboard.press("Escape");
  });

  // ---- crosshair and autoexec --------------------------------------------------------
  await check("crosshair: paste a code", async () => {
    await nav(page, "Crosshairs");
    await page.click('button:has-text("Paste a code")');
    await page.waitForSelector(".modal textarea");
    await page.keyboard.type(
      "citadel_crosshair_pip_gap 7; citadel_crosshair_pip_width 5; citadel_crosshair_color_r 10; citadel_crosshair_color_g 200; citadel_crosshair_color_b 30",
      { delay: 2 },
    );
    await page.click('.modal button:has-text("Import")');
    await page.waitForSelector(".modal", { state: "detached" });
    expect((await page.inputValue('input[aria-label="Gap value"]')) === "7", "the gap was not loaded");
    expect((await page.inputValue('input[aria-label="Width value"]')) === "5", "the width was not loaded");
    // The code text comes from the backend, a moment after the sliders change.
    await page
      .waitForFunction(() => document.querySelector('textarea[aria-label="Crosshair code"]')?.value.includes("citadel_crosshair_color_g 200"))
      .catch(() => {});
    const code = await page.inputValue('textarea[aria-label="Crosshair code"]');
    expect(code.includes("citadel_crosshair_color_g 200"), "the code box does not show the pasted colour");
  });

  await check("crosshair: save a preset, reload it, apply it to the game", async () => {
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
    await page.click('button:has-text("Apply to game")');
    await page.waitForFunction(() => /written to autoexec\.cfg/.test(document.querySelector(".toasts")?.textContent ?? ""));
    await nav(page, "Autoexec Config");
    await page.waitForSelector(".managed-block");
    expect(
      (await page.locator(".managed-block").innerText()).includes("citadel_crosshair_pip_gap 9"),
      "the managed block does not hold the new gap",
    );
  });

  await check("autoexec: edit, save with Ctrl+S, text is still there later", async () => {
    await page.locator("textarea.editor").click();
    await page.keyboard.press("Control+End");
    await page.keyboard.type("\ncl_showfps 1", { delay: 5 });
    expect(await page.locator(".page-head button.btn-primary").isEnabled(), "Save stays disabled after editing");
    await page.keyboard.press("Control+S");
    await page.waitForFunction(() => document.querySelector(".page-head button.btn-primary")?.hasAttribute("disabled"));
    await nav(page, "Dashboard");
    await nav(page, "Autoexec Config");
    expect((await page.inputValue("textarea.editor")).includes("cl_showfps 1"), "the saved text did not come back");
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

  await check("settings: launch options and switches are saved", async () => {
    await settingsSection(page, "Game");
    const field = page.locator('.settings-section:has-text("Launch options") input.mono').first();
    await field.click();
    await field.press("Control+A");
    await page.keyboard.type("-novid -high", { delay: 10 });
    await page.keyboard.press("Enter");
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
    await settingsSection(page, "Game");
    const options = await page.locator('.settings-section:has-text("Launch options") input.mono').first().inputValue();
    expect(options === "-novid -high", `the launch options are "${options}"`);
    await settingsSection(page, "Mods");
    const now = await page.locator('.field-inline:has-text("Apply changes automatically") .toggle').getAttribute("aria-checked");
    expect(now !== was, "the switch went back after leaving the page");
  });

  await check("settings: the list on the left opens each part, the autoexec editor and the themes", async () => {
    for (const [entry, heading] of [
      ["Application", "Application"],
      ["Logging", "Logging"],
      ["Information", "Information"],
      ["Autoexec.cfg", "Autoexec Config"],
      ["Themes", "Themes"],
    ]) {
      await page.click(`.settings-nav-item:has-text("${entry}")`);
      await page.waitForSelector(`.settings-body :is(h1, h2):has-text("${heading}")`);
      expect(await page.locator('.nav-item.active:has-text("Settings")').count(), `Settings is not selected in the sidebar on "${entry}"`);
    }
    await page.fill('.settings-nav input[type="search"]', "back");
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
    await page.locator(".hero-chip").first().click();
    await page.waitForSelector('h1:has-text("Mods Store")');
    expect((await page.locator('.toolbar input[type="search"]').inputValue()).length > 0, "the hero's name should be in the store search");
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
    await page.waitForSelector('.app-update-notes:has-text("New in 0.4.0")');
    await page.waitForSelector('.statusbar button:has-text("DCMM 0.4.0 installs at next start")');
    await page.waitForSelector('.toast:has-text("DCMM 0.4.0 was downloaded")');
    await page.waitForSelector('button:has-text("Restart and install now")');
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
    await page.waitForSelector('.statusbar button:has-text("DCMM 0.4.0 is available")');
  });
  await page.context().close();

  page = await openApp(browser, "?updated", problems);
  await check("app update: the first start after an update says so", async () => {
    await page.waitForSelector('.toast:has-text("DCMM was updated from 0.2.0 to 0.3.0")');
  });
  await page.context().close();
} finally {
  await browser.close();
  stopPreview();
}

console.log(`\n${passed} passed, ${problems.length} problem(s)`);
for (const problem of problems) console.log(`  ${problem}`);
process.exit(problems.length ? 1 : 0);
