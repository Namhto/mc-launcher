import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { type Reply, standIn } from "./microsoft";
import { filledActions, TECHNICAL } from "./screen-rules";

const DAY = 24 * 60 * 60 * 1000;

const version = (id: string, type: string, released: number) => ({
  id,
  type,
  url: `https://piston-meta.mojang.com/v1/packages/2e78/${id}.json`,
  time: new Date(released).toISOString(),
  releaseTime: new Date(released).toISOString().replace("Z", "+00:00"),
  sha1: "2e78ccd27d8b41f8450ba452a9d47689ee544578",
  complianceLevel: 1,
});

/** As many as Mojang has: a release and eight snapshots before it, a hundred times, and some old ones. */
const versions = Array.from({ length: 100 }, (_, at) => {
  const released = Date.UTC(2026, 11, 17, 12) - at * 30 * DAY;
  return [
    version(`1.${100 - at}`, "release", released),
    ...Array.from({ length: 8 }, (_, before) => version(`1.${100 - at}-rc-${8 - before}`, "snapshot", released - (before + 1) * DAY)),
  ];
})
  .flat()
  .concat(version("b1.7.3", "old_beta", Date.UTC(2011, 6, 7, 12)), version("a1.0.4", "old_alpha", Date.UTC(2010, 6, 8, 12)));
const manifest: Reply = [200, { latest: { release: "1.100", snapshot: "1.100" }, versions }, { ETag: "0x8D" }];
const newer: Reply = [
  200,
  { latest: { release: "1.101" }, versions: [version("1.101", "release", Date.UTC(2026, 11, 25, 12)), ...versions] },
];

const latest = (page: Page) => page.getByRole("radio", { name: "Latest release" });
const another = (page: Page) => page.getByRole("radio", { name: "Another version" });
const rows = (page: Page) => page.getByRole("radiogroup", { name: "Versions" }).getByRole("radio");
const open = (page: Page) => page.getByRole("main").getByRole("link", { name: "New instance" }).click();

test.skipIf(!inject("testBuild"))("G1-17 The player picks a version, also without a network", async () => {
  const mojang = await standIn(true);
  mojang.answers.push(manifest);
  const first = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: mojang.address });
  const { page, dataFolder } = first;
  // Nothing is asked before the player begins an instance.
  expect(mojang.paths).toEqual([]);
  await page.setViewportSize({ width: 960, height: 600 });
  await open(page);

  // The latest release is chosen, and nothing else is there to choose from.
  await latest(page).waitFor();
  expect(await latest(page).isChecked()).toBe(true);
  await page.getByText("1.100 · 17 Dec 2026").waitFor();
  expect(await page.getByRole("group", { name: "Game version" }).getByRole("radio").count()).toBe(2);

  // With the keyboard: the list, a version in it, and a search.
  await latest(page).focus();
  await page.keyboard.press("ArrowRight");
  expect(await rows(page).count()).toBe(100);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  const place = () => rows(page).first().boundingBox();
  const before = await place();
  await page.keyboard.press("ArrowDown");
  const chosen = another(page).locator("xpath=ancestor::label");
  expect(await chosen.innerText()).toMatch(/^Another version\s+1\.99 · /);
  const ring = page.locator(".version", { has: page.locator(":focus-visible") });
  expect(await ring.evaluate((row) => getComputedStyle(row).outlineStyle)).toBe("solid");
  // Nothing moves under the pointer.
  expect(await place()).toEqual(before);
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.type("1.42");
  expect(await rows(page).count()).toBe(1);
  // The only one that is found is chosen, without a press on it.
  expect(await rows(page).first().isChecked()).toBe(true);
  await page.getByText("1 version found, and it is chosen").waitFor();
  expect(await chosen.innerText()).toMatch(/^Another version\s+1\.42 · /);

  // The whole list, in a window that is small.
  const search = page.getByRole("searchbox", { name: "Search" });
  await search.fill("nothing");
  await page.getByRole("button", { name: "Clear the search" }).click();
  expect(await search.inputValue()).toBe("");
  expect(await search.evaluate((field) => field === document.activeElement)).toBe(true);
  await choose(page.getByRole("combobox", { name: "Show" }), "All versions");
  expect(await rows(page).count()).toBe(902);
  const layout = await page.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    small: [...document.querySelectorAll("a, button, input:not([type=radio]), select, label:has([type=radio])")]
      .map((control) => control.getBoundingClientRect())
      .filter(({ width, height, right }) => width < 44 || height < 44 || right > innerWidth).length,
  }));
  expect(layout).toEqual({ sideways: 0, small: 0 });
  expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);

  // The way back moves the title down by one line only, and works over the height of a button.
  await page.evaluate(() => scrollTo(0, 0));
  const back = (await page.getByRole("main").getByRole("link", { name: "Instances" }).boundingBox())!;
  const title = (await page.getByRole("heading", { level: 1 }).boundingBox())!;
  expect(title.y - back.y).toBeLessThan(back.height);
  await page.mouse.click(back.x + 10, back.y + back.height - 2);

  // Opened once more, Mojang is asked only whether something has changed.
  mojang.answers.push([304, {}]);
  await open(page);
  await latest(page).waitFor();
  expect(mojang.paths).toEqual(["/versions", "/versions"]);
  expect(mojang.headers.map((sent) => sent["if-none-match"])).toEqual([undefined, "0x8D"]);

  // Mojang does not answer, and then it has a newer release. The latest one stays the choice.
  await page.getByRole("main").getByRole("link", { name: "Instances" }).click();
  mojang.answers.push([404, {}], newer);
  await open(page);
  await another(page).click();
  await latest(page).click();
  await page.getByRole("button", { name: "Try again" }).click();
  await page.getByText("The list of versions is up to date.").waitFor();
  expect(await latest(page).isChecked()).toBe(true);
  await page.getByText("1.101 · 25 Dec 2026").waitFor();
  await page.getByText("Older releases and snapshots").waitFor();
  await first.finish();

  // Days later and without a network, the list is there and says how old it is.
  const file = path.join(dataFolder, "cache", "versions.json");
  const kept = JSON.parse(await readFile(file, "utf8")) as { updated: number };
  await writeFile(file, JSON.stringify({ ...kept, updated: Date.UTC(2026, 11, 20, 12) / 1000 }));
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  await second.page.setViewportSize({ width: 960, height: 600 });
  await open(second.page);
  await second.page.getByText("This list was last updated on 20 Dec 2026.").waitFor();
  expect(await latest(second.page).isChecked()).toBe(true);
  await another(second.page).click();
  expect(await rows(second.page).count()).toBe(101);
  await second.finish();
});
