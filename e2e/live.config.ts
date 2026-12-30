import { defineConfig } from "vitest/config";
import ordinary from "./vitest.config";

/**
 * The scenarios with the real services and a window. All but G2-2 start the real game, which they
 * fetch from Mojang. They run with
 * `bash tools/check.sh --live`, or alone with `npm run e2e:live`.
 */
export default defineConfig({
  test: {
    ...ordinary.test,
    include: ["live/**/*.test.ts"],
    exclude: [],
    // The first run fetches about 1 GB.
    testTimeout: 1_800_000,
    // What a scenario says about the run, "NOT RUN" above all, goes out as it is.
    disableConsoleIntercept: true,
    reporters: ["default"],
  },
});
