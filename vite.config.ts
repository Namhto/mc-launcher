import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  // Keep Rust errors on screen during `npm run tauri dev`.
  clearScreen: false,
  server: {
    // The address src-tauri/tauri.conf.json opens. Another port would leave the window blank.
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.{ts,tsx}", "e2e/**/*.unit.test.ts"],
    setupFiles: ["src/test-setup.ts"],
  },
});
