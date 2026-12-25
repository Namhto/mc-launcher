import { readFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

test("G0-1 The app starts", async () => {
  const app = await startApp(inject("executable"));

  await app.page.getByRole("main", { name: "MC Launcher" }).waitFor({ state: "attached" });
  await app.page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Instances" }).waitFor();
  await app.page.getByRole("heading", { level: 1, name: "Instances" }).waitFor();
  expect(await app.windowTitle()).toBe("MC Launcher");
  await app.finish();

  // The launcher log says that it started, and has no error.
  const log = await readFile(path.join(app.dataFolder, "logs", "launcher.log"), "utf8");
  expect(log).toMatch(/^\S+Z INFO MC Launcher \d+\.\d+\.\d+ started on Windows/);
  expect(log).not.toMatch(/^\S+Z ERROR /m);
});
