import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import process from "node:process";

const host = process.env.TAURI_DEV_HOST;

// The front-end lives in `ui/` (see docs/PRD.md §7). Tauri reads the build output from `app/dist`.
// https://vite.dev/config/
export default defineConfig(() => ({
  root: "ui",
  plugins: [react()],
  build: {
    outDir: "../dist",
    emptyOutDir: true,
  },

  // Options tailored for Tauri, only used by `tauri dev` / `tauri build`.
  // 1. Do not hide Rust errors.
  clearScreen: false,
  // 2. Tauri expects a fixed port; fail if it is taken.
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. Do not watch the Rust side.
      ignored: ["**/src-tauri/**"],
    },
  },
}));
