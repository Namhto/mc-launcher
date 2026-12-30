import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Mod, modrinth } from "./modrinth";
import { LOADER, mojang } from "./mojang";
import { behindTheNotice, filledActions, frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

/** The mods in the order of their downloads. */
const MODS: Mod[] = [
  { name: "Lamps", category: "decoration", downloads: 306_900_000 },
  { name: "Early Lamps", category: "decoration", downloads: 200_000, builds: [{ stage: "alpha" }, { stage: "beta" }] },
  // Modrinth finds it for 1.1 and for Fabric, and has no build for both.
  { name: "Two Halves", downloads: 100_000, builds: [{ game: "1.0" }, { loader: "forge" }] },
  { name: "Another Loader", downloads: 90_000, builds: [{ loader: "forge" }] },
  { name: "Another Version", downloads: 80_000, builds: [{ game: "1.0" }] },
  ...Array.from({ length: 40 }, (_, at) => ({ name: `Part ${at + 1}`, category: "library", downloads: 1000 - at })),
  { name: "W".repeat(90), category: "utility", downloads: 1 },
];

test.skipIf(!inject("testBuild"))("G2-13 Add mods shows the mods that have a build for the instance", async () => {
  const source = modrinth(MODS);
  const server = await mojang(source.answers);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  await mkdir(folder, { recursive: true });
  const instance = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(instance));
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  await main.getByRole("link", { name: "Manage Modded" }).click();
  await main.getByRole("link", { name: "Add mods" }).click();

  // Before anything is typed, only what fits is there.
  await main.getByRole("heading", { name: "Add mods" }).waitFor();
  const shown = main.locator(".rows .row-name");
  const line = main.locator(".pages p");
  await expect.poll(() => line.innerText(), { timeout: 10_000 }).toBe("1 to 10 of 44");
  const first = await shown.allInnerTexts();
  expect(first).toEqual(["Lamps", ...Array.from({ length: 7 }, (_, at) => `Part ${at + 1}`)]);
  await main.getByText("307M downloads · Decoration").waitFor();
  const leftOut = main.getByText("1 mod on this page has only a beta or an alpha.");
  expect(await leftOut.count()).toBe(1);
  await main.getByRole("searchbox", { name: "Search 44 mods on Modrinth" }).waitFor();
  expect(await main.getByText("More options").count()).toBe(0);
  expect(await filledActions(page)).toEqual([]);
  for (const size of WINDOWS) {
    await page.setViewportSize(size);
    expect(await frameProblems(page, { width: WIDTHS.list }), `${size.width}`).toEqual([]);
    // The filters stay on the left of the list.
    const [card, list] = await Promise.all([main.getByRole("complementary"), main.locator(".rows")].map((part) => part.boundingBox()));
    expect(card!.x + card!.width).toBeLessThan(list!.x);
  }
  await page.setViewportSize({ width: 960, height: 600 });
  expect((await behindTheNotice(page)).hidden).toEqual([]);
  // The last filter is above the notice without scrolling, but for a small window.
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.evaluate(() => (document.documentElement.scrollTop = 0));
  const [lastFilter, notice] = await Promise.all([
    main.locator(".ticks label").last().boundingBox(),
    page.getByText("Not an official Minecraft product").boundingBox(),
  ]);
  expect(lastFilter!.y + lastFilter!.height).toBeLessThanOrEqual(notice!.y);
  await page.setViewportSize({ width: 960, height: 600 });

  // Each mod leads to its page.
  await main.getByRole("link", { name: "Open the page of Lamps on Modrinth" }).click();
  await expect.poll(() => readFile(app.browserFile, "utf8").catch(() => "")).toMatch(/^https:\/\/modrinth\.com\/mod\/\S+\s*$/);

  // The pages.
  await main.getByRole("button", { name: "Page 5" }).click();
  await expect.poll(() => line.innerText()).toBe("41 to 44 of 44");
  await expect.poll(() => shown.count()).toBe(4);
  expect(await shown.last().innerText()).toBe("W".repeat(90));
  expect((await shown.last().boundingBox())!.height).toBeLessThan(30);
  expect(await page.evaluate(() => document.documentElement.scrollTop)).toBe(0);
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // The filters and the search begin the list anew.
  await main.getByRole("checkbox", { name: "Betas and alphas too" }).check();
  await expect.poll(() => shown.first().innerText()).toBe("Lamps");
  await expect.poll(async () => (await shown.nth(1).innerText()).replace(/\s+/g, " ")).toBe("Early Lamps Beta");
  expect(await leftOut.count()).toBe(0);
  await main.getByRole("checkbox", { name: "Decoration" }).check();
  await expect.poll(() => line.innerText()).toBe("1 to 2 of 2");
  await main.getByRole("checkbox", { name: "Utility" }).check();
  await expect.poll(() => line.innerText()).toBe("1 to 3 of 3");
  const search = main.getByRole("searchbox");
  const toALaterPage = async () => {
    await main.getByRole("button", { name: "Page 3" }).click();
    await expect.poll(() => line.innerText()).toBe("21 to 30 of 44");
  };
  await search.fill("no such mod");
  await main.getByText("No mod fits what you are looking for.").waitFor();
  await main.getByRole("button", { name: "Show all mods" }).click();
  await expect.poll(() => line.innerText()).toBe("1 to 10 of 44");
  // With words, what is left out may be what the player looks for, so that is said first.
  const betasToo = main.getByRole("checkbox", { name: "Betas and alphas too" });
  await betasToo.uncheck();
  await search.fill("lamps");
  await expect.poll(() => shown.allInnerTexts()).toEqual(["Lamps"]);
  const [said, found] = await Promise.all([leftOut.boundingBox(), main.locator(".rows").boundingBox()]);
  expect(said!.y + said!.height).toBeLessThanOrEqual(found!.y);
  await search.fill("");
  await betasToo.check();
  await expect.poll(() => line.innerText()).toBe("1 to 10 of 44");
  await toALaterPage();
  await choose(main.getByRole("combobox", { name: "Sort by" }), "Recently updated");
  await expect.poll(() => line.innerText()).toBe("1 to 10 of 44");
  await expect.poll(() => source.asked.some((url) => url.searchParams.get("index") === "updated")).toBe(true);

  // While Modrinth wants quiet, every search says so at once, and nothing goes out.
  await expect.poll(() => main.locator("[aria-busy=true]").count()).toBe(0);
  await toALaterPage();
  await search.fill("part 1");
  await expect.poll(() => line.innerText()).toMatch(/^1 to /);
  await expect.poll(() => main.locator("[aria-busy=true]").count()).toBe(0);
  const place = await search.boundingBox();
  source.busy(25);
  const started = Date.now();
  // The stand-in has no name that the launcher knows.
  const busy = main.getByText("The download server is busy. Try again later.");
  await search.fill("part 7");
  await busy.waitFor();
  const askedBefore = source.asked.length;
  // Nothing moves away under the pointer.
  expect(await search.boundingBox()).toEqual(place);
  await search.fill("part 8");
  await expect.poll(() => busy.count()).toBe(0);
  await busy.waitFor();
  expect(Date.now() - started).toBeLessThan(5000);
  expect(source.asked.length).toBe(askedBefore);
  // Once there is less to wait than a player has patience, the same search waits and then has its list.
  await expect.poll(() => Date.now() - started, { timeout: 10_000 }).toBeGreaterThan(7000);
  await main.getByRole("button", { name: "Try again" }).click();
  await expect.poll(() => shown.allInnerTexts(), { timeout: 30_000 }).toEqual(["Part 8"]);
  expect(await busy.count()).toBe(0);

  await main.getByRole("link", { name: "Modded" }).click();
  await main.getByRole("heading", { name: "Modded" }).waitFor();
  await app.finish();
});
