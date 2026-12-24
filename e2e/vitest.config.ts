import { defineConfig } from "vitest/config";

/** The automated gold scenarios of docs/process/e2e-gold-set.md. Run with `npm run e2e`. */
export default defineConfig({
  test: {
    root: import.meta.dirname,
    include: ["**/*.test.ts"],
    globalSetup: ["./executable.ts"],
    // One app at a time, so that a slow start is the app's own doing.
    fileParallelism: false,
    testTimeout: 60_000,
  },
});
