import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Locator } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";

const MANY = 10_000;
/** The longest time in milliseconds that the window may not react. */
const FROZEN = 500;

test.skipIf(!inject("testBuild"))("G1-24 The log of a game is live, and long ones do not freeze the window", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const instance = path.join(dataFolder, "instances", "pvp");
  const game = path.join(instance, ".minecraft");
  await mkdir(path.join(game, "logs"), { recursive: true });
  const content = { schema: 1, name: "PvP", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(instance, "instance.json"), JSON.stringify(content));
  await writeFile(path.join(game, "logs", "latest.log"), "[09:00:00] [main/INFO]: The game before\n");
  const todo = ["args", "log WARN An old pack", "log ERROR It broke", `many ${MANY}`, "log INFO The last one", "wait", "say Bye", "exit 7"];
  await writeFile(path.join(game, "stand-in-java.txt"), todo.join("\n"));
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();
  // The clipboard is the one of the user who works on this computer meanwhile, so nothing is written there.
  await page.evaluate(() => {
    navigator.clipboard.writeText = (text) => {
      (window as { copied?: string }).copied = text;
      return Promise.resolve();
    };
  });
  const copied = () => page.evaluate(() => (window as { copied?: string }).copied ?? "");
  // The longest time that the page was busy with one thing.
  await page.evaluate(() => {
    const watch = window as { longest?: number };
    watch.longest = 0;
    const seen = (list: PerformanceObserverEntryList) => {
      for (const { duration } of list.getEntries()) watch.longest = Math.max(watch.longest!, duration);
    };
    new PerformanceObserver(seen).observe({ type: "longtask", buffered: false });
  });
  const longest = () => page.evaluate(() => (window as { longest?: number }).longest!);

  // Before a game was started from here, the log is the one of the game before.
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Logs" }).click();
  const log = main.getByRole("region", { name: "Game log" });
  await log.getByText("09:00:00 main/INFO The game before").waitFor();

  // All lines come while the game runs, and the end is in view.
  await main.getByRole("button", { name: "Play PvP" }).click();
  const last = log.getByText("The last one");
  await last.waitFor({ timeout: 40_000 });
  expect(await log.getByText("The game before").count()).toBe(0);
  const pane = log.getByRole("group", { name: "Lines of the log" });
  const isInView = async (of: Locator = last) => {
    const [line, around] = [(await of.boundingBox())!, (await pane.boundingBox())!];
    return line.y >= around.y && line.y + line.height <= around.y + around.height + 1;
  };
  await expect.poll(() => isInView()).toBe(true);
  // Also beside a command as long as a real one, and without scrolling the screen.
  const command = main.locator(".launch-command");
  await command.evaluate((command) => command.append(" -Dan.option=as.long.as.others".repeat(60)));
  const lowest = async (part: Locator) => { const box = (await part.boundingBox())!; return box.y + box.height; };
  const notice = page.locator(".notice");
  for (const [width, height] of [[1280, 800], [1920, 1000], [2560, 1360]] as const) {
    await page.setViewportSize({ width, height });
    await expect.poll(() => isInView()).toBe(true);
    const { y } = (await notice.boundingBox())!;
    expect(await lowest(pane)).toBeLessThan(y);
    expect(await lowest(command)).toBeLessThan(y);
    expect(await page.evaluate(() => [scrollY, document.documentElement.scrollHeight - innerHeight])).toEqual([0, 0]);
  }
  // In the smallest one the command comes below the log as well, and the end is above the notice.
  await page.setViewportSize({ width: 960, height: 600 });
  await expect.poll(() => isInView()).toBe(true);
  expect(await lowest(pane)).toBeLessThan((await notice.boundingBox())!.y);
  expect((await command.boundingBox())!.y).toBeGreaterThan(await lowest(pane));
  // A window that gets lower takes nothing of the end away.
  await page.setViewportSize({ width: 1280, height: 700 });
  await expect.poll(() => isInView()).toBe(true);
  expect(await log.locator(".game-log-line").count()).toBe(MANY + 4);
  expect(await longest()).toBeLessThan(FROZEN);

  // The whole of it is scrolled through.
  await pane.evaluate(async (pane) => {
    for (let at = pane.scrollHeight; at > 0; at -= pane.scrollHeight / 40) {
      pane.scrollTop = at;
      await new Promise((done) => requestAnimationFrame(done));
    }
    pane.scrollTop = 0;
  });
  expect(await longest()).toBeLessThan(FROZEN);

  // The sign-in is hidden, on the screen and in what is copied.
  await log.getByText("--accessToken [removed]").waitFor();
  await log.getByRole("button", { name: "Copy" }).click();
  await expect.poll(async () => (await copied()).split("\n").length).toBe(MANY + 4);
  expect(await copied()).toContain("--accessToken [removed]");
  // Every token of the stand-in has this word.
  const token = "marked";
  expect((await copied()) + (await main.innerText())).not.toContain(token);
  expect(await readFile(path.join(dataFolder, "logs", "launcher.log"), "utf8")).not.toContain(token);

  // The filters and the search leave what the player looks for.
  await log.getByRole("button", { name: "Info" }).click();
  const lines = async () => (await log.locator(".game-log-line").allInnerTexts()).map((line) => line.replace(/^\S+ /, ""));
  await expect.poll(lines).toEqual(["main/WARN An old pack", "main/ERROR It broke"]);
  await log.getByRole("button", { name: "Errors 1" }).click();
  await expect.poll(lines).toEqual(["main/WARN An old pack"]);
  await log.getByRole("button", { name: "Info" }).click();
  await log.getByRole("searchbox", { name: "Search the log" }).fill("line 9999 ");
  await expect.poll(lines).toEqual(["main/INFO Line 9999 of many"]);
  expect(await longest()).toBeLessThan(FROZEN);

  // When nothing fits, one button brings all of them back.
  await log.getByRole("searchbox", { name: "Search the log" }).fill("nobody wrote this");
  await log.getByRole("button", { name: "Show all lines" }).click();
  await expect.poll(async () => (await lines()).length).toBe(MANY + 4);

  await log.getByRole("button", { name: "Open log folder" }).click();
  await expect.poll(async () => (await readFile(app.browserFile, "utf8")).trim().split("\n").at(-1)?.trim()).toBe(path.join(game, "logs"));

  await page.setViewportSize({ width: 960, height: 600 });
  const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth);
  expect(await sideways()).toBe(0);
  await log.getByRole("searchbox").fill("");
  // The player goes back to the end, and what comes from now on is in view again.
  await pane.focus();
  await page.keyboard.press("End");
  await expect.poll(() => isInView()).toBe(true);
  await writeFile(path.join(game, "go-on.txt"), "");
  await main.getByText("The game ended with an error (number 7). Try again.").waitFor();

  // Of a game that broke, the last line is what the player looks for. The steps with the reason are higher.
  await page.setViewportSize({ width: 1280, height: 800 });
  const { y } = (await notice.boundingBox())!;
  await expect.poll(() => isInView(log.getByText("Bye", { exact: true }))).toBe(true);
  expect(await lowest(pane)).toBeLessThan(y);
  expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBe(0);
  await main.getByText("Your sign-in is hidden here").scrollIntoViewIfNeeded();
  expect(await page.evaluate(() => scrollY)).toBe(0);
  expect(await lowest(main.locator(".logs-card").last())).toBeLessThan(y);
  await app.finish();
});
