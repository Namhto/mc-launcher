import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { archive } from "./mods";
import { frameProblems, WIDTHS } from "./screen-rules";

const pack = (description: string) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description, pack_format: 1 } }))]]);

test.skipIf(!inject("testBuild"))("G3-9 Resource packs are turned on, ordered and removed, also while the game runs", async () => {
  const server = await mojang(modrinth([]).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" });
  const { page, dataFolder, recycleBin } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "pvp");
  const game = path.join(folder, ".minecraft");
  const packs = path.join(game, "resourcepacks");
  const own = path.join(path.dirname(dataFolder), "own");
  await mkdir(packs, { recursive: true });
  await mkdir(own);
  await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: "PvP", game: { version: "1.1", type: "release" } }));
  await writeFile(path.join(game, "stand-in-java.txt"), "wait\n");
  const names = ["Bricks", "Clouds", "Doors"];
  for (const name of names) await writeFile(path.join(packs, `${name}.zip`), pack(`New ${name.toLowerCase()}`));
  const options = path.join(game, "options.txt");
  /** What the game has in its file: the pack that wins stands last there. One that the launcher has turned on has two names. */
  const written = async () => /^resourcePacks:(.*)$/m.exec(await readFile(options, "utf8"))![1];
  await writeFile(options, 'version:4600\r\nresourcePacks:["vanilla","file/Bricks.zip","file/Clouds.zip"]\r\nfov:0.5\r\n');
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const toggle = (name: string) => main.getByRole("switch", { name, exact: true });
  const move = (name: string, to: "up" | "down") => main.getByRole("button", { name: `Move ${name} ${to}`, exact: true });
  /** The packs from the top, with the place of each that is on. */
  const list = async () =>
    (await main.getByRole("row").evaluateAll((rows) => rows.slice(1).map((one) => `${one.querySelector(".packs-place")!.textContent} ${one.getAttribute("aria-label")}`))).join(", ");
  const hasKeyboard = (one: ReturnType<typeof toggle>) => one.evaluate((element) => element === document.activeElement);
  const remove = async (name: string) => {
    await main.getByRole("button", { name: `More for ${name}`, exact: true }).click();
    await page.getByRole("menuitem", { name: "Remove" }).click();
    return page.getByRole("dialog", { name: `Remove ${name}?` });
  };

  // What the game has written is what the list says.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await expect.poll(list).toBe("1 Clouds, 2 Bricks,  Doors");
  await row("Doors").getByText("Turned off", { exact: true }).waitFor();
  await main.getByText("When two packs change the same texture, the one higher in the list wins.").waitFor();

  // With the keyboard alone: one that is turned on wins, and takes the keyboard along.
  await toggle("Doors").focus();
  await page.keyboard.press("Space");
  await expect.poll(list).toBe("1 Doors, 2 Clouds, 3 Bricks");
  expect(await written()).toBe('["vanilla","file/Bricks.zip","file/Clouds.zip","Doors.zip","file/Doors.zip"]');
  expect(await hasKeyboard(toggle("Doors"))).toBe(true);
  await move("Doors", "down").focus();
  await page.keyboard.press("Enter");
  await expect.poll(list).toBe("1 Clouds, 2 Doors, 3 Bricks");
  expect(await hasKeyboard(move("Doors", "down"))).toBe(true);
  await page.keyboard.press("ArrowDown");
  await expect.poll(list).toBe("1 Clouds, 2 Bricks, 3 Doors");
  expect(await hasKeyboard(move("Doors", "down"))).toBe(true);
  await page.keyboard.press("ArrowUp");
  await expect.poll(list).toBe("1 Clouds, 2 Doors, 3 Bricks");
  // And with the pointer.
  await move("Bricks", "up").click();
  await expect.poll(list).toBe("1 Clouds, 2 Bricks, 3 Doors");
  expect(await written()).toBe('["vanilla","Doors.zip","file/Doors.zip","file/Bricks.zip","file/Clouds.zip"]');
  await toggle("Bricks").click();
  await expect.poll(list).toBe("1 Clouds, 2 Doors,  Bricks");
  expect(await readFile(options, "utf8")).toMatch(/^version:4600\r\n.*\r\nfov:0\.5\r\n/s);

  // The game has changed the list, and the player comes back.
  await writeFile(options, 'version:4600\r\nresourcePacks:["vanilla","file/Clouds.zip","file/Bricks.zip"]\r\n');
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect.poll(list).toBe("1 Bricks, 2 Clouds,  Doors");

  // A new pack is on, and wins.
  await writeFile(path.join(own, "Apples.zip"), pack("New apples"));
  await app.drags("dropped", path.join(own, "Apples.zip"));
  await expect.poll(list).toBe("1 Apples, 2 Bricks, 3 Clouds,  Doors");
  expect(await written()).toBe('["vanilla","file/Clouds.zip","file/Bricks.zip","Apples.zip","file/Apples.zip"]');
  for (const size of [{ width: 1280, height: 800 }, { width: 960, height: 600 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }

  // Removing asks first, and the file can be had back.
  let dialog = await remove("Bricks");
  await dialog.getByText("Its file goes to the recycle bin. You can get it back from there.").waitFor();
  await dialog.getByRole("button", { name: "Remove" }).click();
  await main.getByText("Removed: Bricks").waitFor();
  await expect.poll(list).toBe("1 Apples, 2 Clouds,  Doors");
  expect(await readdir(recycleBin)).toEqual(["Bricks.zip"]);
  expect(await written()).toBe('["vanilla","file/Clouds.zip","Apples.zip","file/Apples.zip"]');
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect.poll(() => main.getByRole("navigation").getByRole("link", { name: /^Resource packs/ }).innerText()).toMatch(/3$/);

  // While the game runs nothing is written, and the rows say what comes.
  const before = await readFile(options, "utf8");
  await main.getByRole("button", { name: "Play PvP" }).click();
  await main.getByRole("button", { name: "Stop game" }).waitFor({ timeout: 30_000 });
  await toggle("Doors").click();
  await row("Doors").getByText("Turned on once the game has ended").waitFor();
  expect(await move("Clouds", "up").getAttribute("aria-disabled")).toBe("true");
  dialog = await remove("Clouds");
  await dialog.getByText("Its file goes to the recycle bin once the game has ended.").waitFor();
  await dialog.getByRole("button", { name: "Remove" }).click();
  await row("Clouds").getByText("Removed once the game has ended").waitFor();
  await writeFile(path.join(own, "Eggs.zip"), pack("New eggs"));
  await app.drags("dropped", path.join(own, "Eggs.zip"));
  await row("Eggs").getByText("Turned on once the game has ended").waitFor();
  expect(await readFile(options, "utf8")).toBe(before);
  for (const size of [{ width: 960, height: 600 }, { width: 1280, height: 800 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }
  await main.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await expect.poll(list, { timeout: 20_000 }).toBe("1 Eggs, 2 Doors, 3 Apples");
  expect(await written()).toBe('["vanilla","Apples.zip","file/Apples.zip","Doors.zip","file/Doors.zip","Eggs.zip","file/Eggs.zip"]');
  expect((await readdir(recycleBin)).sort()).toEqual(["Bricks.zip", "Clouds.zip"]);

  // In a long list the player stays where they are while they turn on one after the other with the pointer.
  for (let at = 10; at < 30; at++) await writeFile(path.join(packs, `Part ${at}.zip`), pack(`Part ${at}`));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  for (const name of ["Part 27", "Part 20"]) {
    await toggle(name).evaluate((element) => element.scrollIntoView({ block: "center" }));
    const place = () => page.evaluate(() => document.scrollingElement!.scrollTop);
    const from = await place();
    const box = (await toggle(name).boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect.poll(list).toMatch(new RegExp(`^1 ${name}, `));
    expect(Math.abs((await place()) - from), name).toBeLessThan(150);
  }
  await app.finish();
});
