import { spawn } from "node:child_process";
import { appendFile, mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { expect, inject, onTestFinished, test } from "vitest";
import { type App, problemsOf, startApp } from "./app";
import { choose } from "./dropdown";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { runs } from "./processes";
import { filledActions, frameProblems, WIDTHS } from "./screen-rules";

/** Reads a file that a program writes sooner or later. */
async function eventually(file: string) {
  for (const end = Date.now() + 10_000; Date.now() < end; await sleep(50)) {
    const text = await readFile(file, "utf8").catch(() => "");
    if (text) return text;
  }
  throw new Error(`${file} did not appear`);
}

test.skipIf(!inject("testBuild"))("G1-23 A game runs on its own, and the launcher shows and stops it", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  const instance = path.join(dataFolder, "instances", "pvp");
  const game = path.join(instance, ".minecraft");
  await mkdir(game, { recursive: true });
  const content = { schema: 1, name: "PvP", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(instance, "instance.json"), JSON.stringify(content));
  // What the stand-in for the game does: it opens a window, starts another process, and both wait.
  await writeFile(path.join(game, "stand-in-java.txt"), "window\nchild\nwait\n");
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();
  const whenGameStarts = async ({ page }: App, choice: string) => {
    await page.getByRole("link", { name: "Settings" }).first().click();
    await choose(page.getByRole("combobox", { name: "When a game starts" }), choice);
    await page.getByRole("link", { name: "Instances" }).first().click();
  };
  const card = ({ page }: App) => page.getByRole("main").getByRole("listitem").filter({ hasText: "PvP" });

  // The window stays, and shows the game on the card, in the sidebar and at the top of the instance.
  await card(app).getByRole("button", { name: "Play PvP" }).click();
  await card(app).getByRole("button", { name: "Logs: PvP" }).waitFor({ timeout: 20_000 });
  await card(app).getByText("Running", { exact: true }).waitFor();
  expect(await filledActions(page)).toEqual([]);
  expect(await app.isMinimized()).toBe(false);
  // The card can stop it too. All three buttons fit on it in the smallest window.
  await page.setViewportSize({ width: 960, height: 600 });
  const actions = card(app).locator(".instance-actions");
  expect(await actions.evaluate((all) => all.scrollWidth - all.clientWidth)).toBe(0);
  await card(app).getByRole("button", { name: "Stop game: PvP" }).click();
  await page.getByRole("dialog", { name: "Stop the game of PvP?" }).getByRole("button", { name: "Keep playing" }).click();
  // As a row of the list it has a Stop as well, on the left of its logs.
  await page.getByRole("main").getByRole("button", { name: "List" }).click();
  const stop = card(app).getByRole("button", { name: "Stop game: PvP" });
  const [ofStop, ofLogs] = [(await stop.boundingBox())!, (await card(app).getByRole("button", { name: "Logs: PvP" }).boundingBox())!];
  expect(ofStop.x + ofStop.width).toBeLessThan(ofLogs.x);
  expect(ofStop.y).toBe(ofLogs.y);
  await stop.click();
  await page.getByRole("dialog", { name: "Stop the game of PvP?" }).getByRole("button", { name: "Keep playing" }).click();
  await page.getByRole("main").getByRole("button", { name: "Cards" }).click();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Running PvP" }).click();
  await page.getByRole("region", { name: "Launch command" }).waitFor();
  expect(await page.getByRole("region", { name: "Launch steps" }).count()).toBe(0);
  const running = JSON.parse(await eventually(path.join(instance, "running.json"))) as { process: number };
  const child = Number(await eventually(path.join(game, "child.txt")));
  expect([running.process, child].map(runs)).toEqual([true, true]);
  await expect.poll(() => app.isMaximized(running.process), { timeout: 10_000 }).toBe(true);
  await page.setViewportSize({ width: 960, height: 600 });
  const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth);
  expect(await sideways()).toBe(0);
  // With all that stands beside the name, the menu is still in the same line.
  const top = async (name: string) => (await page.getByRole("main").getByRole("button", { name, exact: true }).boundingBox())!.y;
  expect(await top("More")).toBe(await top("Stop game"));

  // Stop asks first, and then nothing is left of it.
  await page.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Keep playing" }).click();
  expect(runs(running.process)).toBe(true);
  await page.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await expect.poll(() => [running.process, child].map(runs)).toEqual([false, false]);
  await page.getByRole("button", { name: "Play PvP" }).waitFor();
  expect(await page.getByRole("link", { name: /Running/ }).count()).toBe(0);

  // The window goes down when the player wants that.
  await whenGameStarts(app, "Minimise MC Launcher");
  const goOn = path.join(game, "go-on.txt");
  await card(app).getByText("Played today").waitFor();
  const playAndEnd = async (end: string) => {
    await rm(goOn, { force: true });
    await writeFile(path.join(game, "stand-in-java.txt"), `wait\n${end}`);
    await card(app).getByRole("button", { name: "Play PvP" }).click();
    await expect.poll(() => app.isMinimized(), { timeout: 20_000 }).toBe(true);
    await writeFile(goOn, "");
  };
  // After a game that ended as it should, it stays there.
  await playAndEnd("");
  await card(app).getByRole("button", { name: "Play PvP" }).waitFor();
  expect(await app.isMinimized()).toBe(true);
  // The player gets it back, as a second start does.
  await app.startAgain();
  await expect.poll(() => app.isMinimized()).toBe(false);
  // This one broke: the window comes back, and the logs are open and say so.
  await playAndEnd("exit 7\n");
  await expect.poll(() => app.isMinimized(), { timeout: 10_000 }).toBe(false);
  await page.getByText("The game ended with an error (number 7). Try again.").waitFor();
  const steps = page.getByRole("region", { name: "Launch steps" });
  await steps.getByRole("button", { name: "Check game files" }).click();
  await steps.getByText("Every file is as it should be").waitFor();
  expect(await steps.getByRole("link").count()).toBe(0);
  await page.getByRole("link", { name: "Instances" }).first().click();
  await card(app).getByText("The game ended with an error. The logs say why.").waitFor();
  // Both sentences lead somewhere: this one to the logs, on a card and in a row, where all the rest opens the instance.
  for (const layout of ["List", "Cards"]) {
    await page.getByRole("button", { name: layout }).click();
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
    await card(app).getByRole("link", { name: "The logs say why. Open the logs of PvP" }).filter({ visible: true }).click();
    await page.getByRole("button", { name: "Open log folder" }).waitFor();
    await page.getByRole("link", { name: "Instances" }).first().click();
  }
  await rm(goOn);

  // Java itself crashes: what it wrote is kept, and the token is in no file, also when a virus scanner looks
  // at that file in the same moment. It lets go by itself: the end of its process can take longer than the launcher waits.
  await writeFile(path.join(game, "stand-in-java.txt"), "scanned-crash\n");
  const looks = `$file = '${path.join(instance, "java-crash.raw").replaceAll("'", "''")}'
    while (-not $open) { try { $open = [IO.File]::Open($file, 'Open', 'Read', 'Read') } catch { Start-Sleep -Milliseconds 10 } }
    Start-Sleep -Milliseconds 200
    $open.Close()`;
  const scanner = spawn("powershell", ["-NoProfile", "-Command", looks], { stdio: "ignore", windowsHide: true });
  onTestFinished(() => void scanner.kill());
  await card(app).getByRole("button", { name: "Play PvP" }).click();
  expect(await eventually(path.join(instance, "java-crash.log"))).toContain("[removed]");
  await page.getByText("The game ended with an error (number 1). Try again.").waitFor();
  const told = await readFile(path.join(dataFolder, "logs/launcher.log"), "utf8");
  expect(await readdir(instance), told).not.toContain("java-crash.raw");
  const files = await readdir(dataFolder, { recursive: true, withFileTypes: true });
  // Nobody else can read the lock while the launcher runs. It is empty.
  const ours = files.filter((file) => file.isFile() && file.name !== "launcher.lock");
  const texts = await Promise.all(ours.map((file) => readFile(path.join(file.parentPath, file.name), "latin1")));
  expect(texts.length).toBeGreaterThan(5);
  expect(texts.filter((text) => text.includes("marked-minecraft"))).toEqual([]);

  // It closes once the window of the game is there and maximised, and the game goes on.
  await whenGameStarts(app, "Close MC Launcher");
  await writeFile(path.join(game, "stand-in-java.txt"), "window\nwait\n");
  await card(app).getByRole("button", { name: "Play PvP" }).click();
  await app.ended();
  const alone = JSON.parse(await readFile(path.join(instance, "running.json"), "utf8")) as { process: number };
  expect(runs(alone.process)).toBe(true);
  expect(await app.isMaximized(alone.process)).toBe(true);

  // The next start of the launcher finds it, and can stop it as well.
  const again = await startApp(inject("executable"), dataFolder, more);
  const logs = path.join(game, "logs");
  await mkdir(logs, { recursive: true });
  await writeFile(path.join(logs, "latest.log"), "[09:00:00] [main/INFO]: Before the launcher came\n");
  await card(again).getByRole("button", { name: "Logs: PvP" }).click();
  // Its log is live as well, from the file that the game writes.
  const log = again.page.getByRole("region", { name: "Game log" });
  await log.getByText("Before the launcher came").waitFor();
  await appendFile(path.join(logs, "latest.log"), "[09:00:01] [main/INFO]: After it came\n");
  await log.getByText("After it came").waitFor();
  await again.page.getByRole("button", { name: "Stop game" }).click();
  await again.page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await expect.poll(() => runs(alone.process)).toBe(false);

  expect(await problemsOf(again.page)).toEqual([]);
  // A game that opens in full screen by its own options is left as it is, and the launcher closes all the same.
  await writeFile(path.join(game, "stand-in-java.txt"), "full-screen\nwait\n");
  await again.page.getByRole("button", { name: "Play PvP" }).click();
  await again.ended();
  const full = JSON.parse(await readFile(path.join(instance, "running.json"), "utf8")) as { process: number };
  expect(runs(full.process)).toBe(true);
  expect(await again.isMaximized(full.process)).toBe(false);
});
