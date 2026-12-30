// A runtime of tokio alone, with one worker that waits for Windows: do the other workers go on?
import { mkdirSync, writeFileSync, existsSync } from "node:fs"; import { spawn, spawnSync } from "node:child_process"; import { join } from "node:path";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync("mini/src", { recursive: true });
writeFileSync("mini/Cargo.toml", `[package]\nname = "mini"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\ntokio = { version = "=1.54.2", features = ["full"] }\nwindows-sys = { version = "0.61", features = ["Win32_UI_Shell", "Win32_Foundation", "Win32_System_Registry", "Win32_UI_WindowsAndMessaging", "Win32_System_Com"] }\n[profile.release]\ndebug = 1\n[workspace]\n`);
writeFileSync("mini/src/main.rs", `
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, sync::atomic::{AtomicU64, Ordering::SeqCst}, time::{Duration, Instant}};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};
static TASKS: AtomicU64 = AtomicU64::new(0); static BLOCKING: AtomicU64 = AtomicU64::new(0); static TIMERS: AtomicU64 = AtomicU64::new(0);
fn open(url: &str) -> bool { let url: Vec<u16> = OsStr::new(url).encode_wide().chain(Some(0)).collect(); let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() }; info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32; info.lpFile = url.as_ptr(); info.nShow = 1; unsafe { ShellExecuteExW(&mut info) != 0 } }
fn main() {
    let how = std::env::args().nth(1).unwrap_or_default();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap(); let h = rt.handle().clone();
    std::thread::spawn(move || loop { h.spawn(async { TASKS.fetch_add(1, SeqCst); }); h.spawn(async { tokio::task::spawn_blocking(|| ()).await.unwrap(); BLOCKING.fetch_add(1, SeqCst); }); std::thread::sleep(Duration::from_millis(20)); });
    rt.spawn(async { loop { tokio::time::sleep(Duration::from_millis(20)).await; TIMERS.fetch_add(1, SeqCst); } });
    for i in 0..4 { eprintln!("");
        let how = how.clone();
        rt.spawn(async move { tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(10))).await.unwrap(); let t = Instant::now(); println!("open {i}"); if how == "com" { unsafe { windows_sys::Win32::System::Com::CoInitialize(std::ptr::null()) }; } let ok = if how == "sleep" { std::thread::sleep(Duration::from_secs(12)); true } else { open("steam://run/1422450") }; println!("opened {i}: {ok} after {:?}", t.elapsed()); });
        for _ in 0..4 { let b = (TASKS.load(SeqCst), BLOCKING.load(SeqCst), TIMERS.load(SeqCst)); std::thread::sleep(Duration::from_secs(1)); println!("in a second: {} tasks, {} from blocking threads, {} timers", TASKS.load(SeqCst) - b.0, BLOCKING.load(SeqCst) - b.1, TIMERS.load(SeqCst) - b.2); }
    }
    std::thread::sleep(Duration::from_secs(20));
}`);
const b = spawnSync("cargo", ["build", "--release", "--manifest-path", "mini/Cargo.toml"], { encoding: "utf8" }); console.log((b.stderr ?? "").split("\n").slice(-4).join("\n"));
for (const how of ["com"]) {
  console.log(`== ${how}`); const c = spawn(join(process.cwd(), "mini/target/release/mini.exe"), [how]); c.stdout.on("data", (d) => process.stdout.write(d)); await sleep(18_500);
  const cdb = "C:\\Program Files (x86)\\Windows Kits\\10\\Debuggers\\x64\\cdb.exe"; const r = spawnSync(cdb, ["-pv", "-p", String(c.pid), "-c", "~*kc 24; q"], { encoding: "utf8", timeout: 120_000, maxBuffer: 1 << 28 });
  const parts = []; for (const l of (r.stdout ?? "").split(/\r?\n/)) { if (/^ *[.#]? *\d+ +Id:/.test(l)) parts.push([l]); else parts.at(-1)?.push(l); } for (const p of parts) if (p.some((l) => /mini!/.test(l))) console.log(p[0].trim().slice(0, 90), "|", p.slice(1).map((l) => l.trim().replace(/^mini!/, "")).filter((l) => l && l !== "Call Site").map((l) => l.slice(0, 70)).slice(0, 16).join(" < "));
  c.kill(); await sleep(500); spawnSync("taskkill", ["/F", "/IM", "OpenWith.exe"]); await sleep(1000);
}
process.exit(0);
