import { chmod, mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { modrinth } from "./modrinth";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-22 An empty Mods tab says what to do next", async () => {
  const source = modrinth([{ name: "Lamps", downloads: 10 }]);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const fileOf = (id: string) => path.join(dataFolder, "instances", id, "instance.json");
  const kept = async (id: string) => JSON.parse(await readFile(fileOf(id), "utf8")) as unknown;
  const vanilla = (name: string, version = "1.1") => ({ schema: 1, name, game: { version, type: "release" } });
  const fabric = { kind: "fabric", version: LOADER };
  for (const [name, version] of [["Plain"], ["Filled"], ["Early", "1.0"]] as const) {
    await mkdir(path.join(dataFolder, "instances", name.toLowerCase(), ".minecraft", "mods"), { recursive: true });
    await writeFile(fileOf(name.toLowerCase()), JSON.stringify(vanilla(name, version)));
  }
  for (const name of ["Lamps", "Zoom"]) {
    await writeFile(path.join(dataFolder, "instances", "filled", ".minecraft", "mods", `${name}.jar`), aMod(name, ">=0.15.0"));
  }
  const look = async () => {
    for (const window of WINDOWS) {
      await page.setViewportSize(window);
      expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[0]!);
    expect(await filledActions(page)).toEqual(["Sign in"]);
    expect(await main.innerText()).not.toMatch(TECHNICAL);
  };
  const tab = main.getByRole("navigation").getByRole("link", { name: /^Mods/ });
  const openMods = async (name: string) => {
    await main.getByRole("link", { name: `Manage ${name}` }).click();
    // The link opens the settings of a Vanilla instance.
    await main.getByRole("slider").waitFor();
    await tab.click();
  };
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  await openMods("Plain");
  await main.getByRole("heading", { name: "No mods yet" }).waitFor();
  await main.getByText(/^Mods need Fabric, a small add-on that loads them\./).waitFor();
  await look();
  const add = main.getByRole("button", { name: "Add Fabric and choose mods" });
  await chmod(fileOf("plain"), 0o444);
  await add.click();
  await main.getByText(/^MC Launcher could not save the file instance\.json/).waitFor();
  expect(await kept("plain")).toEqual(vanilla("Plain"));
  await look();
  await chmod(fileOf("plain"), 0o666);
  await add.click();
  await main.getByRole("heading", { name: "Add mods" }).waitFor();
  await main.getByText("Lamps", { exact: true }).waitFor();
  expect(await kept("plain")).toEqual({ ...vanilla("Plain"), loader: fabric });

  // The way back is to the Mods tab, which has one sentence and one button now.
  await main.getByRole("link", { name: "Plain" }).click();
  await main.getByText("No mods yet. They change how the game looks and plays, or add things to it.").waitFor();
  expect(await main.getByRole("link", { name: "Add mods" }).count()).toBe(1);
  await look();

  // Mods that are there already are shown after it, and the keyboard is with them.
  await main.getByRole("link", { name: "Instances" }).click();
  await openMods("Filled");
  await main.getByRole("heading", { name: "2 mods do not load" }).waitFor();
  await look();
  await main.getByRole("button", { name: "Add Fabric" }).press("Enter");
  await main.getByRole("row", { name: "Zoom", exact: true }).waitFor();
  expect(await page.evaluate(() => document.activeElement?.getAttribute("aria-label"))).toBe("Mods");
  expect(await kept("filled")).toEqual({ ...vanilla("Filled"), loader: fabric });

  await main.getByRole("link", { name: "Instances" }).click();
  await openMods("Early");
  await main.getByText(/Fabric does not support 1\.0\./).waitFor();
  expect(await main.getByRole("button", { name: /Fabric/ }).count()).toBe(0);
  await look();
  await main.getByRole("link", { name: "New instance with mods" }).click();
  await expect.poll(() => main.getByRole("radio", { name: /^Modded/ }).isChecked()).toBe(true);
  await app.finish();
});
