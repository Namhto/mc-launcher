import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { aMod, archive } from "./mods";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

const IRIS = "YL57xq9U";
const PACK = archive([["shaders/final.fsh", Buffer.from("light")]]);
const MODS: Mod[] = [
  {
    name: "Iris Shaders",
    id: IRIS,
    needs: ["Sodium"],
    jar: aMod("Iris", ">=0.15.0", { id: "iris" }),
    older: { game: "1.0", jar: aMod("Iris", ">=0.15.0", { id: "iris", version: "0.9", depends: { minecraft: "1.0" } }) },
  },
  { name: "Sodium", jar: aMod("Sodium", ">=0.15.0", { id: "sodium" }) },
  { name: "Haze", kind: "shader" },
  { name: "Old Lights", against: ["Sodium"], jar: aMod("Old Lights", ">=0.15.0", { id: "old-lights" }) },
];

test.skipIf(!inject("testBuild"))("G3-11 A Vanilla instance gets Fabric, Iris and Sodium in one step, and a missing build is named", async () => {
  const server = await mojang(modrinth(MODS).answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = (id: string) => path.join(dataFolder, "instances", id);
  const make = async (name: string, version: string, loader?: { kind: string; version: string }) => {
    const game = path.join(folder(name.toLowerCase()), ".minecraft");
    await mkdir(path.join(game, "shaderpacks"), { recursive: true });
    await mkdir(path.join(game, "mods"));
    await writeFile(path.join(game, "shaderpacks", "Mist.zip"), PACK);
    // It is the one in use, as soon as there is an Iris to use it.
    await mkdir(path.join(game, "config"));
    await writeFile(path.join(game, "config", "iris.properties"), "shaderPack=Mist.zip\n");
    await writeFile(path.join(game, "options.txt"), "fov:0.5\n");
    await writeFile(path.join(folder(name.toLowerCase()), "instance.json"), JSON.stringify({ schema: 1, name, game: { version, type: "release" }, loader }));
    return game;
  };
  const game = await make("PvP", "1.1");
  await writeFile(path.join(game, "mods", "lamps.jar"), aMod("Lamps", ">=0.15.0"));
  const lit = await make("Lit", "1.1", { kind: "fabric", version: LOADER });
  await writeFile(path.join(lit, "mods", "old-lights.jar"), MODS[3]!.jar!);
  const copied = await make("Copied", "1.1");
  await writeFile(path.join(copied, "mods", "iris-old.jar"), MODS[0]!.older!.jar);
  await make("Older", "1.0");
  // Its Iris is for 1.1 and turned off, as in a copied folder.
  const modded = await make("Modded", "1.0", { kind: "fabric", version: LOADER });
  await writeFile(path.join(modded, "mods", "iris.jar.disabled"), MODS[0]!.jar!);
  const kept = async (id: string) => (JSON.parse(await readFile(path.join(folder(id), "instance.json"), "utf8")) as { loader?: unknown }).loader ?? null;
  const needs = main.getByRole("region", { name: "What shader packs need" });
  const button = (name: string) => main.getByRole("button", { name, exact: true });
  const waits = main.getByRole("row", { name: "Mist", exact: true }).getByText("Waits for Iris");
  const open = async (name: string) => {
    await page.getByRole("link", { name: "Instances" }).first().click();
    await main.getByRole("link", { name: `Manage ${name}` }).click();
    await main.getByRole("link", { name: /^Shader packs/ }).click();
    await waits.waitFor();
  };
  const fits = async () => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
  };
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  // Where a build is missing the tab says which.
  await open("Older");
  await needs.getByText("Fabric does not support 1.0, so the game ignores shader packs here. A new instance can have another version.").waitFor();
  await needs.getByRole("link", { name: "New instance with mods" }).waitFor();
  await fits();
  await open("Modded");
  await needs.getByText("Iris has no build for 1.0, so the game ignores shader packs here. A new instance can have another version.").waitFor();
  expect(await needs.getByRole("button").count()).toBe(0);

  // A mod that does not go with Sodium is named before the press, and not after it.
  await open("Lit");
  await needs.getByText(/Sodium and Old Lights do not work together\./).waitFor();
  // Browse packs says what is missing, and leads back here.
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByText("For this instance. Shader packs need the mod Iris.").waitFor();
  await main.getByRole("button", { name: "Install Haze" }).waitFor();
  await main.getByRole("link", { name: "See what this instance needs" }).click();
  await button("Add Iris and Sodium").click();
  await needs.waitFor({ state: "detached" });
  expect((await readdir(path.join(lit, "mods"))).sort()).toEqual(["iris-shaders.jar", "old-lights.jar", "sodium.jar"]);

  // An Iris for another version, as in a folder that was copied, gives way to the one that fits.
  await open("Copied");
  await needs.getByText(/ The Iris that is here is for another game version and will be turned off\. /).waitFor();
  await fits();
  await button("Add Fabric, Iris and Sodium").click();
  await needs.waitFor({ state: "detached" });
  expect((await readdir(path.join(copied, "mods"))).sort()).toEqual(["iris-old.jar.disabled", "iris-shaders.jar", "sodium.jar"]);
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByText("Another version of this mod is on in its place").waitFor();

  // Why the pack is ignored, and what one press brings.
  await open("PvP");
  await needs.getByText("Shader packs need Iris, and Iris runs on Fabric").waitFor();
  await needs.getByText(/^Until Iris is there, the game ignores shader packs\. .* 1 other mod in this instance will load as well\. .* to download\.$/).waitFor();
  const add = button("Add Fabric, Iris and Sodium");
  await add.waitFor();
  await fits();
  expect(await filledActions(page)).toEqual(["Play"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);

  // It can be put away, and the menu brings it back.
  await button("Keep it vanilla").click();
  await main.getByText("Shader packs need the mod Iris.", { exact: true }).waitFor();
  expect(await needs.count()).toBe(0);
  await button("More for Shader packs").click();
  await page.getByRole("menuitem", { name: "Set up Iris" }).click();
  // So does the link on Browse shader packs, which promises to say what is needed.
  await button("Keep it vanilla").click();
  await needs.waitFor({ state: "detached" });
  await main.getByRole("link", { name: "Browse packs" }).click();
  await main.getByRole("link", { name: "See what this instance needs" }).click();
  await add.waitFor();

  // All of it or nothing: while a file is damaged, the instance stays as it is.
  MODS[1]!.isDamaged = true;
  await add.click();
  await main.getByRole("alert").filter({ hasText: "Nothing was added." }).waitFor();
  expect(await kept("pvp")).toBeNull();
  expect(await readdir(path.join(game, "mods"))).toEqual(["lamps.jar"]);
  MODS[1]!.isDamaged = false;

  await add.click();
  await main.getByText("Added. Shader packs work from the next start of the game on.").waitFor();
  await needs.waitFor({ state: "detached" });
  await waits.waitFor({ state: "detached" });
  await main.getByRole("switch", { name: "Mist", checked: true }).waitFor();
  expect(await kept("pvp")).toEqual({ kind: "fabric", version: LOADER });
  expect((await readdir(path.join(game, "mods"))).sort()).toEqual(["iris-shaders.jar", "lamps.jar", "sodium.jar"]);
  expect(await readFile(path.join(game, "options.txt"), "utf8")).toBe("fov:0.5\n");
  expect(await readdir(path.join(game, "shaderpacks"))).toEqual(["Mist.zip"]);
  await expect.poll(() => main.locator(".instance-tags").innerText()).toMatch(/Fabric/);
  await expect.poll(() => main.getByRole("link", { name: /^Mods/ }).innerText()).toMatch(/3$/);

  // Turned off it is missing again, and one press turns it on.
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByRole("switch", { name: "Iris Shaders" }).click();
  await main.getByRole("link", { name: /^Shader packs/ }).click();
  await button("Turn on Iris").click();
  await needs.waitFor({ state: "detached" });
  expect(await readdir(path.join(game, "mods"))).toContain("iris-shaders.jar");
  await app.finish();
});
