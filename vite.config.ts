import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { readFileSync } from "node:fs";

// The version the browser preview reports (the desktop app asks its shell). npm
// writes 1.0.0.30 as 1.0.0+30.
const { version } = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")) as { version: string };

// Tauri says so when it builds; a build without it (packaging/windows) sets the other one.
const desktop = Boolean(process.env.TAURI_ENV_PLATFORM || process.env.DCMM_DESKTOP);

// Tauri expects a fixed port and ignores the Rust sources while watching.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [react()],
  define: { __DCMM_VERSION__: JSON.stringify(version.replace("+", ".")), __DCMM_DESKTOP__: JSON.stringify(desktop) },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    // WebView2 on Windows, WebKitGTK on Linux.
    target: ["chrome105", "safari15"],
    sourcemap: false,
    chunkSizeWarningLimit: 900,
  },
});
