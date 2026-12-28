import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { files, restOfTheWay, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-25 After the first sign-in, Play is the only thing to press", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  let asked = 0;
  // The game stops arriving after a third of it, until the test lets it go on.
  let goOn = () => {};
  const mayGoOn = new Promise<void>((done) => (goOn = done));
  server.client = (response) => {
    asked += 1;
    response.writeHead(200, { "Content-Length": server.size });
    response.write(server.content.subarray(0, server.size / 3));
    void mayGoOn.then(() => response.end(server.content.subarray(server.size / 3)));
  };
  const services = { MC_LAUNCHER_TEST_SERVICES: server.address };
  const app = await startApp(inject("executable"), undefined, services);
  const { page, dataFolder } = app;
  const main = page.getByRole("main");

  // A new player is led to the sign-in.
  await main.getByText("Sign in with your Microsoft account to play.").waitFor();
  expect(await filledActions(page)).toEqual(["Sign in"]);
  await main.getByRole("link", { name: "Sign in" }).click();
  microsoft.answers.push(
    [200, { device_code: "marked-device", user_code: "ABCD2345", verification_uri: "https://a.example", expires_in: 900 }],
    [200, { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 }],
    ...restOfTheWay,
  );
  await page.getByRole("button", { name: "Use a code on another device" }).click();

  // From here on nothing is pressed but Play.
  await main.getByText("Welcome, PixelMarten. The latest Minecraft is set up for you.").waitFor();
  expect(await filledActions(page)).toEqual(["Play"]);
  expect(await main.getByRole("heading", { level: 2 }).allInnerTexts()).toEqual(["Minecraft 1.1"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  for (const window of WINDOWS.toReversed()) {
    await page.setViewportSize(window);
    expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);
  }
  expect(asked).toBe(0);
  expect((await files(path.join(dataFolder, "shared"))).length).toBe(0);
  const instance = path.join(dataFolder, "instances", "minecraft-1-1");
  await writeFile(path.join(instance, ".minecraft", "stand-in-java.txt"), "wait\n");
  const play = main.getByRole("button", { name: "Play Minecraft 1.1" });
  const place = (await play.boundingBox())!;
  await play.press("Enter");

  // The button and the tray say how far it is. It stays where it is and keeps the keyboard, also when the game runs.
  const keyboard = () => page.evaluate(() => document.activeElement!.getAttribute("aria-label"));
  await expect.poll(keyboard, { timeout: 20_000 }).toMatch(/^Downloading [1-9]\d?%: Minecraft 1\.1\./);
  const working = (await main.getByRole("button", { name: /^Downloading/ }).boundingBox())!;
  expect(working.y).toBe(place.y);
  expect(working.x + working.width).toBeCloseTo(place.x + place.width, 0);
  await page.getByRole("button", { name: /1 task running/ }).click();
  await page.getByText(/^Minecraft 1\.1: /).waitFor();
  await page.keyboard.press("Escape");
  await main.getByRole("button", { name: /^Downloading/ }).focus();
  goOn();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Running Minecraft 1.1" }).waitFor({ timeout: 20_000 });
  expect(asked).toBe(1);
  await expect.poll(keyboard).toBe("Logs: Minecraft 1.1");
  const logs = (await main.getByRole("button", { name: "Logs: Minecraft 1.1" }).boundingBox())!;
  expect(logs.x + logs.width).toBeCloseTo(place.x + place.width, 0);
  // The Stop beside it fits in the smallest window as well.
  await main.getByRole("button", { name: "Stop game: Minecraft 1.1" }).waitFor();
  expect(await frameProblems(page, { width: WIDTHS.list })).toEqual([]);

  // It can be deleted like any other, and does not come again.
  await writeFile(path.join(instance, ".minecraft", "go-on.txt"), "");
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: /^Running/ }).waitFor({ state: "detached" });
  await page.evaluate(() => void (window.location.hash = "#/instance/minecraft-1-1"));
  await page.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: /^Delete/ }).click();
  await page.getByRole("dialog").getByRole("button", { name: /^Delete/ }).click();
  await main.getByText("You have no instance yet.").waitFor();
  await app.finish();
  const again = await startApp(inject("executable"), dataFolder, services);
  await again.page.getByText("You have no instance yet.").waitFor();
  expect(JSON.parse(await readFile(path.join(dataFolder, "launcher.json"), "utf8"))).toMatchObject({
    firstSignIn: { instance: "minecraft-1-1" },
  });
  await again.finish();
});
