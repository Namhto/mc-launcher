import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-22 The checks before a launch are on the Logs screen, with what helps", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const whole = server.client;
  server.client = (response) => void response.writeHead(404).end();
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  await mkdir(path.join(dataFolder, "instances", "pvp", ".minecraft"), { recursive: true });
  const content = { schema: 1, name: "PvP", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(dataFolder, "instances", "pvp", "instance.json"), JSON.stringify(content));
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();

  // The logs open by themselves when a check fails, and say which.
  await main.getByRole("button", { name: "Play PvP" }).click();
  await main.getByRole("button", { name: "More: Logs" }).waitFor({ timeout: 20_000 });
  const steps = main.getByRole("region", { name: "Launch steps" });
  const lines = async () => (await steps.getByRole("listitem").allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
  const player = await page.locator(".sidebar-account-name").innerText();
  await expect.poll(lines).toEqual([
    "The game is not running yet (done)",
    `Signed in as ${player} (done)`,
    expect.stringMatching(/^Checking the game files \(did not work\) .+ Try again$/),
    "Checking Java",
  ]);
  await page.setViewportSize({ width: 960, height: 600 });
  const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(await sideways()).toBe(0);

  // Try again goes the whole way once the file is there.
  server.client = whole;
  await steps.getByRole("button", { name: "Try again" }).click();
  await expect.poll(lines, { timeout: 20_000 }).toEqual([
    "The game is not running yet (done)",
    `Signed in as ${player} (done)`,
    "Game files downloaded and checked (done)",
    "Java 8 is ready (done)",
  ]);
  const command = main.getByRole("region", { name: "Launch command" });
  expect(await command.innerText()).toMatch(/java .*-cp \.\.\. net\.minecraft\.client\.main\.Main --username /);
  expect(await main.innerText()).not.toContain(dataFolder);
  expect(await sideways()).toBe(0);
  expect(await filledActions(page)).toEqual(["Play"]);

  // The other tab, and back through the menu.
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("textbox", { name: "Name" }).waitFor();
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Logs" }).click();
  await expect.poll(() => steps.getByRole("listitem").count()).toBe(4);
  await app.finish();
});
