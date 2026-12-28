import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";

/** The colours of the bar and of the window, as a pixel has them. */
const REST = "#7a8090";
const HOVER = "#aeb2be";
const DRAGGED = "#eceae4";
const WINDOW = "#1f2128";
const BEHIND = "#0b0c0e";

/** The colour that the window really shows at a place. No style says what a scrollbar looks like. */
async function colourAt(page: Page, x: number, y: number) {
  // A picture taken right after the pointer has moved shows the bar as it was, and it stays like that.
  await page.waitForTimeout(200);
  const picture = await page.screenshot({ clip: { x, y, width: 1, height: 1 } });
  return page.evaluate(async (bytes) => {
    const drawn = await createImageBitmap(new Blob([new Uint8Array(bytes)]));
    const canvas = new OffscreenCanvas(1, 1).getContext("2d")!;
    canvas.drawImage(drawn, 0, 0);
    return `#${[...canvas.getImageData(0, 0, 1, 1).data.slice(0, 3)].map((part) => part.toString(16).padStart(2, "0")).join("")}`;
  }, [...picture]);
}

/** How wide the bar of a part is, and where what is in it begins and ends. */
const inside = (page: Page, part: string) =>
  page.locator(part).evaluate((part) => {
    const { borderLeftWidth, borderRightWidth } = getComputedStyle(part);
    const first = part.firstElementChild!.getBoundingClientRect();
    const { right, top } = part.getBoundingClientRect();
    return {
      bar: [Math.round(right - parseFloat(borderRightWidth)), Math.round(top) + 9] as const,
      goesOn: part.scrollHeight > part.clientHeight,
      // Where the display has another scale, the page says widths in whole pixels and borders in parts of one.
      room: Math.round((part as HTMLElement).offsetWidth - part.clientWidth - parseFloat(borderLeftWidth) - parseFloat(borderRightWidth)),
      edges: [first.left, first.right],
    };
  });

