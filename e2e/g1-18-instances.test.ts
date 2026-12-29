import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { filledActions, TECHNICAL } from "./screen-rules";

test("G1-18 What the player does to the folders of the instances is what the launcher shows", async () => {
  const app = await startApp(inject("executable"));
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances");
  const names = () => page.getByRole("main").getByRole("heading", { level: 2 }).allInnerTexts();
  /** The player was in another program, where they changed the folders. */
  const comeBack = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const make = async (id: string, content: string) => {
    await mkdir(path.join(folder, id, ".minecraft", "saves"), { recursive: true });
    await writeFile(path.join(folder, id, "instance.json"), content);
  };
  const file = (name: string, version: string) =>
    JSON.stringify({ schema: 1, name, game: { version, type: "release" } });

  await page.getByText("You have no instance yet.").waitFor();
  expect(await filledActions(page)).toEqual(["Sign in"]);

  await make("survival", file("Survival", "26.4.1"));
  await make("pvp", file("PvP", "1.8.9"));
  await make("survival - Copy", file("Survival", "26.4.1"));
  await mkdir(path.join(folder, "my own backups"));
  await comeBack();
  await expect.poll(names).toEqual(["PvP", "Survival", "Survival"]);
  expect(await page.getByRole("listitem").first().innerText()).toMatch(/^PvP\s+1\.8\.9\s+Vanilla\s+Not installed yet/);
  // Nobody is signed in.
  expect(await filledActions(page)).toEqual(["Sign in"]);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);

  // Deleted, renamed and damaged by hand.
  await rm(path.join(folder, "pvp"), { recursive: true });
  await rename(path.join(folder, "survival"), path.join(folder, "survival old"));
  await writeFile(path.join(folder, "survival - Copy", "instance.json"), "{");
  await comeBack();
  await expect.poll(names, { timeout: 10_000 }).toEqual(["Survival", "survival - Copy"]);
  await page.getByText("The file instance.json is damaged. MC Launcher leaves this folder as it is.").waitFor();
  expect(await readFile(path.join(folder, "survival - Copy", "instance.json"), "utf8")).toBe("{");

  // Its folder is one press away.
  await page.getByRole("button", { name: "Open folder of survival - Copy" }).click();
  await expect.poll(() => readFile(app.browserFile, "utf8").catch(() => "")).toContain(path.join(folder, "survival - Copy"));

  // The next time the screen opens is a new look as well.
  await page.setViewportSize({ width: 960, height: 600 });
  await page.getByRole("link", { name: "Servers" }).click();
  await rm(folder, { recursive: true });
  await page.getByRole("link", { name: "Instances" }).click();
  await page.getByText("You have no instance yet.").waitFor();
  expect(await names()).toEqual([]);
  await app.finish();
});
