import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";
import { filledActions, nameBeside, setCollapsed, TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-9 An instance is created, and the task tray follows its install", async () => {
  const server = await mojang();
  // The game stops arriving after a third of it, until the test lets it go on.
  const stalls: typeof server.client = (response) => {
    response.writeHead(200, { "Content-Length": server.size });
    response.write(Buffer.alloc(server.size / 3, "the game itself"));
  };
  server.client = stalls;
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const instances = path.join(dataFolder, "instances");
  const main = page.getByRole("main");
  await mkdir(path.join(instances, "vanilla-1-1"));
  await writeFile(path.join(instances, "vanilla-1-1", "mine.txt"), "mine");
  await page.setViewportSize({ width: 960, height: 600 });
  await main.getByRole("link", { name: "New instance" }).click();

  // Everything is filled in, and the folder is not the one that is there.
  const name = page.getByRole("textbox", { name: "Name", exact: true });
  await name.waitFor();
  expect(await name.inputValue()).toBe("Vanilla 1.1");
  expect(await page.getByRole("radio", { name: "Vanilla" }).isChecked()).toBe(true);
  expect(await filledActions(page)).toEqual(["Create instance"]);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  const folder = page.getByRole("textbox", { name: "Folder name" });
  expect(await folder.isVisible()).toBe(false);
  await page.getByText("More options").click();
  await expect.poll(() => folder.inputValue()).toBe("vanilla-1-1-2");
  const layout = await page.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    small: [...document.querySelectorAll("a, button, summary, input:not([type=radio]), select, label:has([type=radio])")]
      .map((control) => control.getBoundingClientRect())
      .filter(({ width, height, right }) => width < 44 || height < 44 || right > innerWidth).length,
  }));
  expect(layout).toEqual({ sideways: 0, small: 0 });

  // Cancel leads back and makes nothing.
  await main.getByRole("link", { name: "Cancel" }).click();
  await main.getByRole("heading", { name: "Instances", level: 1 }).waitFor();
  expect(await readdir(instances)).toEqual(["vanilla-1-1"]);
  await main.getByRole("link", { name: "New instance" }).click();
  await name.waitFor();
  await page.getByText("More options").click();

  // A folder that is taken is not used, and the player goes on from there.
  await folder.fill("vanilla-1-1");
  await main.getByRole("button", { name: "Create instance" }).click();
  const refusal = main.getByText("There is a folder with this name already. Choose another name for it.");
  await refusal.waitFor();
  const { y, height } = (await refusal.boundingBox())!;
  expect(y >= 0 && y + height <= 600).toBe(true);
  await folder.fill("");
  expect(await refusal.count()).toBe(0);
  await name.fill("Survival");
  await name.press("Enter");

  // Back on Instances, with the instance there and its game on the way.
  await main.getByRole("heading", { name: "Survival" }).waitFor();
  const tray = page.getByRole("region", { name: "Tasks" });
  const trayButton = page.getByRole("button", { name: /tasks? running|failed|^Tasks/ });
  await expect.poll(() => trayButton.innerText()).toMatch(/^1 task running/);
  await trayButton.click();
  await tray.getByText("Survival: getting the game").waitFor();
  await tray.getByText("Downloading the game").waitFor();
  await expect.poll(() => tray.innerText(), { timeout: 5000 }).toMatch(/3\d% · 2\.\d of 6\.\d MB/);
  const place = (await tray.boundingBox())!;
  expect(place.x >= 0 && place.y >= 0 && place.x + place.width <= 960 && place.y + place.height <= 600).toBe(true);

  // The button of the instance says the same, and leads to the tray.
  await page.keyboard.press("Escape");
  await expect.poll(() => tray.count()).toBe(0);
  const progress = main.getByRole("button", { name: /^Downloading 3\d%: Survival\. Open tasks$/ });
  expect(await progress.innerText()).toMatch(/^Downloading 3\d%$/);
  await progress.click();
  await tray.waitFor();
  expect(await tray.evaluate((opened) => opened === document.activeElement)).toBe(true);

  // Cancel leaves no unfinished file.
  await tray.getByRole("button", { name: "Cancel" }).click();
  await tray.getByText("Cancelled by you. No half file was left behind.").waitFor();
  await main.getByRole("button", { name: "Play Survival" }).waitFor();
  expect(await readdir(path.join(dataFolder, "cache", "downloads"))).toEqual([]);
  await tray.getByRole("button", { name: "Clear finished" }).click();
  await trayButton.waitFor({ state: "detached" });

  // The server fails, and Retry finishes the task when it works again.
  server.client = (response) => void response.writeHead(404).end();
  await main.getByRole("link", { name: "New instance" }).click();
  await name.fill("PvP");
  await main.getByRole("button", { name: "Create instance" }).click();
  await main.getByRole("heading", { name: "PvP" }).waitFor();
  await expect.poll(() => trayButton.innerText()).toMatch(/1 failed/);
  // In the collapsed sidebar a mark says so, and the words stand beside it.
  const mark = trayButton.locator(".needs-mark");
  expect(await mark.isVisible()).toBe(false);
  await setCollapsed(page, true);
  expect(await mark.boundingBox()).toMatchObject({ width: 16, height: 16 });
  await trayButton.hover();
  expect(await nameBeside(page)).toBe("Tasks 1 failed");
  await setCollapsed(page, false);
  await trayButton.click();
  await tray.getByRole("heading", { name: "Needs you" }).waitFor();
  server.client = server.send;
  await tray.getByRole("button", { name: "Retry" }).click();
  await tray.getByText("Downloaded and checked").waitFor();

  // Each has its own folder, the game is in the shared one, and what was there is untouched.
  expect((await readdir(instances)).sort()).toEqual(["pvp", "survival", "vanilla-1-1"]);
  expect((await readdir(path.join(instances, "pvp"))).sort()).toEqual([".minecraft", "instance.json"]);
  expect(JSON.parse(await readFile(path.join(instances, "pvp", "instance.json"), "utf8"))).toEqual({
    schema: 1,
    name: "PvP",
    game: { version: "1.1", type: "release" },
    colour: "green",
  });
  expect(await readdir(path.join(instances, "vanilla-1-1"))).toEqual(["mine.txt"]);
  expect((await readFile(path.join(dataFolder, "shared", "versions", "1.1", "1.1.jar"))).length).toBe(server.size);

  // With the last task the tray goes, and the keyboard is on the current item of the sidebar.
  await tray.getByRole("button", { name: "Clear finished" }).focus();
  await page.keyboard.press("Enter");
  await trayButton.waitFor({ state: "detached" });
  const focused = page.locator(":focus-visible");
  expect(await focused.innerText()).toBe("Instances");

  // While something runs, the launcher asks before it closes, also when its window is minimized.
  await rm(path.join(dataFolder, "shared", "versions", "1.1"), { recursive: true });
  server.client = stalls;
  await main.getByRole("link", { name: "New instance" }).click();
  await name.fill("Skyblock");
  await name.press("Enter");
  const running = main.getByRole("button", { name: /^Downloading 3\d%: Skyblock\. Open tasks$/ });
  await running.waitFor();
  const question = page.getByRole("dialog", { name: "Close MC Launcher?" });
  app.minimize();
  await expect.poll(() => app.isMinimized()).toBe(true);
  app.askToClose();
  await question.getByText("1 task is still running. Closing stops it, and no half file is left behind.").waitFor();
  expect(await app.isMinimized()).toBe(false);
  await question.getByText("Skyblock: getting the game").waitFor();
  expect(await question.innerText()).not.toMatch(TECHNICAL);
  await question.getByRole("button", { name: "Keep it open" }).click();
  await expect.poll(() => question.count()).toBe(0);
  expect(await running.innerText()).toMatch(/^Downloading 3\d%$/);
  app.askToClose();
  await question.getByRole("button", { name: "Close" }).click();
  await app.ended();
  expect(await readdir(path.join(dataFolder, "cache", "downloads"))).toEqual([]);
  expect(await readdir(path.join(dataFolder, "shared", "versions", "1.1"))).not.toContain("1.1.jar");

  // With nothing running it closes at once.
  await (await startApp(inject("executable"), dataFolder)).finish();
});
