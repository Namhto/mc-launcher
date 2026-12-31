import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { aPng, archive } from "./mods";
import { frameProblems, WIDTHS } from "./screen-rules";

const pack = (description: unknown, formats: object, more: [string, Buffer][] = []) =>
  archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description, ...formats } }))], ...more]);

test.skipIf(!inject("testBuild"))("G3-7 Resource packs are listed, chosen and dropped", async () => {
  const server = await mojang(modrinth([]).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "pvp");
  const packs = path.join(instance, ".minecraft", "resourcepacks");
  const own = path.join(path.dirname(dataFolder), "own");
  await mkdir(path.join(instance, ".minecraft"), { recursive: true });
  await mkdir(own);
  await writeFile(path.join(instance, "instance.json"), JSON.stringify({ schema: 1, name: "PvP", game: { version: "1.8.9", type: "release" } }));
  const file = async (name: string, content: Buffer | string) => {
    await writeFile(path.join(own, name), content);
    return path.join(own, name);
  };
  const fancy = pack("§6Shiny §rblocks", { pack_format: 1 }, [["pack.png", aPng(64, [177, 151, 247])], ["assets/minecraft/a.txt", Buffer.from("a")]]);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const news = (text: string) => main.getByRole("status").filter({ hasText: text }).waitFor();

  // Nothing is there yet, and the menu adds the first pack beside a file that is none.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await main.getByText("No resource packs yet.").waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  const evil = archive([["pack.mcmeta", Buffer.from("{}")], ["../../../../evil.txt", Buffer.from("evil")]]);
  await app.chooses(await file("Fancy.zip", fancy), await file("evil.zip", evil), await file("notes.txt", "no pack"));
  await main.getByRole("button", { name: "More for Resource packs" }).click();
  await page.getByRole("menuitem", { name: "Add a file from this computer" }).click();
  await news("Added: Fancy");
  await row("Fancy").getByText("Shiny blocks", { exact: true }).waitFor();
  await row("Fancy").locator("img").waitFor();
  const refused = await main.getByRole("alert").allInnerTexts();
  expect(refused.join(" ")).toMatch(/evil\.zip was not added\. Some of its files .*\nnotes\.txt was not added\. A resource pack is a zip file\./);
  expect(await readdir(packs)).toEqual(["Fancy.zip"]);
  expect(await readFile(path.join(packs, "Fancy.zip"))).toEqual(fancy);
  await expect.poll(() => main.getByRole("link", { name: /^Resource packs/ }).innerText()).toMatch(/1$/);

  // What is dragged over the window is taken when the player lets go of it.
  const area = page.getByText("Let go to add the resource packs");
  const newer = await file("Newer.zip", pack({ text: "For new ", extra: ["versions"] }, { min_format: [88, 1], max_format: 104 }));
  await app.drags("over", newer);
  await area.waitFor();
  await app.drags("gone");
  await area.waitFor({ state: "detached" });
  expect(await readdir(packs)).toEqual(["Fancy.zip"]);
  await app.drags("over", newer);
  await app.drags("dropped", newer);
  await news("Added: Newer");
  await area.waitFor({ state: "detached" });
  // This game is an old one, and the row says so in the place of the words of the pack.
  await row("Newer").getByText("Made for 26.3. Some of its textures may not show.").waitFor();

  // The same file does not come twice, and another one with its name replaces nothing.
  await app.drags("dropped", newer);
  await news("In this instance already: Newer");
  await app.drags("dropped", await file("Fancy.zip", pack("Another one", { pack_format: 34, supported_formats: [34, 46] })));
  await news("Added: Fancy (1)");
  await row("Fancy (1)").waitFor();
  expect((await readdir(packs)).sort()).toEqual(["Fancy (1).zip", "Fancy.zip", "Newer.zip"]);

  // A long name moves nothing out of the window, and saying it twice brings it into view twice.
  await page.setViewportSize({ width: 960, height: 600 });
  const long = await file(`${"n".repeat(130)}.txt`, "no pack");
  for (let time = 0; time < 2; time++) {
    await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
    await app.drags("dropped", long);
    await expect.poll(() => main.getByRole("alert").filter({ hasText: "nnn" }).evaluate((one) => one.getBoundingClientRect().top)).toBeGreaterThanOrEqual(0);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }
  await page.setViewportSize({ width: 1280, height: 800 });

  // What the player puts there is listed when they come back. A folder is a pack as well, and wide words stay in the window.
  await mkdir(path.join(packs, "W".repeat(120)));
  await writeFile(path.join(packs, "W".repeat(120), "pack.mcmeta"), JSON.stringify({ pack: { pack_format: 1, description: "\u{fdfd}".repeat(100) } }));
  await writeFile(path.join(packs, "broken.zip"), "no archive");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await row("broken").getByText("The file is damaged, or another program uses it").waitFor();
  await main.getByRole("button", { name: "More for Resource packs" }).click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions and formats" }).click();
  for (const [name, formats] of [["Fancy", "1"], ["Newer", "88.1–104"], ["Fancy (1)", "34–46"], ["broken", "Not given"]] as const) {
    expect(await row(name).getByRole("cell").nth(2).innerText()).toBe(formats);
  }
  for (const size of [{ width: 1280, height: 800 }, { width: 960, height: 600 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }
  await row("Newer").getByText("88.1–104").filter({ visible: true }).waitFor();

  await main.getByRole("button", { name: "More for Resource packs" }).click();
  await app.opensOutside(page.getByRole("menuitem", { name: "Open the resource packs folder" }), packs);
  await app.finish();
});
