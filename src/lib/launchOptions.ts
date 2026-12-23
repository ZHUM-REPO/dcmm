// The launch options DCMM has a switch for: names, explanations and the
// order they are passed in (launch.rs composes the real thing).

import type { LaunchOptions, LaunchRenderer, LaunchWindow } from "./types";

export type LaunchSwitch = "skipIntro" | "console" | "consoleLog" | "highPriority" | "noController" | "noVsync" | "autoexec";

export const LAUNCH_SWITCHES: { id: LaunchSwitch; flag: string; name: string; hint: string }[] = [
  { id: "skipIntro", flag: "-novid", name: "Skip the intro", hint: "Deadlock opens without its intro video." },
  { id: "console", flag: "-console", name: "Developer console", hint: "The console can be opened in the game." },
  { id: "consoleLog", flag: "-condebug", name: "Write a console log", hint: "The game writes what its console prints into console.log, next to gameinfo.gi. Useful when something goes wrong." },
  { id: "highPriority", flag: "-high", name: "High priority", hint: "Windows gives the game processor time before other programs." },
  { id: "noController", flag: "-nojoy", name: "No controllers", hint: "The game ignores controllers and joysticks." },
  { id: "noVsync", flag: "-novsync", name: "VSync off", hint: "The game starts without vertical sync." },
  { id: "autoexec", flag: "+exec autoexec", name: "Run autoexec.cfg once more", hint: "The game runs autoexec.cfg by itself when it starts. Switch this on if your settings in it don't stick." },
];

export const RENDERERS: { value: LaunchRenderer; label: string }[] = [
  { value: "game", label: "As in the game" },
  { value: "dx11", label: "DirectX 11" },
  { value: "vulkan", label: "Vulkan" },
];

export const WINDOWS: { value: LaunchWindow; label: string }[] = [
  { value: "game", label: "As in the game" },
  { value: "fullscreen", label: "Full screen" },
  { value: "borderless", label: "Borderless" },
  { value: "window", label: "Window" },
];

const RENDERER_FLAGS: Record<LaunchRenderer, string> = { game: "", dx11: "-dx11", vulkan: "-vulkan" };
const WINDOW_FLAGS: Record<LaunchWindow, string> = { game: "", fullscreen: "-fullscreen", borderless: "-sw -noborder", window: "-sw" };

/** What Deadlock is started with, as one line. */
export function launchLine(o: LaunchOptions): string {
  const switches = LAUNCH_SWITCHES.filter((s) => o[s.id] && s.id !== "autoexec").map((s) => s.flag);
  return [...switches, RENDERER_FLAGS[o.renderer], WINDOW_FLAGS[o.window], o.autoexec ? "+exec autoexec" : "", ...o.own.filter((own) => own.on).map((own) => own.args)]
    .filter(Boolean)
    .join(" ");
}
