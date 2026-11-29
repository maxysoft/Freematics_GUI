import { readFileSync } from "node:fs";
import { defineConfig } from "vite";

const { version } = JSON.parse(readFileSync("package.json", "utf8")) as { version: string };

export default defineConfig({
  root: ".",
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
  define: { __APP_VERSION__: JSON.stringify(version) },
  clearScreen: false,
  server: {
    strictPort: true,
    port: 5173,
    host: true,
  },
  test: {
    environment: "jsdom",
    globals: true,
  },
});
