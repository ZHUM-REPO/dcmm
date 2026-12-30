// How do the page and the program talk on a computer where DCMM never ran: quickly (its own scheme), or by the slow way Tauri falls back to?
import { game, pc, sleep, start } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1";
for (const n of [1, 2]) {
  const app = await start(pc(`Q${n}`, { gamePath: game(`Talk ${n}`) })); const seen = { asked: 0, failed: [], warned: [] };
  const already = await app.exec("return performance.getEntriesByType('resource').filter((e) => /ipc\\.localhost/.test(e.name)).length");
  app.page.on("request", (r) => { if (/ipc\.localhost/.test(r.url())) seen.asked++; }); app.page.on("requestfailed", (r) => { if (/ipc\.localhost/.test(r.url())) seen.failed.push(`${r.url().slice(0, 90)} ${r.failure()?.errorText}`); }); app.page.on("console", (m) => { if (/IPC|protocol/i.test(m.text())) seen.warned.push(m.text().slice(0, 200)); });
  const talk = async (what) => { const before = seen.asked; for (let i = 0; i < 5; i++) { await app.invoke("game_running"); await sleep(300); } console.log(`${n}. ${what}: ${seen.asked - before} of 5 the quick way or more; failed: ${seen.failed.splice(0).slice(0, 4).join(" | ") || "none"}; said: ${seen.warned.splice(0).slice(0, 2).join(" | ") || "nothing"}`); };
  console.log(`${n}. at the start: ${already} questions the quick way`); await talk("at first"); await app.page.reload(); await sleep(2500); await talk("after loading the page anew");
  let caught = 0; await app.page.route(/ipc\.localhost\/plugin(%3A|:)dialog/, (route) => { caught++; return route.fulfill({ status: 200, headers: { "content-type": "application/json", "tauri-response": "ok", "access-control-allow-origin": "*", "access-control-expose-headers": "Tauri-Response" }, body: "null" }); });
  const answer = await Promise.race([app.page.evaluate("window.__TAURI_INTERNALS__.invoke('plugin:dialog|open', { options: { multiple: false, title: 'A test' } }).then((v) => 'answered ' + JSON.stringify(v), (e) => 'refused ' + JSON.stringify(e))"), sleep(6000).then(() => "NO ANSWER: a real dialog is open")]); console.log(`${n}. a dialog: ${answer}, caught ${caught}`); await talk("after the dialog");
  app.child.kill(); await sleep(1500);
}
process.exit(0);
