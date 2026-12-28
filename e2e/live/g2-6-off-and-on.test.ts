import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { aMod } from "../mods";
import { fabricsLoader, latestRelease, play, startDemo, stop } from "./game";

test.skipIf(!inject("testBuild"))("G2-6 The game loads a mod that is on, and not one that is off", async () => {
  const found = await Promise.all([latestRelease(), fabricsLoader()]).catch((error: unknown) => {
    console.log(`NOT RUN: G2-6: ${String(error)}`);
  });
  if (!found) return;
  const [version, loader] = found;
  const app = await startDemo({ Newest: { version, loader } });
  const main = app.page.getByRole("main");
  const mods = path.join(app.dataFolder, "instances", "newest", ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  await writeFile(path.join(mods, "lamps.jar"), aMod("Lamps", ">=0.1.0"));
  /** Presses the switch and gives what the row says then. */
  const turn = async (says: RegExp) => {
    await main.getByRole("link", { name: /^Mods/ }).click();
    await main.getByRole("switch", { name: /^lamps\.jar/ }).click();
    await main.getByRole("group", { name: /^lamps\.jar/ }).getByText(says).waitFor();
  };
  const log = path.join(mods, "..", "logs", "latest.log");
  const read = () => readFile(log, "utf8").catch(() => "");
  const start = async () => {
    // That of the game before is not taken for this one.
    await rm(log, { force: true });
    const problem = await play(app, "Newest");
    if (!problem) await expect.poll(read, { timeout: 120_000 }).toMatch(/Setting user: Player/);
    return problem;
  };
  /** Fabric names each mod that it loads with its version. */
  const isLoaded = async () => {
    const said = await read();
    expect(said).toMatch(/Loading \d+ mods/);
    return /- a-mod 1\b/.test(said);
  };

  const problem = await start();
  if (problem) return console.log(`NOT RUN: G2-6: ${problem}`);
  expect(await isLoaded()).toBe(true);
  // The game has the file open, so it gets its new name at the end.
  await turn(/^Turned off once the game has ended/);
  expect(await readdir(mods)).toEqual(["lamps.jar"]);
  await stop(app);
  await main.getByRole("group", { name: /^lamps\.jar/ }).getByText(/^Turned off · /).waitFor();
  expect(await readdir(mods)).toEqual(["lamps.jar.disabled"]);

  expect(await start()).toBeUndefined();
  expect(await isLoaded()).toBe(false);
  await stop(app);
  await turn(/^Added by hand/);
  expect(await start()).toBeUndefined();
  expect(await isLoaded()).toBe(true);
  await stop(app);
  await app.finish();
});
