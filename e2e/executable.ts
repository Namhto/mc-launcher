import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import type { TestProject } from "vitest/node";

declare module "vitest" {
  interface ProvidedContext {
    /** Full path of the app under test. */
    executable: string;
  }
}

const repository = path.resolve(import.meta.dirname, "..");

/**
 * Decides which executable the scenarios run against: the one MC_LAUNCHER_E2E_EXE names, for
 * example a milestone build, or else a test build of the code as it is now.
 */
export default function setup(project: TestProject) {
  if (process.platform !== "win32") {
    throw new Error("The end-to-end harness drives WebView2, so it runs on Windows only.");
  }
  const given = process.env.MC_LAUNCHER_E2E_EXE;
  const executable = given ? path.resolve(repository, given) : buildTestApp();
  if (!existsSync(executable)) throw new Error(`There is no executable at ${executable}`);
  console.log(`Scenarios run against ${executable}`);
  project.provide("executable", executable);
}

function buildTestApp() {
  const tauri = path.join(repository, "node_modules/@tauri-apps/cli/tauri.js");
  const args = [tauri, "build", "--debug", "--no-bundle", "--", "--locked"];
  execFileSync(process.execPath, args, { cwd: repository, stdio: "inherit" });
  return path.join(repository, "target/debug/mc-launcher.exe");
}
