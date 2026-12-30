import { configDefaults, defineConfig } from "vitest/config";

/** The automated gold scenarios of docs/process/e2e-gold-set.md. Run with `npm run e2e`. */
export default defineConfig({
  test: {
    root: import.meta.dirname,
    include: ["**/*.test.ts"],
    // Unit tests of the harness need no app and run with `npm test`. Those in `live` have live.config.ts.
    exclude: [...configDefaults.exclude, "**/*.unit.test.ts", "live/**"],
    globalSetup: ["./global-setup.ts"],
    setupFiles: ["./after-each.ts"],
    // One app at a time, so that a slow start is the app's own doing.
    fileParallelism: false,
    testTimeout: 90_000,
    hookTimeout: 60_000,
    // One second is the default, and a busy computer can need that for the end of a program alone.
    expect: { poll: { timeout: 10_000 } },
  },
});
