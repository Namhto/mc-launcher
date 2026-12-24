import type { TestProject } from "vitest/node";
import { removeOldFolders } from "./app";
import { buildTestApp, chooseExecutable } from "./executable";

declare module "vitest" {
  interface ProvidedContext {
    /** Full path of the app under test. */
    executable: string;
  }
}

export default async function setup(project: TestProject) {
  if (process.platform !== "win32") {
    throw new Error("The end-to-end harness drives WebView2, so it runs on Windows only.");
  }
  await removeOldFolders();
  const executable = chooseExecutable(process.env.MC_LAUNCHER_E2E_EXE, buildTestApp);
  console.log(`Scenarios run against ${executable}`);
  project.provide("executable", executable);
}
