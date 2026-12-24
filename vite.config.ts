import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react()],

  // Four pages: the main window, the display window for the dancers, the
  // library's own window (popped out of the main window), and the
  // equalizer windows (one page, for either output).
  build: {
    // No module-preload polyfill: the app's webviews support preloading,
    // and it would put Vite's own code in the app, which
    // licenses/third-party.txt doesn't list (Vite is a build tool).
    modulePreload: { polyfill: false },
    // Every asset (fonts, images) as a file of its own, never inlined as a
    // data: URL: the content policy (tauri.conf.json) lets the pages load
    // only the app's own files.
    assetsInlineLimit: 0,
    rollupOptions: {
      input: {
        main: "index.html",
        display: "display.html",
        library: "library.html",
        equalizer: "equalizer.html",
      },
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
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
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
