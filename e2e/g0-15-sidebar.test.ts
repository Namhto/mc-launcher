import { execFile, spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { promisify } from "node:util";
import type { Page } from "playwright-core";
import { expect, inject, onTestFinished, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";

/** Where the parts of the sidebar are, and which part of it scrolls. */
const layout = (page: Page) =>
  page.evaluate(() => {
    const box = (part: string) => document.querySelector(part)!.getBoundingClientRect();
    const sidebar = box(".sidebar");
    const account = box(".sidebar-account");
    const middle = box(".sidebar-middle");
    const current = document.querySelector('.sidebar [aria-current="page"]')!.getBoundingClientRect();
    return {
      sidebar: [sidebar.top, sidebar.height - innerHeight],
      // Beside its line at the right.
      account: [innerHeight - account.bottom, account.left - sidebar.left, sidebar.right - 1 - account.right],
      scrolls: [...document.querySelectorAll(".sidebar, .sidebar *")].filter((part) => part.scrollHeight > part.clientHeight + 1 && getComputedStyle(part).overflowY === "auto").map((part) => part.className),
      currentInView: current.top >= middle.top && current.bottom <= middle.bottom,
      apart: [middle.top >= box(".brand").bottom, middle.bottom <= box(".sidebar-low").top],
    };
  });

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
  for (let at = 1; at <= 12; at++) {
    const folder = path.join(first.dataFolder, "instances", `world-${at}`);
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: `World ${at}`, game: { version: "1.1", type: "release" } }));
    if (at <= 4) await writeFile(path.join(folder, "running.json"), JSON.stringify({ schema: 1, process: game.pid, started: Number(stdout) }));
  }
  const second = await startApp(inject("executable"), first.dataFolder, services);
  const { page } = second;
  const main = page.getByRole("main");
  const sidebar = page.getByRole("navigation", { name: "Main" });
  await page.setViewportSize({ width: 960, height: 600 });
  await expect.poll(() => sidebar.getByRole("link", { name: /^Running/ }).count()).toBe(4);
  const good = { sidebar: [0, 0], account: [12, 12, 12], currentInView: true, apart: [true, true] };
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
  await page.setViewportSize({ width: 960, height: 400 });
  await expect.poll(() => layout(page)).toEqual({ ...good, scrolls: ["sidebar-middle"] });

  // With the keyboard each item can be reached, and it is in view then.
  await page.keyboard.press("Tab");
  await sidebar.getByRole("link", { name: "Instances", exact: true }).focus();
  for (let press = 0; press < 9; press++) await page.keyboard.press("Tab");
  expect(await page.evaluate(() => {
    const { top, bottom } = document.activeElement!.getBoundingClientRect();
    const middle = document.querySelector(".sidebar-middle")!.getBoundingClientRect();
    return [document.activeElement!.className, top > middle.top - 1, bottom < middle.bottom + 1];
  })).toEqual(["running-game", true, true]);

  // Nothing goes on any more, so the launcher closes without a question.
  await page.setViewportSize({ width: 960, height: 600 });
  await sidebar.getByText("2 tasks running").click();
  for (let left = 2; left > 0; left--) {
    await page.locator(".task-tray").getByRole("button", { name: /^Cancel/ }).first().click();
    await expect.poll(() => page.locator(".task-tray").getByRole("button", { name: /^Cancel/ }).count()).toBe(left - 1);
  }
  await second.finish();
});
