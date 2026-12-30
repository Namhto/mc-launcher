import { execFile, spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { promisify } from "node:util";
import type { Page } from "playwright-core";
import { expect, inject, onTestFinished, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";
import { nameBeside } from "./screen-rules";

/** Where the parts of the sidebar are, and which part of it scrolls. */
const layout = (page: Page) =>
  page.evaluate(() => {
    const box = (part: string) => document.querySelector(part)!.getBoundingClientRect();
    const sidebar = box(".sidebar");
    const account = box(".sidebar-account");
    const middle = box(".sidebar-middle");
    const current = document.querySelector('.sidebar [aria-current="page"]')!.getBoundingClientRect();
    // A page that is scrolled to its end can stand on a part of a pixel. (The sum makes a 0 of a -0.)
    const whole = (sizes: number[]) => sizes.map((size) => Math.round(size) + 0);
    return {
      sidebar: whole([sidebar.top, sidebar.height - innerHeight, sidebar.width]),
      // Beside its line at the right.
      account: whole([innerHeight - account.bottom, account.left - sidebar.left, sidebar.right - 1 - account.right]),
      scrolls: [...document.querySelectorAll(".sidebar, .sidebar *")].filter((part) => part.scrollHeight > part.clientHeight + 1 && getComputedStyle(part).overflowY === "auto").map((part) => part.className),
      currentInView: current.top >= middle.top - 1 && current.bottom <= middle.bottom + 1,
      apart: [middle.top >= box(".brand").bottom - 1, middle.bottom <= box(".sidebar-low").top + 1],
    };
  });

/** Gives the window another height and waits until the page has drawn itself in it. */
const heightOf = (page: Page) => async (height: number) => {
  await page.setViewportSize({ width: 960, height });
  await page.waitForFunction((height) => innerHeight === height, height);
  await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
};

test.skipIf(!inject("testBuild"))("G0-15 The sidebar stays, with games and tasks in the smallest window", async () => {
  const server = await mojang();
  // Nothing of the game arrives to its end, so its install goes on.
  server.client = (response) => {
    response.writeHead(200, { "Content-Length": server.size });
    response.write(Buffer.alloc(server.size / 3, "the game itself"));
  };
  const services = { MC_LAUNCHER_TEST_SERVICES: server.address };
  const first = await startApp(inject("executable"), undefined, services);
  await first.finish();

  // Four games that an earlier launcher started: one process that waits stands for all of them.
  const game = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], { stdio: "ignore", windowsHide: true });
  onTestFinished(() => void game.kill());
  const asked = `[DateTimeOffset]::new((Get-Process -Id ${game.pid}).StartTime).ToUnixTimeSeconds()`;
  const { stdout } = await promisify(execFile)("powershell", ["-NoProfile", "-Command", asked], { windowsHide: true });
  // One of them has a name as long and as wide as it can be.
  const wide = `Vanilla+ ${"W".repeat(51)}`;
  for (let at = 1; at <= 12; at++) {
    const folder = path.join(first.dataFolder, "instances", `world-${at}`);
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: at === 1 ? wide : `World ${at}`, game: { version: "1.1", type: "release" } }));
    if (at <= 4) await writeFile(path.join(folder, "running.json"), JSON.stringify({ schema: 1, process: game.pid, started: Number(stdout) }));
  }
  const second = await startApp(inject("executable"), first.dataFolder, services);
  const { page } = second;
  const setHeight = heightOf(page);
  const main = page.getByRole("main");
  const sidebar = page.getByRole("navigation", { name: "Main" });
  await page.setViewportSize({ width: 960, height: 600 });
  await expect.poll(() => sidebar.getByRole("link", { name: /^Running/ }).count()).toBe(4);
  const good = { sidebar: [0, 0, 216], account: [12, 12, 12], currentInView: true, apart: [true, true] };
  await expect.poll(() => layout(page)).toMatchObject(good);

  for (const name of ["Large", "Small"]) {
    await sidebar.getByRole("link", { name: "Instances", exact: true }).click();
    await main.getByRole("link", { name: "New instance" }).first().click();
    await page.getByRole("textbox", { name: "Name", exact: true }).fill(name);
    await main.getByRole("button", { name: "Create instance" }).click();
    await main.getByRole("heading", { name, level: 1 }).or(main.getByRole("heading", { name: "Instances", level: 1 })).waitFor();
  }
  await sidebar.getByText("2 tasks running").waitFor();

  // Only the part between the name of the app and the button of the tasks scrolls, on the longest screen too.
  await sidebar.getByRole("link", { name: "Settings" }).click();
  await expect.poll(() => layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });
  await page.locator(".sidebar-middle").evaluate((part) => (part.scrollTop = part.scrollHeight));
  const last = sidebar.getByRole("link", { name: /^Running/ }).last();
  await last.click({ trial: true });
  await page.evaluate(() => (location.hash = "#/instances"));
  await main.getByRole("heading", { name: "World 12" }).waitFor();
  await expect.poll(() => layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });
  await main.getByRole("heading", { level: 1 }).focus();
  await page.keyboard.press("End");
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollTop)).toBeGreaterThan(0);
  expect(await layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });

  // A lower window takes the room from that part, and the current item stays in view.
  await sidebar.getByRole("link", { name: "Settings" }).click();
  await setHeight(400);
  await expect.poll(() => layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });

  // More room moves nothing under a player who has scrolled to the games, and less room brings the item back.
  await page.locator(".sidebar-middle").evaluate((part) => (part.scrollTop = part.scrollHeight));
  await setHeight(420);
  expect((await layout(page)).currentInView).toBe(false);
  await setHeight(400);
  await expect.poll(async () => (await layout(page)).currentInView).toBe(true);

  // With the keyboard each item can be reached, and it is in view then. The title has the keyboard first.
  await expect.poll(() => page.evaluate(() => document.activeElement!.textContent)).toBe("Settings");
  await sidebar.getByRole("link", { name: "Instances", exact: true }).focus();
  const reached: string[] = [];
  for (let press = 0; press < 9; press++) {
    await page.keyboard.press("Tab");
    reached.push(
      await page.evaluate(() => {
        const { top, bottom } = document.activeElement!.getBoundingClientRect();
        const middle = document.querySelector(".sidebar-middle")!.getBoundingClientRect();
        const isInView = top > middle.top - 1 && bottom < middle.bottom + 1;
        return `${document.activeElement!.className}${isInView ? "" : " out of view"}`;
      }),
    );
  }
  expect(reached).toEqual([...Array<string>(5).fill("sidebar-screen"), ...Array<string>(4).fill("running-game")]);

  // Collapsed, the same part scrolls, and each game is its picture with its name beside it.
  await setHeight(600);
  await page.locator(".sidebar-middle").evaluate((part) => (part.scrollTop = 0));
  const heights = () => page.locator(".sidebar-screen > svg").evaluateAll((signs) => signs.map((sign) => sign.getBoundingClientRect().top));
  const whenOpen = await heights();
  await sidebar.getByRole("button", { name: "Collapse sidebar", expanded: true }).click();
  const collapsed = { ...good, sidebar: [0, 0, 68], account: [12, 12, 11], scrolls: ["sidebar-middle"] };
  await expect.poll(() => layout(page)).toEqual(collapsed);
  expect(await heights()).toEqual(whenOpen);
  // The arrow has the keyboard.
  const named = [];
  for (let press = 0; press < 12; press++) {
    await page.keyboard.press("Tab");
    named.push(await nameBeside(page));
  }
  const games = await sidebar.getByRole("link", { name: /^Running/ }).allInnerTexts();
  const lines = (text: string) => text.replace(/\s+/g, " ").trim();
  expect(named).toEqual([
    ...["Instances", "Presets", "Modpacks", "Servers", "Screenshots", "Settings"],
    ...games.map(lines),
    "2 tasks running",
    "Account Not signed in",
  ]);
  expect(games.map(lines).sort()[0]).toMatch(/^Running( · \d+ min)? Vanilla\+ W+$/);
  // With the pointer as well, also on an item that was scrolled to.
  await last.hover();
  expect(await nameBeside(page)).toBe(lines(games.at(-1)!));
  expect(await last.locator(".block").boundingBox()).toMatchObject({ width: 24, height: 24 });

  // The button of the tasks shows their number, and the tray opens beside it.
  const tasks = sidebar.getByRole("button", { name: "2 tasks running" });
  expect(await tasks.locator(".task-tray-sign").innerText()).toBe("2");
  expect((await tasks.getByRole("progressbar").boundingBox())!.width).toBe(24);
  await tasks.click();
  expect((await page.locator(".task-tray").boundingBox())!.x).toBe(76);
  expect(await nameBeside(page)).toBeUndefined();
  await page.keyboard.press("Escape");
  await sidebar.getByRole("button", { name: "Expand sidebar", expanded: false }).click();
  await expect.poll(() => layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });

  // The longest name that a player can have ends in dots as well.
  await sidebar.getByText("Account", { exact: true }).evaluate((name) => (name.textContent = "W".repeat(40)));
  expect(
    await sidebar.getByText("WWWWWWWWWW").last().evaluate((name) => [name.scrollWidth > name.clientWidth, getComputedStyle(name).textOverflow]),
  ).toEqual([true, "ellipsis"]);
  expect(await layout(page)).toMatchObject({ sidebar: good.sidebar, account: good.account });

  // Nothing goes on any more, so the launcher closes without a question.
  await page.setViewportSize({ width: 960, height: 600 });
  await sidebar.getByText("2 tasks running").click();
  for (let left = 2; left > 0; left--) {
    await page.locator(".task-tray").getByRole("button", { name: /^Cancel/ }).first().click();
    await expect.poll(() => page.locator(".task-tray").getByRole("button", { name: /^Cancel/ }).count()).toBe(left - 1);
  }
  await second.finish();
});
