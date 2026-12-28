import { chmod, mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-11 Fabric is added to an instance and removed again, and nothing else changes", async () => {
  const server = await mojang();
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "survival");
  const game = path.join(folder, ".minecraft");
  const files: Record<string, Buffer> = {
    "options.txt": Buffer.from("fov:0.5\n"),
    "saves/Oakridge/level.dat": Buffer.from("a world"),
    "resourcepacks/Faithful.zip": Buffer.from("a pack"),
    "mods/lamps.jar": aMod("Lamps", ">=0.15.0"),
    "mods/zoom.jar.disabled": aMod("Zoom", ">=0.15.0"),
  };
  for (const [name, content] of Object.entries(files)) {
    await mkdir(path.dirname(path.join(game, name)), { recursive: true });
    await writeFile(path.join(game, name), content);
  }
  const vanilla = { schema: 1, name: "Survival", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(vanilla));
  const kept = async () => JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8")) as unknown;
  const nothingElseChanged = async () => {
    const all = await readdir(game, { recursive: true, withFileTypes: true });
    const there = all.filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
    const names = there.map((file) => path.relative(game, file).replaceAll("\\", "/"));
    expect(names.sort()).toEqual(Object.keys(files).sort());
    for (const [name, content] of Object.entries(files)) expect(content.equals(await readFile(path.join(game, name)))).toBe(true);
  };
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Survival" }).click();
  await main.getByText("More options").click();

  // It says why the mods do not load, and one press is enough.
  const add = main.getByRole("button", { name: /^Add Fabric/ });
  await main.getByText("2 mods in this instance do not load without it.").waitFor();
  // While the file cannot be written, the reason stands below, and nothing says that it was added.
  const file = path.join(folder, "instance.json");
  await chmod(file, 0o444);
  await add.click();
  await main.getByText(/^MC Launcher could not save the file instance\.json/).waitFor();
  expect(await main.getByText(/^Fabric was added/).count()).toBe(0);
  expect(await kept()).toEqual(vanilla);
  await chmod(file, 0o666);

  const place = (await add.boundingBox())!.y;
  await add.click();
  await main.getByText("Fabric was added. Play downloads what is missing.").waitFor();
  await expect.poll(kept).toEqual({ ...vanilla, loader: { kind: "fabric", version: LOADER } });
  // The button is where it was, for a second press.
  expect((await main.getByRole("button", { name: /^Remove Fabric/ }).boundingBox())!.y).toBe(place);
  const tags = main.locator(".instance-tags");
  await expect.poll(() => tags.innerText()).toMatch(/Fabric/);
  await nothingElseChanged();
  expect(await filledActions(page)).toEqual(["Sign in"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  expect(await frameProblems(page, { width: WIDTHS.form, head: WIDTHS.list })).toEqual([]);
  await main.getByRole("button", { name: /^Check game files/ }).click();
  await main.getByText(/^Downloaded again: /).waitFor({ timeout: 20_000 });
  expect(await readdir(path.join(dataFolder, "shared", "versions"))).toContain(`fabric-loader-${LOADER}-1.1`);

  // To remove it is a question, and Cancel leaves it.
  const remove = main.getByRole("button", { name: /^Remove Fabric/ });
  await remove.click();
  const question = page.getByRole("dialog", { name: "Remove Fabric from Survival?" });
  await question.getByText(/^Its 2 mods stay in the folder but do not load without Fabric\./).waitFor();
  await question.getByText("A world loses the blocks and items of mods when you play it without them.").waitFor();
  await question.getByRole("button", { name: "Cancel" }).click();
  await remove.click();
  await question.getByRole("button", { name: "Remove Fabric" }).click();
  await main.getByText("Fabric was removed.").waitFor();
  await expect.poll(kept).toEqual(vanilla);
  await expect.poll(() => tags.innerText()).toMatch(/Vanilla/);
  await add.waitFor();
  await nothingElseChanged();
  await app.finish();
});
