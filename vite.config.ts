import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  // Keep Rust errors on screen during `npm run tauri dev`.
  clearScreen: false,
  // The content security policy takes fonts and images from files only, not from data: addresses.
  build: { assetsInlineLimit: 0 },
  server: {
    // The address src-tauri/tauri.conf.json opens. Another port would leave the window blank.
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}", "tools/**/*.test.js", "e2e/**/*.unit.test.ts"],
    setupFiles: ["src/test-setup.ts"],
    // Vitest gives an empty text for a style sheet, unless it is told not to. A test reads them.
    css: { include: [/\.css\?raw$/] },
  },
});
