import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { crc32 } from "node:zlib";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { LOADER, mojang, OLDER_LOADER } from "./mojang";
import { filledActions, frameProblems, WIDTHS } from "./screen-rules";

/** An archive with one file, which is not packed. */
function archive(name: string, text: string) {
  const content = Buffer.from(text);
  /** What both places say about the file: the version, how it is packed, its checksum and its sizes. */
  const about = Buffer.alloc(26);
  about.writeUInt16LE(20, 0);
  about.writeUInt32LE(crc32(content), 10);
  about.writeUInt32LE(content.length, 14);
  about.writeUInt32LE(content.length, 18);
  about.writeUInt16LE(name.length, 22);
  const file = Buffer.concat([Buffer.from("PK\x03\x04"), about, Buffer.from(name), content]);
  const entry = Buffer.concat([Buffer.from("PK\x01\x02\x14\x00"), about, Buffer.alloc(14), Buffer.from(name)]);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(1, 8);
  end.writeUInt16LE(1, 10);
  end.writeUInt32LE(entry.length, 12);
  end.writeUInt32LE(file.length, 16);
  return Buffer.concat([file, entry, end]);
}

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
  const lamps = { schemaVersion: 1, id: "lamps", version: "1", name: "Lamps", depends: { fabricloader: ">=0.20.0" } };
  await writeFile(path.join(mods, "lamps.jar"), archive("fabric.mod.json", JSON.stringify(lamps)));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Fabric 1.1" }).click();

  await main.getByText("More options").click();
  const versions = main.getByRole("combobox", { name: "Fabric Loader" });
  await expect.poll(() => versions.innerText(), { timeout: 10_000 }).toBe(`${LOADER}, the recommended one`);
  const warning = main.getByText("Lamps needs version 0.20.0 or newer.");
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

  await choose(versions, `${LOADER}, the recommended one`);
  await expect.poll(() => warning.count()).toBe(0);
  await expect.poll(async () => JSON.parse(await readFile(file, "utf8")) as unknown).toEqual(kept);
  await app.finish();
});
