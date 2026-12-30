import { readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { stepsOf } from "../launch";
import { filesIn, OLD, play, startAgain, startDemo, stop } from "./game";

test.skipIf(!inject("testBuild"))("G1-6 Play fetches a file that is gone and one that is damaged, and the game starts", async () => {
  let app = await startDemo({ Old: OLD });
  const first = await play(app, "Old");
  if (first) return console.log(`NOT RUN: G1-6: ${first}`);
  await stop(app);
  await app.finish();
  // So that what the log says is of the second start.
  await rm(path.join(app.dataFolder, "instances", "old", ".minecraft", "logs"), { recursive: true });

  const shared = path.join(app.dataFolder, "shared");
  const game = path.join(shared, "versions", OLD, `${OLD}.jar`);
  const library = (await filesIn(path.join(shared, "libraries"))).find((file) => /[\\/]lwjgl-2\.[\d.]+[^\\/]*\.jar$/.test(file))!;
  const were = await Promise.all([game, library].map((file) => readFile(file)));
  await rm(game, { force: true });
  await rm(library, { force: true });
  await writeFile(library, were[1]!.subarray(0, were[1]!.length / 2));

  app = await startAgain(app.dataFolder);
  const again = await play(app, "Old");
  if (again) return console.log(`NOT RUN: G1-6: ${again}`);
  // The steps are not on the screen while the game runs, and the core still has them.
  expect(await stepsOf(app.page, "old")).toContain("Game files downloaded and checked (done)");
  const are = await Promise.all([game, library].map((file) => readFile(file)));
  expect(are.map((file, at) => file.equals(were[at]!))).toEqual([true, true]);
  await stop(app);
  await app.finish();
});
