import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { stepsOf } from "./launch";
import { type Reply, renewed, restOfTheWay, signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";

test.skipIf(!inject("testBuild"))("G1-16 Play works days later, and without a network", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const services = { MC_LAUNCHER_TEST_SERVICES: server.address };
  const first = await startApp(inject("executable"), undefined, services);
  const { dataFolder } = first;
  const folder = path.join(dataFolder, "instances", "pvp");
  const game = path.join(folder, ".minecraft");
  await mkdir(game, { recursive: true });
  // The program in the place of Java writes down what the game was started with.
  await writeFile(path.join(game, "stand-in-java.txt"), "keep command.txt");
  const token = async () => /--accessToken (\S+)/.exec(await readFile(path.join(game, "command.txt"), "utf8"))?.[1];
  const content = { schema: 1, name: "PvP", game: { version: "1.1", type: "release" } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(content));
  /** Presses Play on the card, and gives the steps on the Logs screen. */
  const play = async ({ page }: typeof first) => {
    await page.getByRole("button", { name: "Play PvP" }).click();
    await page.evaluate(() => (location.hash = "#/instance/pvp/logs"));
    const steps = page.getByRole("region", { name: "Launch steps" });
    const lines = async () => (await steps.getByRole("listitem").allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
    // Once the game runs, the log has the whole screen, and the core still knows them.
    const all = () => stepsOf(page, "pvp");
    return { steps, lines, all };
  };
  const ready = [
    "Game files checked, nothing was missing (done)",
    "Java 8 is ready (done)",
    "The game has ended (done)",
  ];
  await first.page.getByRole("link", { name: "Account Not signed in" }).click();
  await signInWithCode(first.page, microsoft);
  await first.page.getByRole("button", { name: "Go to your instances" }).click();
  const fetched = await play(first);
  await expect.poll(async () => (await fetched.all()).at(-1), { timeout: 20_000 }).toBe("The game has ended (done)");
  expect(await token()).toBe("marked-minecraft");
  await first.finish();

  // Without a network the game that is there is enough for single-player.
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" });
  const alone = await play(second);
  await expect.poll(alone.all, { timeout: 60_000 }).toEqual([
    "The game is not running yet (done)",
    "Your session was not renewed. You can still play in single-player. (noted)",
    ...ready,
  ]);
  await second.page.getByText("Your session was not renewed. You can still play in single-player.").waitFor();
  expect(await alone.steps.count()).toBe(0);
  expect(await second.page.locator("main").innerText()).not.toMatch(/sign (in again|out)/i);
  expect(await token()).toBe("0");
  await second.finish();

  // With one the session is renewed, and nobody is asked.
  const newToken: Reply = [200, { username: "x", access_token: "marked-minecraft-2", token_type: "Bearer", expires_in: 86400 }];
  microsoft.answers.push(renewed, ...restOfTheWay.with(2, newToken));
  const third = await startApp(inject("executable"), dataFolder, services);
  const later = await play(third);
  await expect.poll(later.all, { timeout: 20_000 }).toEqual(["The game is not running yet (done)", "Signed in as PixelMarten (done)", ...ready]);
  expect(microsoft.answers).toEqual([]);
  expect(await token()).toBe("marked-minecraft-2");
  await third.finish();

  // Microsoft wants to see the player again: nothing goes on before that.
  microsoft.answers.push([404, {}]);
  const fourth = await startApp(inject("executable"), dataFolder, services);
  const { page } = fourth;
  await expect.poll(() => microsoft.answers.length).toBe(0);
  microsoft.answers.push([400, { error: "invalid_grant", error_description: "marked" }]);
  const refused = await play(fourth);
  await expect.poll(refused.lines, { timeout: 20_000 }).toEqual([
    "The game is not running yet (done)",
    expect.stringMatching(/^Checking your sign-in \(did not work\) Microsoft wants to see you again .+ Sign in$/),
    "Checking the game files",
    "Checking Java",
    "Starting the game",
  ]);
  await refused.steps.getByRole("link", { name: "Sign in" }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();
  await page.evaluate(() => (location.hash = "#/instance/pvp/logs"));
  await refused.steps.getByRole("button", { name: "Try again" }).click();
  await expect.poll(refused.all, { timeout: 20_000 }).toEqual(["The game is not running yet (done)", "Signed in as PixelMarten (done)", ...ready]);
  await fourth.finish();
});
