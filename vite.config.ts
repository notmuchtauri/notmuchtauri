import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
// @ts-expect-error type error without @types/node package
import process from "node:process";
import tailwindcss from '@tailwindcss/vite'
// @ts-expect-error type error without @types/node package
import fs from "node:fs";
// @ts-expect-error type error without @types/node package
import path from "node:path";
import type { Plugin } from "vite";

// PDF.js loads WebAssembly decoders, CMaps, standard fonts and ICC profiles at runtime.
// Serve them locally under /pdfjs/ (dev) and emit them into dist/pdfjs/ (build): no CDN.
// The QuickJS files (PDF JavaScript sandbox) are left out: scripting is never enabled.
const PDFJS_DIRS = ["wasm", "cmaps", "standard_fonts", "iccs"];
const pdfjsRoot = path.resolve("node_modules/pdfjs-dist");
const isPdfjsAsset = (file: string) => !path.basename(file).startsWith("quickjs");

function pdfjsAssets(): Plugin {
  const files = () =>
    PDFJS_DIRS.flatMap((dir) =>
      fs.readdirSync(path.join(pdfjsRoot, dir))
        .filter(isPdfjsAsset)
        .map((name: string) => `${dir}/${name}`)
    );
  return {
    name: "pdfjs-assets",
    configureServer(server) {
      server.middlewares.use("/pdfjs/", (req, res, next) => {
        const rel = decodeURIComponent((req.url ?? "").split("?")[0]).replace(/^\/+/, "");
        if (!files().includes(rel)) return next();
        if (rel.endsWith(".wasm")) res.setHeader("Content-Type", "application/wasm");
        res.end(fs.readFileSync(path.join(pdfjsRoot, rel)));
      });
    },
    generateBundle() {
      for (const rel of files()) {
        this.emitFile({ type: "asset", fileName: `pdfjs/${rel}`, source: fs.readFileSync(path.join(pdfjsRoot, rel)) });
      }
    },
  };
}

const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [vue(),
        tailwindcss(),
        pdfjsAssets()

  ],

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
