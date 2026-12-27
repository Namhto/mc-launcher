import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";

const repository = path.resolve(import.meta.dirname, "..");

/**
 * The executable the scenarios run against: the given one, for example a milestone build, or else
 * the one that `build` makes. A relative path starts at the repository.
 */
export function chooseExecutable(given: string | undefined, build: () => string) {
  const executable = given ? path.resolve(repository, given) : build();
  if (!existsSync(executable)) throw new Error(`There is no executable at ${executable}`);
  return executable;
}

/** A folder of its own, so that an app opened with `npm run tauri dev` is not in the way. */
const target = path.join(repository, "target", "e2e");

/** Builds the program that stands in for the Java that Mojang gives out. */
export function buildStandInJava() {
  const args = ["build", "--locked", "-p", "mc-launcher-test-server", "--bin", "stand-in-java"];
  execFileSync("cargo", args, { cwd: repository, stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: target } });
  return path.join(target, "debug", "stand-in-java.exe");
}

/** Builds the code as it is now, with the UI inside. */
export function buildTestApp() {
  const tauri = path.join(repository, "node_modules/@tauri-apps/cli/tauri.js");
  // Vitest sets NODE_ENV to "test", and Vite would then build the UI as it is while developing.
  const env = { ...process.env, NODE_ENV: "production", CARGO_TARGET_DIR: target };
  try {
    execFileSync(
      process.execPath,
      [tauri, "build", "--debug", "--no-bundle", "--", "--locked"],
      { cwd: repository, stdio: "inherit", env },
    );
  } catch (cause) {
    throw new Error(
      "The test build failed, see above. When it could not replace mc-launcher.exe, another run " +
        "of the scenarios still has it open: one run at a time uses the test build.",
      { cause },
    );
  }
  return path.join(target, "debug", "mc-launcher.exe");
}
