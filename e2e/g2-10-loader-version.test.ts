import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { aMod } from "./mods";
import { LOADER, mojang, OLDER_LOADER } from "./mojang";
import { filledActions, frameProblems, WIDTHS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-10 Another version of Fabric keeps the mods and says which need a newer one", async () => {
  const server = await mojang();
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "fabric");
  const mods = path.join(folder, ".minecraft", "mods");
  const file = path.join(folder, "instance.json");
  const loader = (version: string) => ({ kind: "fabric", version });
  const kept = { schema: 1, name: "Fabric 1.1", game: { version: "1.1", type: "release" }, loader: loader(LOADER) };
  await mkdir(mods, { recursive: true });
  await writeFile(file, JSON.stringify(kept));
  await writeFile(path.join(mods, "lamps.jar"), aMod("Lamps", ">=0.20.0"));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Fabric 1.1" }).click();
  await main.getByRole("link", { name: "Settings" }).click();

  await main.getByText("More options").click();
  const versions = main.getByRole("combobox", { name: "Fabric Loader" });
  await expect.poll(() => versions.innerText(), { timeout: 10_000 }).toBe(`${LOADER}, recommended`);
  // The usual value is there as a whole.
  const cut = versions.locator("span").evaluateAll((parts) => parts.filter((part) => part.scrollWidth > part.clientWidth).length);
  expect(await cut).toBe(0);
  const warning = main.getByText("Lamps needs Fabric Loader 0.20.0 or newer.");
  expect(await warning.count()).toBe(0);

  await choose(versions, OLDER_LOADER);
  await warning.waitFor();
  await expect.poll(async () => JSON.parse(await readFile(file, "utf8")) as unknown).toEqual({ ...kept, loader: loader(OLDER_LOADER) });
  expect(await readdir(mods)).toEqual(["lamps.jar"]);
  expect(await filledActions(page)).toEqual(["Sign in"]);
  expect(await frameProblems(page, { width: WIDTHS.form, head: WIDTHS.list })).toEqual([]);

  // What the older one needs is fetched, here by the check of the files.
  await main.getByRole("button", { name: /^Check game files/ }).click();
  await main.getByText(/^Downloaded again: /).waitFor({ timeout: 20_000 });
  expect(await readdir(path.join(dataFolder, "shared", "versions"))).toContain(`fabric-loader-${OLDER_LOADER}-1.1`);

  await choose(versions, `${LOADER}, recommended`);
  await expect.poll(() => warning.count()).toBe(0);
  await expect.poll(async () => JSON.parse(await readFile(file, "utf8")) as unknown).toEqual(kept);

  // A new instance can begin with another version.
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByRole("radio", { name: /^Modded/ }).check();
  await main.getByRole("textbox", { name: "Name", exact: true }).fill("Older");
  await main.getByText("More options").click();
  await choose(versions, OLDER_LOADER);
  await main.getByText("Changed").waitFor();
  await main.getByRole("button", { name: "Create instance" }).click();
  // Its mods are the next thing.
  await main.getByRole("heading", { level: 1, name: /^Add mods/ }).waitFor();
  const made = await readFile(path.join(dataFolder, "instances", "older", "instance.json"), "utf8");
  expect(JSON.parse(made)).toMatchObject({ loader: loader(OLDER_LOADER) });
  await app.finish();
});
