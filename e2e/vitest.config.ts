import { configDefaults, defineConfig } from "vitest/config";

/** The automated gold scenarios of docs/process/e2e-gold-set.md. Run with `npm run e2e`. */
export default defineConfig({
  test: {
    root: import.meta.dirname,
    include: ["**/*.test.ts"],
    // Unit tests of the harness need no app. They run with `npm test`.
    exclude: [...configDefaults.exclude, "**/*.unit.test.ts"],
    globalSetup: ["./global-setup.ts"],
    setupFiles: ["./after-each.ts"],
    // One app at a time, so that a slow start is the app's own doing.
    fileParallelism: false,
    testTimeout: 90_000,
    hookTimeout: 60_000,
  },
});
