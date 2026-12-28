import { createHash } from "node:crypto";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { expect, inject, onTestFinished, test } from "vitest";
import { filesIn, latestRelease, OLD, play, startDemo, stop } from "./game";

/** The hash of every file in a folder, by its path in there, without those whose path begins with one of `but`. */
async function hashes(folder: string, but: string[] = []) {
  const found = new Map<string, string>();
  for (const file of (await filesIn(folder)).sort()) {
    const name = path.relative(folder, file);
    if (but.some((start) => name.startsWith(start))) continue;
    found.set(name, createHash("sha1").update(await readFile(file)).digest("hex"));
  }
  return found;
}

test.skipIf(!inject("testBuild"))("G1-4 The real game of two versions at once writes into its own instance only", async () => {
  const latest = await latestRelease().catch((error: unknown) => {
    console.log(`NOT RUN: G1-4: ${String(error)}`);
  });
  if (!latest) return;
  // Where the game would write if nobody named a folder to it. Whoever runs this may be playing with the
  // launcher of Mojang, so the game gets an empty one in place of theirs.
  const appData = await mkdtemp(path.join(tmpdir(), "mc-launcher-e2e-appdata-"));
  onTestFinished(() => rm(appData, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }));
  const app = await startDemo({ Newest: latest, Old: OLD }, { APPDATA: appData });
  const names = ["Newest", "Old"];
  const instance = (name: string) => path.join(app.dataFolder, "instances", name.toLowerCase());
  const select = (name: string) =>
    app.page.evaluate((id) => void (window.location.hash = `#/instance/${id}/logs`), name.toLowerCase());
  const stopOf = async (name: string) => {
    await select(name);
    await stop(app);
  };
  // Whatever is fetched is there after this.
  for (const name of names) {
    const problem = await play(app, name);
    if (problem) return console.log(`NOT RUN: G1-4: ${problem}`);
    await stopOf(name);
  }
  // All but the two folders, the log of the launcher, and its mark that the data folder is in use, which nobody
  // else can read.
  const outside = () => hashes(app.dataFolder, ["instances", path.join("logs", "launcher."), "launcher.lock"]);
  const before = await outside();
  const instances = await readdir(path.join(app.dataFolder, "instances"));

  for (const name of names) expect(await play(app, name)).toBeUndefined();
  await app.page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: /^Running/ }).nth(1).waitFor();
  // Long enough for both to be at their first screen, where the last files are written.
  await sleep(20_000);
  for (const name of names) await stopOf(name);

  expect(await outside()).toEqual(before);
  expect(await readdir(appData)).not.toContain(".minecraft");
  expect(await readdir(path.join(app.dataFolder, "instances"))).toEqual(instances);
  console.log(`G1-4: ${before.size} files outside of the two instances are as they were`);

  // Another option and a new world in one, which is then played.
  const rest = await hashes(instance("Old"));
  const game = path.join(instance("Newest"), ".minecraft");
  await writeFile(path.join(game, "options.txt"), "soundCategory_master:0.0\nsoundCategory_music:0.0\nfov:0.5\n");
  await mkdir(path.join(game, "saves", "World"), { recursive: true });
  await writeFile(path.join(game, "saves", "World", "level.dat"), "a world");
  expect(await play(app, "Newest")).toBeUndefined();
  await stopOf("Newest");
  expect(await hashes(instance("Old"))).toEqual(rest);
  await app.finish();
});