test.skipIf(!inject("testBuild"))("G0-14 What goes on has a scrollbar of our own, and nothing moves when it comes", async () => {
  const server = await mojang();
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const top = () => page.evaluate(() => document.documentElement.scrollTop);
  for (let at = 1; at <= 8; at++) {
    const game = path.join(dataFolder, "instances", `world-${at}`, ".minecraft");
    await mkdir(path.join(game, "logs"), { recursive: true });
    await writeFile(path.join(game, "..", "instance.json"), JSON.stringify({ schema: 1, name: `World ${at}`, game: { version: "1.1", type: "release" } }));
    await writeFile(path.join(game, "logs", "latest.log"), "[09:00:00] [main/INFO]: A line\n".repeat(60));
  }
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("heading", { name: "World 8" }).waitFor();

  // A screen: 16 pixels at the edge of the window, which are free as well when all fits.
  const cards = () => main.evaluate((main) => [document.body.offsetWidth, ...[...main.children].map((part) => part.getBoundingClientRect().right)]);
  await page.setViewportSize({ width: 960, height: 1360 });
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBe(0);
  const before = await cards();
  expect(await colourAt(page, 952, 100)).toBe(WINDOW);
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await cards()).toEqual(before);
  expect(before[0]).toBe(944);
  expect(Math.max(...before.slice(1))).toBe(928);

  // Eight of them are drawn. It answers to the pointer over its whole width, and scrolls when it is dragged.
  await page.mouse.move(500, 300);
  for (const [x, colour] of [[945, WINDOW], [952, REST], [958, WINDOW]] as const) expect(await colourAt(page, x, 20)).toBe(colour);
  await page.mouse.move(958, 20);
  expect(await colourAt(page, 952, 20)).toBe(HOVER);
  await page.mouse.down();
  await page.mouse.move(958, 120);
  expect(await colourAt(page, 952, 120)).toBe(DRAGGED);
  expect(await top()).toBeGreaterThan(0);
  await page.mouse.move(958, 0);
  await page.mouse.up();
  // In a high contrast mode it has the colour of text in each of its states.
  await page.emulateMedia({ forcedColors: "active" });
  const text = await page.evaluate(() => getComputedStyle(document.querySelector("h1")!).color);
  const inHex = `#${text.match(/\d+/g)!.map((part) => Number(part).toString(16).padStart(2, "0")).join("")}`;
  await page.mouse.move(500, 300);
  expect(await colourAt(page, 952, 20)).toBe(inHex);
  expect(await colourAt(page, 945, 20)).not.toBe(inHex);
  await page.mouse.move(958, 20);
  expect(await colourAt(page, 952, 20)).toBe(inHex);
  await page.mouse.down();
  expect(await colourAt(page, 952, 20)).toBe(inHex);
  await page.mouse.up();
  await page.emulateMedia({ forcedColors: "none" });
  await expect.poll(top).toBe(0);
  await page.mouse.move(500, 300);
  await page.mouse.wheel(0, 200);
  await expect.poll(top).toBe(200);
  await main.getByRole("heading", { level: 1 }).focus();
  await page.keyboard.press("End");
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollHeight - innerHeight - document.documentElement.scrollTop)).toBeLessThan(1);

  // The parts of a screen: 12 pixels, and what is in them stays where it is.
  const LOW = 250;
  const looked: Record<string, unknown> = {};
  const look = async (part: string, height = LOW) => {
    await page.setViewportSize({ width: 960, height: 1360 });
    const fits = await inside(page, part);
    await page.setViewportSize({ width: 960, height });
    const low = await inside(page, part);
    const [end, y] = low.bar;
    // Six of the twelve are drawn.
    const drawn = [await colourAt(page, end - 6, y), await colourAt(page, end - 2, y) !== REST, await colourAt(page, end - 11, y) !== REST];
    looked[part] = { drawn, goesOn: [fits.goesOn, low.goesOn], room: low.room, moves: low.edges.some((edge, at) => edge !== fits.edges[at]) };
  };
  const good = { drawn: [REST, true, true], goesOn: [false, true], room: 12, moves: false };
  await look(".sidebar-middle");
  await page.setViewportSize({ width: 960, height: 1360 });
  await main.getByRole("link", { name: "Manage World 1" }).click();
  await main.getByText("More options").click();
  await main.getByRole("button", { name: /^Check game files/ }).click();
  await page.getByRole("button", { name: /^(Tasks|1 failed|1 task running)/ }).click();
  await page.locator(".task-tray .task-row").waitFor();
  await look(".task-tray", 120);
  await page.keyboard.press("Escape");
  await page.setViewportSize({ width: 960, height: 1360 });
  await main.getByRole("button", { name: "More", exact: true }).click();
  await look(".more-menu-list", 120);
  // Opened where its content has to scroll, the keyboard is in its field all the same.
  await page.getByRole("menuitem", { name: "Duplicate" }).click();
  await look(".dialog-content");

  // In a question only what is between the question and its buttons scrolls, and the page behind it does not.
  await page.setViewportSize({ width: 960, height: LOW });
  const dialog = page.getByRole("dialog");
  expect(await page.evaluate(() => document.activeElement!.tagName)).toBe("INPUT");
  const isInView = (part: ReturnType<typeof page.locator>) =>
    part.evaluate((part) => part.getBoundingClientRect().top >= 0 && part.getBoundingClientRect().bottom <= innerHeight);
  await page.locator(".dialog-content").evaluate((part) => (part.scrollTop = part.scrollHeight));
  expect(await isInView(dialog.getByRole("heading"))).toBe(true);
  expect(await isInView(dialog.getByRole("button", { name: "Duplicate" }))).toBe(true);
  expect(await colourAt(page, 952, 20)).toBe(BEHIND);
  const behind = await top();
  await page.mouse.move(100, 100);
  await page.mouse.wheel(0, 200);
  await page.waitForTimeout(200);
  expect(await top()).toBe(behind);
  await page.keyboard.press("Escape");

  await page.setViewportSize({ width: 960, height: 600 });
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Logs" }).click();
  await page.locator(".game-log-line").first().waitFor();
  expect(await inside(page, ".game-log-lines")).toMatchObject({ goesOn: true, room: 12 });
  // Without a line that fits, all fits, and the room stays free.
  await main.getByRole("searchbox").fill("nothing");
  await expect.poll(async () => (await inside(page, ".game-log-lines")).goesOn).toBe(false);
  expect((await inside(page, ".game-log-lines")).room).toBe(12);

  expect(looked).toEqual({
    ".sidebar-middle": good,
    ".task-tray": good,
    // Its entries get narrower, and it does not.
    ".more-menu-list": { ...good, moves: true },
    ".dialog-content": good,
  });

  // The list of versions: what stands at the right of a row is as far from the border as the choice at the left.
  await page.getByRole("link", { name: "Instances", exact: true }).first().click();
  await main.getByRole("link", { name: "New instance" }).first().click();
  await main.getByRole("radio", { name: "Another version" }).check();
  await page.locator(".version-day").first().waitFor();
  const free = await page.locator(".versions-list").evaluate((list) => {
    const { left, right } = list.getBoundingClientRect();
    return [list.querySelector("input")!.getBoundingClientRect().left - left, right - list.querySelector(".version-day")!.getBoundingClientRect().right].map(Math.round);
  });
  expect(free[1]).toBe(free[0]);
  await app.finish();
});
