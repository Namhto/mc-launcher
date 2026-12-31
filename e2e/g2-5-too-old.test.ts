import { mkdir, readFile, stat, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { archive } from "./mods";
import { frameProblems, WIDTHS } from "./screen-rules";

const pack = (format: number) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description: "Its own words", pack_format: format } }))]]);

test.skipIf(!inject("testBuild"))("G2-5 A resource pack that is too old says so, and is turned on and off like any other", async () => {
  const source = modrinth([
    { name: "Old Bricks", kind: "resourcepack", builds: [{ game: "1.8.9" }] },
    { name: "Late Bricks", kind: "resourcepack", builds: [{ game: "26.3" }] },
  ]);
  const server = await mojang(source.answers, { "26.4.1": "2026-12-17", "26.3": "2026-09-15", "1.8.9": "2015-12-09" });
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "today");
  const game = path.join(instance, ".minecraft");
  const packs = path.join(game, "resourcepacks");
  await mkdir(packs, { recursive: true });
  await writeFile(path.join(instance, "instance.json"), JSON.stringify({ schema: 1, name: "Today", game: { version: "26.4.1", type: "release" } }));
  for (const [name, format] of [["Fits", 104], ["Behind", 97], ["Ancient", 1]] as const) await writeFile(path.join(packs, `${name}.zip`), pack(format));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const before = path.join(dataFolder, "instances", "before");
  await mkdir(path.join(before, ".minecraft", "resourcepacks"), { recursive: true });
  await writeFile(path.join(before, "instance.json"), JSON.stringify({ schema: 1, name: "Before", game: { version: "1.6.4", type: "release" } }));
  for (const name of ["Late", "Leaves"]) await writeFile(path.join(before, ".minecraft", "resourcepacks", `${name}.zip`), pack(104));
  // The game was still running when this one was removed, so it goes later, and until then its row has the button Keep it.
  const leaves = await stat(path.join(before, ".minecraft", "resourcepacks", "Leaves.zip"));
  const waitingPacks = [{ file: "Leaves.zip", stamp: `${Math.floor(leaves.mtimeMs)}-${leaves.size}`, change: "remove" }];
  await writeFile(path.join(before, "content.lock.json"), JSON.stringify({ schema: 1, content: [], waitingPacks }));
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const toggle = (name: string) => main.getByRole("switch", { name, exact: true });

  // How old a version is stands in the list of versions, which comes with the screen for a new instance.
  await main.getByRole("link", { name: "New instance" }).first().click();
  await expect.poll(() => readFile(path.join(dataFolder, "cache", "versions.json"), "utf8").catch(() => "")).toContain("1.8.9");
  await page.getByRole("navigation").getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage Today" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();

  await row("Ancient").getByText("Too old", { exact: true }).waitFor();
  await row("Ancient").getByText("Made for 1.8.9, a much older game version. You can turn it on all the same.").waitFor();
  await row("Behind").getByText("May miss textures", { exact: true }).waitFor();
  await row("Behind").getByText("Made for 26.3. Some new textures may be missing.").waitFor();
  await row("Fits").getByText("Its own words").waitFor();
  expect(await main.getByText("Too old", { exact: true }).count()).toBe(1);
  for (const size of [{ width: 960, height: 640 }, { width: 1280, height: 800 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
  }

  // The hint stops nothing.
  const written = async () => /^resourcePacks:(.*)$/m.exec(await readFile(path.join(game, "options.txt"), "utf8"))![1];
  await toggle("Ancient").click();
  await expect.poll(() => toggle("Ancient").getAttribute("aria-checked")).toBe("true");
  await row("Ancient").getByText("Many textures may be missing.").waitFor();
  await expect.poll(written).toContain('"Ancient.zip"');
  await row("Ancient").getByText("Too old", { exact: true }).waitFor();
  await toggle("Ancient").click();
  await row("Ancient").getByText("Turned off", { exact: true }).waitFor();
  await expect.poll(written).not.toContain("Ancient.zip");

  // The screen with all packs says the same.
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByRole("button", { name: "Show packs for other versions" }).click();
  await main.getByText(/^Too old · Newest is for 1\.8\.9 · /).waitFor();
  await main.getByText(/^Newest is for 26\.3 · /).waitFor();
  await main.getByRole("button", { name: "Install Old Bricks" }).click();
  await expect.poll(() => readFile(path.join(packs, "old-bricks.zip"), "utf8").catch(() => "")).toContain("Old Bricks");

  // 1.6.4 keeps to itself which pack it uses, so nothing here says that one is on.
  await page.getByRole("navigation").getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage Before" }).click();
  await main.getByRole("link", { name: "Resource packs" }).click();
  await row("Late").getByText("Made for 26.4. Some of its textures may not show.").waitFor();
  await main.getByText("This game version uses one pack at a time. Choose it in the game, under Options.").waitFor();
  expect(await main.getByRole("switch").count()).toBe(0);
  await main.getByRole("button", { name: /^Keep / }).waitFor();
  for (const size of [{ width: 960, height: 640 }, { width: 1280, height: 800 }]) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `1.6.4 at ${size.width}`).toEqual([]);
  }
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByRole("button", { name: "Show packs for other versions" }).click();
  await main.getByText("This game version uses one pack at a time. Choose a new one in the game, under Options.").waitFor();
});
