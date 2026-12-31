import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { mojang } from "./mojang";
import { aPng, archive } from "./mods";
import { filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

/** As many shader packs are: with everything in a folder that has the name of the pack. */
const file = (content: string) => archive([["Pack/shaders/final.fsh", Buffer.from(content)]]);
const pack = (name: string, more: Partial<Mod> = {}): Mod => ({ name, kind: "shader", jar: file(`${name}, the first`), ...more });

const PACKS: Mod[] = [
  pack("Soft Light", { categories: ["vanilla-like", "low", "medium"], downloads: 900, icon: aPng(64, [177, 151, 247]), newerJar: file("Soft Light, the second") }),
  pack("Deep Water", { categories: ["semi-realistic", "high"], downloads: 800 }),
  pack("Violet Fog", { categories: ["fantasy", "medium"], downloads: 700 }),
  pack("Old Sun", { categories: ["realistic", "screenshot"], downloads: 10_000, builds: [{ game: "1.0" }] }),
  // Only OptiFine reads this one.
  pack("Other Loader", { downloads: 20_000, builds: [{ loader: "optifine" }] }),
  ...Array.from({ length: 12 }, (_, at) => pack(`Part ${at + 1}`, { categories: ["cartoon", "potato"], downloads: 100 - at })),
  pack("W".repeat(90), { downloads: 1 }),
  { name: "Bricks", kind: "resourcepack", downloads: 30_000 },
];

test.skipIf(!inject("testBuild"))("G3-10 Shader packs are added, found on Modrinth, updated and removed", async () => {
  const server = await mojang(modrinth(PACKS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" });
  const { page, dataFolder, recycleBin } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "pvp");
  const game = path.join(instance, ".minecraft");
  const packs = path.join(game, "shaderpacks");
  const own = path.join(path.dirname(dataFolder), "own");
  await mkdir(path.join(game, "config"), { recursive: true });
  await mkdir(own);
  await writeFile(path.join(instance, "instance.json"), JSON.stringify({ schema: 1, name: "PvP", game: { version: "1.1", type: "release" } }));
  await writeFile(path.join(game, "stand-in-java.txt"), "wait\n");
  const ownFile = async (name: string, content: Buffer) => {
    await writeFile(path.join(own, name), content);
    return path.join(own, name);
  };
  const files = async () => (await readdir(packs)).sort();
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const row = (name: string) => main.getByRole("row", { name, exact: true });
  const back = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const menu = async (of: string, entry: string) => {
    await button(`More for ${of}`).click();
    await page.getByRole("menuitem", { name: entry }).click();
  };
  const fits = async () => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
  };
  await page.setViewportSize({ width: 1280, height: 800 });
  await back();

  // Nothing is there yet. A file of the player comes in, and a resource pack does not.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("link", { name: "Shader packs" }).click();
  await main.getByText(/^No shader packs yet\. .* need the mod Iris\./).waitFor();
  await fits();
  const resources = archive([["pack.mcmeta", Buffer.from("{}")], ["assets/minecraft/shaders/core/a.fsh", Buffer.from("a")]]);
  await app.chooses(await ownFile("Mine.zip", file("My own")), await ownFile("Resources.zip", resources));
  await menu("Shader packs", "Add a file from this computer");
  await main.getByRole("status").filter({ hasText: "Added: Mine" }).waitFor();
  await main.getByRole("alert").filter({ hasText: /^Resources\.zip was not added, because Iris would find no shader pack in it\./ }).waitFor();
  await row("Mine").getByText("Added by hand").waitFor();
  expect(await files()).toEqual(["Mine.zip"]);
  await expect.poll(() => main.getByRole("link", { name: /^Shader packs/ }).innerText()).toMatch(/1$/);
  await app.drags("dropped", await ownFile("Dropped.zip", file("Dropped")));
  await main.getByRole("status").filter({ hasText: "Added: Dropped" }).waitFor();
  expect(await files()).toEqual(["Dropped.zip", "Mine.zip"]);
  await main.getByText("Shader packs need the mod Iris. Choose a pack in the game, under Options, Video Settings.").waitFor();

  // On Modrinth there are those that Iris reads, for the version of this instance.
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByRole("heading", { name: "Browse shader packs" }).waitFor();
  const shown = main.locator(".rows .row-name");
  const names = () => shown.allInnerTexts();
  await expect.poll(() => main.locator(".pages p").innerText()).toBe("1 to 10 of 16");
  expect((await names()).slice(0, 4)).toEqual(["Soft Light", "Deep Water", "Violet Fog", "Part 1"]);
  await main.getByText(/^Vanilla-like · Any graphics card · /).waitFor();
  expect(await filledActions(page)).toEqual([]);
  await fits();
  await main.getByRole("checkbox", { name: "Realistic" }).check();
  await expect.poll(names).toEqual(["Deep Water"]);
  await main.getByRole("checkbox", { name: "Realistic" }).uncheck();
  // Somebody with a medium card can use those for any card as well.
  await main.getByRole("checkbox", { name: "Medium" }).check();
  await expect.poll(() => main.locator(".pages p").innerText()).toBe("1 to 10 of 14");
  expect((await names()).slice(0, 3)).toEqual(["Soft Light", "Violet Fog", "Part 1"]);
  await main.getByRole("checkbox", { name: "Fantasy" }).check();
  await expect.poll(names).toEqual(["Violet Fog"]);
  await main.getByRole("checkbox", { name: "Fantasy" }).uncheck();
  await main.getByRole("checkbox", { name: "Medium" }).uncheck();

  // One for another version says which, and comes all the same.
  await main.getByRole("searchbox").fill("sun");
  await main.getByText("No shader pack for this game version fits. 1 that is made for another one does.").waitFor();
  await button("Show packs for other versions").click();
  await main.getByText(/^Newest is for 1\.0 · Realistic · Strong graphics card · /).waitFor();
  const installed = (name: string) => main.locator(".rows .row").filter({ hasText: name }).getByText("Installed", { exact: true }).waitFor();
  await button("Install Old Sun").click();
  await installed("Old Sun");
  await main.getByRole("searchbox").fill("soft");
  await button("Install Soft Light").click();
  await installed("Soft Light");
  expect(await files()).toEqual(["Dropped.zip", "Mine.zip", "old-sun.zip", "soft-light.zip"]);
  const locked = async () => {
    const lock = JSON.parse(await readFile(path.join(instance, "content.lock.json"), "utf8")) as { content: { kind: string; file: string }[] };
    return lock.content.map(({ kind, file }) => `${kind} ${file}`);
  };
  expect(await locked()).toEqual(["old-sun", "soft-light"].map((name) => `shaderpack shaderpacks/${name}.zip`));

  // The tab has them, with the icon of the project. Iris goes on with the pack that the player has chosen there.
  await main.getByRole("link", { name: "PvP" }).click();
  await row("Soft Light").locator("img").waitFor();
  await writeFile(path.join(game, "config", "iris.properties"), "enableShaders=true\nshaderPack=soft-light.zip\n");
  await writeFile(path.join(packs, "soft-light.zip.txt"), "GLOW=2\n");
  PACKS[0]!.hasNewer = true;
  await menu("Shader packs", "Check for updates now");
  await main.getByText("1 update available.").waitFor();
  await fits();
  await menu("Soft Light", "Update this pack");
  await main.getByText("Updated: Soft Light", { exact: true }).waitFor();
  expect(await files()).toEqual(["Dropped.zip", "Mine.zip", "old-sun.zip", "soft-light-2.zip", "soft-light-2.zip.txt"]);
  expect(await readFile(path.join(packs, "soft-light-2.zip"))).toEqual(PACKS[0]!.newerJar);
  expect(await readFile(path.join(game, "config", "iris.properties"), "utf8")).toBe("enableShaders=true\nshaderPack=soft-light-2.zip\n");
  await button("More for Shader packs").click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions" }).click();
  await fits();

  // One is removed from the menu of its row, and one while the game runs, which has it for so long. Another one is kept.
  const remove = async (name: string) => {
    await menu(name, "Remove");
    await page.getByRole("dialog", { name: `Remove ${name}?` }).getByRole("button", { name: "Remove" }).click();
  };
  await remove("Mine");
  await main.getByText("Removed: Mine").waitFor();
  expect(await readdir(recycleBin)).toEqual(["Mine.zip"]);
  await button("Play PvP").click();
  await button("Stop game").waitFor({ timeout: 30_000 });
  await remove("Old Sun");
  await row("Old Sun").getByText("Removed once the game has ended").waitFor();
  await remove("Dropped");
  await button("Keep Dropped").click();
  await row("Dropped").getByText("Added by hand").waitFor();
  expect(await files()).toContain("old-sun.zip");
  await fits();
  await button("Stop game").click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await row("Old Sun").waitFor({ state: "detached", timeout: 20_000 });
  expect(await files()).toEqual(["Dropped.zip", "soft-light-2.zip", "soft-light-2.zip.txt"]);
  expect(await locked()).toEqual(["shaderpack shaderpacks/soft-light-2.zip"]);

  await button("More for Shader packs").click();
  await app.opensOutside(page.getByRole("menuitem", { name: "Open the shader packs folder" }), packs);
  await app.finish();
});
