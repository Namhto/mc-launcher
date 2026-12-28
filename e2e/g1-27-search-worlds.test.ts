import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

/** A `level.dat` as the game writes it, with nothing in it but the name of the world. */
function levelDat(name: string) {
  const text = (value: string) => Buffer.concat([Buffer.from([0, Buffer.byteLength(value)]), Buffer.from(value)]);
  const [end, string, compound] = [0, 8, 10].map((tag) => Buffer.from([tag])) as [Buffer, Buffer, Buffer];
  return gzipSync(
    Buffer.concat([compound, text(""), compound, text("Data"), string, text("LevelName"), text(name), end, end]),
  );
}

test("G1-27 The search finds an instance by its worlds, until that is switched off", async () => {
  const app = await startApp(inject("executable"));
  const { page, dataFolder } = app;
  const make = async (id: string, name: string, worlds: Record<string, Buffer | string>) => {
    const folder = path.join(dataFolder, "instances", id);
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name, game: { version: "1.1", type: "release" } }));
    for (const [world, level] of Object.entries(worlds)) {
      await mkdir(path.join(folder, ".minecraft", "saves", world), { recursive: true });
      await writeFile(path.join(folder, ".minecraft", "saves", world, "level.dat"), level);
    }
  };
  await make("survival", "Survival", { "New World": levelDat("Été village"), Farm: levelDat("Farm") });
  await make("pvp", "PvP", { "Village of old": "this file is damaged" });
  await make("village", "Village life", { a: levelDat("Another village") });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const main = page.getByRole("main");
  const names = () => main.getByRole("heading", { level: 2 }).allInnerTexts();
  const card = (name: string) => main.getByRole("listitem").filter({ has: page.getByRole("link", { name, exact: true }) });
  await expect.poll(names).toEqual(["PvP", "Survival", "Village life"]);

  // By the name that the game shows, or that of the folder when the file cannot be read.
  await main.getByRole("searchbox", { name: "Search instances and worlds" }).fill("village");
  await card("Survival").getByText("World: Été village").waitFor();
  await card("PvP").getByText("World: Village of old").waitFor();
  expect(await card("Village life").innerText()).toContain("1 world");
  await main.getByRole("searchbox").fill("new world");
  await main.getByText("No instance or world fits what you are looking for.").waitFor();
  // One that is put there meanwhile is found when the player comes back to the window.
  await make("pvp", "PvP", { arena: levelDat("New world of blocks") });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await card("PvP").getByText("World: New world of blocks").waitFor();

  await page.getByRole("link", { name: "Settings" }).click();
  await main.getByText("More options").click();
  await main.getByRole("switch", { name: "Search in world names" }).click();
  await expect.poll(() => main.getByRole("switch").getAttribute("aria-checked")).toBe("false");
  await app.finish();
  const again = await startApp(inject("executable"), dataFolder);
  const later = again.page.getByRole("main");
  await later.getByRole("searchbox", { name: "Search instances", exact: true }).fill("village");
  await expect.poll(() => later.getByRole("heading", { level: 2 }).allInnerTexts()).toEqual(["Village life"]);
  await again.finish();
});
