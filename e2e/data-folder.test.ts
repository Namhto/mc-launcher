import { existsSync, readdirSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, inject, onTestFinished, test } from "vitest";
import { startApp } from "./app";
import { startHidden } from "./desktop";

test("the first run creates the data folder where it is told to", async () => {
  const app = await startApp(inject("executable"));

  expect(readdirSync(app.dataFolder).sort()).toEqual(
    ["cache", "instances", "launcher.lock", "launcher.pid", "presets", "shared"].sort(),
  );
  expect(existsSync(path.join(app.dataFolder, "shared", "assets", "objects"))).toBe(true);
  await app.finish();
});

test("a data folder that cannot be used is said in a window, and the app ends with an error", async () => {
  const folder = await mkdtemp(path.join(tmpdir(), "mc-launcher-e2e-"));
  const file = path.join(folder, "a-file");
  await writeFile(file, "");
  const program = startHidden(inject("executable"), { ...process.env, MC_LAUNCHER_DATA: file });
  onTestFinished(async () => {
    await program.end();
    await rm(folder, { recursive: true, force: true });
  });

  // The message of the system has the name of the app as its title, like the window.
  await expect.poll(() => program.title(), { timeout: 10_000 }).toBe("MC Launcher");
  program.close();

  await expect.poll(() => program.exitCode, { timeout: 10_000 }).toBe(1);
});
