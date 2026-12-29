import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { type Mod, modrinth } from "./modrinth";
import { aHugeGif, aMod, aPng } from "./mods";
import { LOADER, mojang } from "./mojang";

const [RED, BLUE] = [aPng(96, [200, 30, 30]), aPng(64, [30, 30, 200])];
const address = (picture: Buffer) => `data:image/png;base64,${picture.toString("base64")}`;
const MODS: Mod[] = [
  { name: "Lamps", downloads: 900, icon: RED },
  { name: "Candles", downloads: 500 },
  { name: "Giants", downloads: 100, icon: aHugeGif() },
];

test.skipIf(!inject("testBuild"))("G2-21 A mod has the same icon in every list, also without a network", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await writeFile(path.join(mods, "own.jar"), aMod("Own lights", ">=0.1.0", { id: "own", icon: BLUE }));
  await writeFile(path.join(mods, "bare.jar"), aMod("Bare", ">=0.1.0", { id: "bare" }));
  await writeFile(path.join(mods, "huge.jar"), aMod("Huge", ">=0.1.0", { id: "huge", icon: aHugeGif() }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  /** For each row its name, its icon when the window has drawn one, and the room that the icon has. */
  const icons = (on = page) =>
    on.getByRole("main").locator(".mod-picture").evaluateAll((all) =>
      all.map((place) => {
        const picture = place.querySelector("img");
        const { width, height } = place.getBoundingClientRect();
        const name = place.closest("tr, .row")!.querySelector(".mod-name .row-name-short")!.textContent;
        return [name, picture && picture.naturalWidth > 0 ? picture.src : "cube", `${width} x ${height}`];
      }),
    );

  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("link", { name: "Add mods" }).click();
  await main.getByRole("button", { name: "Install Lamps", exact: true }).waitFor();
  // The place is there before the icon is, so nothing moves.
  expect((await icons()).map(([name, , room]) => [name, room])).toEqual([["Lamps", "36 x 36"], ["Candles", "36 x 36"], ["Giants", "36 x 36"]]);
  await expect.poll(() => icons()).toEqual([["Lamps", address(RED), "36 x 36"], ["Candles", "cube", "36 x 36"], ["Giants", "cube", "36 x 36"]]);
  // The answer to the search had their addresses.
  expect(source.asked.filter(({ pathname }) => pathname.endsWith("/projects"))).toEqual([]);
  // A screen reader hears the name alone.
  expect(await main.getByRole("img").count()).toBe(0);

  for (const name of ["Lamps", "Candles"]) {
    await main.getByRole("button", { name: `Install ${name}`, exact: true }).click();
    await main.locator(".rows .row").filter({ hasText: name }).getByText("Installed").waitFor();
  }
  await main.getByRole("link", { name: "Modded" }).click();
  const all = [
    ["Bare", "cube", "28 x 28"],
    ["Candles", "cube", "28 x 28"],
    ["Huge", "cube", "28 x 28"],
    ["Lamps", address(RED), "28 x 28"],
    ["Own lights", address(BLUE), "28 x 28"],
  ];
  await expect.poll(() => icons()).toEqual(all);
  await app.finish();

  // Nobody answers there.
  const offline = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  await offline.page.getByRole("main").getByRole("link", { name: "Manage Modded" }).click();
  await expect.poll(() => icons(offline.page)).toEqual(all);
  await offline.finish();
});
