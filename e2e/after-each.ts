import { afterEach } from "vitest";
import { endApps, stateOfPages } from "./app";

// Runs after a scenario that failed or ran out of time as well, so no app and no folder stays behind.
afterEach(async ({ task }) => {
  if (task.result?.state === "fail") console.log(`When "${task.name}" failed: ${await stateOfPages()}`);
  await endApps();
});
