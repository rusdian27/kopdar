import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// Tampilan ponsel. Hasilnya menggantikan isi `dist`, jadi APK tidak ikut membawa tampilan desktop.
export default defineConfig({
  root: fileURLToPath(new URL("./mobile", import.meta.url)),
  base: "./",
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: process.env.TAURI_DEV_HOST || false },
  build: {
    outDir: fileURLToPath(new URL("./dist", import.meta.url)),
    emptyOutDir: true,
    target: "chrome111",
    assetsInlineLimit: 0,
  },
});
