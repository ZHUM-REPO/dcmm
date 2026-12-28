// The first thing that runs in DCMM's window. When something after it breaks
// before anything is drawn, the window would stay empty, without its button to
// close it, and the log would not say a word. So it is told in both, without
// anything else of DCMM's: that is what broke.

type Inner = { invoke?: (command: string, given: unknown) => Promise<unknown> };

async function ask<T>(command: string, given: unknown): Promise<T> {
  const inner = (window as { __TAURI_INTERNALS__?: Inner }).__TAURI_INTERNALS__;
  if (!inner?.invoke) throw new Error("DCMM does not answer");
  return (await inner.invoke(command, given)) as T;
}

const isDrawn = (): boolean => Boolean(document.getElementById("root")?.childElementCount);

function made<T extends keyof HTMLElementTagNameMap>(tag: T, text = ""): HTMLElementTagNameMap[T] {
  const element = document.createElement(tag);
  element.textContent = text;
  return element;
}

function tell(broke: unknown) {
  if (isDrawn()) return; // From here on the rest of DCMM does it (lib/log.ts).
  const why = broke instanceof Error ? `${broke.name}: ${broke.message}` : String(broke);
  const detail = (broke instanceof Error && broke.stack) || "";
  console.error("DCMM's window could not be drawn:", broke);
  ask("ui_broken", { why: `${why}\n${detail}` }).catch((e: unknown) => console.error("the log did not take it", e));
  if (document.querySelector(".undrawn")) return;

  const says = made("p", "Your mods and settings are not affected. With a report, this can be repaired.");
  const button = (text: string, run: () => Promise<unknown>) => {
    const element = made("button", text);
    element.type = "button";
    element.addEventListener("click", () => {
      run().catch((e: unknown) => {
        const reason = (e as { message?: string } | null)?.message ?? String(e);
        console.error(`${text}: ${reason}`);
        says.textContent = `That did not work: ${reason}`;
      });
    });
    return element;
  };
  const report = async () => {
    const error = { message: `DCMM's window could not be drawn: ${why}`, detail, code: "window", page: "none", at: Math.floor(Date.now() / 1000) };
    const file = await ask<{ path: string; short?: { link: string } | null }>("report_problem", { problem: { error }, folder: null, withDump: false });
    says.textContent = `The report is in ${file.path}. Drag that file into the page that opens now, and send it off.`;
    // Where the file is stands there already, so the page opens without it too.
    await ask("show_bundle", { path: file.path }).catch((e: unknown) => console.error("the report could not be shown", e));
    if (file.short) await ask("open_external", { url: file.short.link });
  };
  const buttons = made("div");
  buttons.append(
    button("Try again", async () => window.location.reload()),
    button("Report it", report),
    button("Close DCMM", () => ask("plugin:window|close", { label: "main" })),
  );
  const box = made("div");
  box.className = "undrawn";
  box.setAttribute("role", "alert");
  box.setAttribute("data-tauri-drag-region", "");
  box.append(made("h2", "DCMM's window could not be drawn"), says, made("pre", why), buttons);
  document.body.append(box);
}

window.addEventListener("error", (event) => {
  if (event.error) tell(event.error);
});
window.addEventListener("unhandledrejection", (event) => tell(event.reason));
