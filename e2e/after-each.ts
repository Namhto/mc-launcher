import { afterEach } from "vitest";
import { endApps } from "./app";

// Runs after a scenario that failed or ran out of time as well, so no app and no folder stays behind.
afterEach(endApps);
