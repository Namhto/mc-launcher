import { readdirSync } from "node:fs";
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

test("G0-8 The first run makes the data folder, and the next one keeps it", async () => {
  const first = await startApp(inject("executable"));
  const { dataFolder } = first;

  const within = (...folder: string[]) => readdirSync(path.join(dataFolder, ...folder)).sort();
  expect(within()).toEqual([
    "cache",
    "instances",
    "launcher.lock",
    "launcher.pid",
    "logs",
    "presets",
    "shared",
  ]);
  expect(within("shared")).toEqual(["assets", "java", "libraries", "versions"]);
  expect(within("shared", "assets")).toEqual(["indexes", "objects"]);
  await first.finish();

  const world = path.join(dataFolder, "instances", "world.txt");
  await writeFile(world, "mine");
  const second = await startApp(inject("executable"), dataFolder);

  expect(await readFile(world, "utf8")).toBe("mine");
  await second.finish();
});
