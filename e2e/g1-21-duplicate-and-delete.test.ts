import { mkdir, open, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-21 A copy to try something on, and the way out for an instance", async () => {
  const app = await startApp(inject("executable"));
  const { page, dataFolder, recycleBin } = app;
  const folder = path.join(dataFolder, "instances");
  const main = page.getByRole("main");
  const world = (id: string) => path.join(folder, id, ".minecraft", "saves", "Oakridge", "level.dat");
  await mkdir(path.dirname(world("survival")), { recursive: true });
  await writeFile(world("survival"), "a world");
  const content = { schema: 1, name: "Survival", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(folder, "survival", "instance.json"), JSON.stringify(content));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const cards = () => main.getByRole("listitem").getByRole("heading").allInnerTexts();
  const manage = async (name: string) => {
    await main.getByRole("link", { name: `Manage ${name}`, exact: true }).click();
  };
  const choose = async (entry: string) => {
    await main.getByRole("button", { name: "More", exact: true }).click();
    await page.getByRole("menuitem", { name: entry }).click();
  };

  // A copy with the worlds, and one without them.
  await manage("Survival");
  await choose("Duplicate");
  const question = page.getByRole("dialog");
  expect(await question.innerText()).not.toMatch(TECHNICAL);
  await question.getByRole("button", { name: "Duplicate" }).click();
  // It opens as soon as it is there.
  await main.getByRole("heading", { level: 1, name: "Survival copy" }).waitFor({ timeout: 10_000 });
  await main.getByRole("link", { name: "Instances" }).click();
  await expect.poll(cards).toEqual(["Survival", "Survival copy"]);
  expect(await readFile(world("survival-copy"), "utf8")).toBe("a world");
  await manage("Survival");
  await choose("Duplicate");
  const name = question.getByRole("textbox");
  await name.fill(" ");
  await name.press("Enter");
  await question.getByText("Give the instance a name.").waitFor();
  await name.fill("Test");
  await question.getByRole("checkbox").uncheck();
  await name.press("Enter");
  await main.getByRole("heading", { level: 1, name: "Test" }).waitFor({ timeout: 10_000 });
  await main.getByRole("link", { name: "Instances" }).click();
  await expect.poll(cards).toEqual(["Survival", "Survival copy", "Test"]);
  expect(await readdir(path.join(folder, "test", ".minecraft"))).toEqual([]);

  // Without worlds one press is enough. With them the name has to be typed, and Escape leaves everything.
  await manage("Test");
  await choose("Delete");
  await question.getByRole("button", { name: "Delete" }).click();
  await expect.poll(cards).toEqual(["Survival", "Survival copy"]);
  await manage("Survival");
  await choose("Delete");
  await page.keyboard.press("Escape");
  await expect.poll(() => question.count()).toBe(0);
  expect(await main.getByRole("button", { name: "More", exact: true }).evaluate((more) => more === document.activeElement)).toBe(true);
  await choose("Delete");
  await question.getByRole("textbox").fill("Survival copy");
  await question.getByRole("button", { name: "Delete" }).click();
  await question.getByText("This is not the name of the instance.").waitFor();
  expect(await readdir(folder)).toContain("survival");
  await question.getByRole("textbox").fill("Survival");
  // While another program has the world open, nothing of it goes.
  const inUse = await open(world("survival"));
  await question.getByRole("button", { name: "Delete" }).click();
  await question.getByText("so nothing was deleted.").waitFor();
  await inUse.close();
  expect(await readFile(world("survival"), "utf8")).toBe("a world");
  await question.getByRole("button", { name: "Delete" }).click();
  await expect.poll(cards).toEqual(["Survival copy"]);

  // Both are in the recycle bin as they were, and the copy is as it was too.
  expect((await readdir(recycleBin)).sort()).toEqual(["survival", "test"]);
  const kept = path.join(recycleBin, "survival", ".minecraft", "saves", "Oakridge", "level.dat");
  expect(await readFile(kept, "utf8")).toBe("a world");
  expect(await readFile(world("survival-copy"), "utf8")).toBe("a world");

  // A folder that cannot be used can go as well.
  await writeFile(path.join(folder, "survival-copy", "instance.json"), "{");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("button", { name: "Delete survival-copy" }).click();
  await question.getByRole("textbox").fill("survival-copy");
  await question.getByRole("button", { name: "Delete" }).click();
  await main.getByText("You have no instance yet.").waitFor();
  const title = main.getByRole("heading", { level: 1 });
  await expect.poll(() => title.evaluate((heading) => heading === document.activeElement)).toBe(true);
  expect(await readdir(folder)).toEqual([]);
  await rm(recycleBin, { recursive: true });
  await app.finish();
});
