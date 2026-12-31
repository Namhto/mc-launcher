import { mkdir, readFile, writeFile } from "node:fs/promises";
import type { ServerResponse } from "node:http";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { stepsOf } from "./launch";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-22 The checks before a launch are on the Logs screen, with what helps", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const whole = server.client;
  const waiting: ServerResponse[] = [];
  server.client = (response) => void waiting.push(response);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const fileOf = (id: string) => path.join(dataFolder, "instances", id, "instance.json");
  for (const name of ["PvP", "Other"]) {
    const id = name.toLowerCase();
    await mkdir(path.join(dataFolder, "instances", id, ".minecraft"), { recursive: true });
    const content = { schema: 1, name, game: { version: "1.1", type: "release" } };
    await writeFile(fileOf(id), JSON.stringify(content));
  }
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();

  // A player who does something else meanwhile is not taken away from it.
  await main.getByRole("button", { name: "Play PvP" }).click();
  await expect.poll(() => waiting.length, { timeout: 20_000 }).toBe(1);
  await main.getByRole("link", { name: "Manage Other" }).click();
  await main.getByRole("textbox", { name: "Name" }).fill("half typed na");
  waiting[0]!.writeHead(404).end();
  await page.getByRole("button", { name: /1 failed/ }).waitFor();
  expect(new URL(page.url()).hash).toBe("#/instance/other/settings");
  expect(JSON.parse(await readFile(fileOf("other"), "utf8"))).toMatchObject({ name: "Other" });
  await main.getByRole("textbox", { name: "Name" }).fill("Other");
  await page.getByRole("link", { name: "Instances" }).first().click();

  // The logs open by themselves when a check fails, and say which.
  server.client = (response) => void response.writeHead(404).end();
  await main.getByRole("button", { name: "Play PvP" }).click();
  await main.getByRole("navigation").getByRole("link", { name: "Logs" }).waitFor({ timeout: 20_000 });
  const steps = main.getByRole("region", { name: "Launch steps" });
  const lines = async () => (await steps.getByRole("listitem").allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
  const player = await page.locator(".sidebar-account-name").innerText();
  await expect.poll(lines).toEqual([
    "The game is not running yet (done)",
    `Signed in as ${player} (done)`,
    expect.stringMatching(/^Checking the game files \(did not work\) .+ Try again$/),
    "Checking Java",
    "Starting the game",
  ]);
  await page.setViewportSize({ width: 960, height: 600 });
  const sideways = () => page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth);
  expect(await sideways()).toBe(0);

  // Try again goes the whole way once the file is there.
  server.client = whole;
  await steps.getByRole("button", { name: "Try again" }).press("Enter");
  expect(await steps.getByRole("heading").evaluate((one) => one === document.activeElement)).toBe(true);
  await expect.poll(() => stepsOf(page, "pvp"), { timeout: 20_000 }).toEqual([
    "The game is not running yet (done)",
    `Signed in as ${player} (done)`,
    "Game files downloaded and checked (done)",
    "Java 8 is ready (done)",
    "The game has ended (done)",
  ]);
  // The game ran, so the log has all the room, and the keyboard went there with it.
  await expect.poll(() => steps.count()).toBe(0);
  expect(await main.getByRole("region", { name: "Game log" }).evaluate((one) => one === document.activeElement)).toBe(true);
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
  await command.waitFor();
  expect(await steps.count()).toBe(0);
  await app.finish();
});
