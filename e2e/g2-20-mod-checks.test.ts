import { mkdir, readdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { stepsOf } from "./launch";
import { signInWithCode, standIn } from "./microsoft";
import { type Mod, modrinth } from "./modrinth";
import { aMod } from "./mods";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS, WINDOWS } from "./screen-rules";

const ANY = ">=0.1.0";
const lights = aMod("Lights", ANY, { id: "lights", depends: { glass: "*" } });
const MODS: Mod[] = [
  { name: "Lights", needs: ["Glass"], jar: lights },
  { name: "Glass", jar: aMod("Glass", ANY, { id: "glass" }) },
];

test.skipIf(!inject("testBuild"))("G2-20 Mods that do not fit are said before the game starts, each with what helps", async () => {
  const microsoft = await standIn();
  const source = modrinth(MODS);
  const server = await mojang((request, response) =>
    request.url!.startsWith("/modrinth") ? source.answers(request, response) : microsoft.listener(request, response),
  );
  const whole = server.client;
  let fetched = 0;
  server.client = (response) => {
    fetched += 1;
    whole(response);
  };
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const folder = path.join(dataFolder, "instances", "modded");
  const mods = path.join(folder, ".minecraft", "mods");
  await mkdir(mods, { recursive: true });
  const kept = { schema: 1, name: "Modded", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(kept));
  await writeFile(path.join(mods, "lights.jar"), lights);
  await writeFile(path.join(mods, "candles-1.jar"), aMod("Candles", ANY, { id: "candles", version: "1.0.0" }));
  await writeFile(path.join(mods, "candles-2.jar"), aMod("Candles", ANY, { id: "candles", version: "2.0.0" }));
  await writeFile(path.join(mods, "fires.jar"), aMod("Fires", ANY, { id: "fires", depends: { minecraft: ">=1.21" } }));
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole("link", { name: /^Account/ }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();

  // The logs open by themselves, and nothing was fetched for a game that would stop.
  await main.getByRole("button", { name: "Play Modded" }).click();
  const found = main.getByRole("group", { name: "Mods that do not fit" });
  await found.getByRole("button", { name: "Install Glass" }).waitFor({ timeout: 20_000 });
  const lines = async () => (await found.getByRole("listitem").allInnerTexts()).map((line) => line.replace(/\s+/g, " ").trim());
  expect(await lines()).toEqual([
    "Fires is not made for Minecraft 1.1. Turn off Fires Remove Fires",
    "Glass is missing. It is needed by Lights. Install Turn off Lights",
    "Candles is there twice, in version 1.0.0 and in version 2.0.0. The game takes only one of them. Remove Candles 1.0.0",
  ]);
  expect(fetched).toBe(0);
  expect(await found.innerText()).not.toMatch(TECHNICAL);
  expect(await filledActions(page)).toEqual(["Play"]);
  // The game has written nothing yet, so there is no log beside them.
  expect(await main.getByRole("region", { name: "Game log" }).count()).toBe(0);
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    expect(await frameProblems(page, { width: WIDTHS.list }), `at ${window.width}`).toEqual([]);
  }
  await page.setViewportSize({ width: 960, height: 600 });

  // Each way to help takes its line away, and the keyboard stays there.
  await found.getByRole("button", { name: "Install Glass" }).press("Enter");
  await expect.poll(async () => (await lines()).length, { timeout: 20_000 }).toBe(2);
  await found.getByRole("button", { name: "Turn off Fires" }).press("Enter");
  await expect.poll(async () => (await lines()).length).toBe(1);
  expect(await found.evaluate((one) => one === document.activeElement)).toBe(true);
  await found.getByRole("button", { name: "Remove Candles 1.0.0" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Remove", exact: true }).click();
  await found.getByText("The game can start with your mods now.").waitFor();
  // That sentence is there before: a mod that is there twice stops no game.
  await expect.poll(async () => (await readdir(mods)).sort(), { timeout: 5000 }).toEqual(["candles-2.jar", "fires.jar.disabled", "glass.jar", "lights.jar"]);
  await expect.poll(async () => (await lines()).length).toBe(0);
  expect(await found.getByRole("button", { name: "Start anyway" }).count()).toBe(0);

  await found.getByRole("button", { name: "Try again" }).click();
  const steps = main.getByRole("region", { name: "Launch steps" });
  const all = () => stepsOf(page, "modded");
  const ended = () => expect.poll(async () => (await all()).at(-1), { timeout: 20_000 }).toBe("The game has ended (done)");
  await ended();
  expect(await all()).toContain("Your mods fit (done)");
  expect(fetched).toBe(1);

  // A mod that is there twice stops nothing. A line above the log says it and opens, and what is done about it waits for the game. A newer
  // library that is packed into a mod counts more than the older one beside it, as Fabric has it.
  await writeFile(path.join(mods, "candles-1.jar"), aMod("Candles", ANY, { id: "candles", version: "1.0.0" }));
  await writeFile(path.join(mods, "lamps.jar"), aMod("Lamps", ANY, { id: "lamps", depends: { glass: ">=2" }, inside: aMod("Glass", ANY, { id: "glass", version: "2.0.0" }) }));
  await main.getByRole("button", { name: "Play Modded" }).click();
  await main.getByText("Your mods fit, but some are there twice Which ones, and what helps").click();
  await ended();
  expect(await steps.count()).toBe(0);
  await expect.poll(lines).toEqual(["Candles is there twice, in version 1.0.0 and in version 2.0.0. The game takes only one of them. Remove Candles 1.0.0"]);

  // What a mod says of itself can be wrong, so the player can start all the same.
  await writeFile(path.join(mods, "more.jar"), aMod("More", ANY, { id: "more", depends: { minecraft: ">=1.21", none: "*" } }));
  await main.getByRole("button", { name: "Play Modded" }).click();
  await found.getByRole("button", { name: "Start anyway" }).click();
  await ended();
  await main.getByText("Some mods do not fit, and you start the game anyway").click();
  await found.getByText("Not found on Modrinth").waitFor({ timeout: 20_000 });
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    expect(await frameProblems(page, { width: WIDTHS.list }), `at ${window.width}`).toEqual([]);
  }

  // A game with mods that ends with an error leads to them. The answer of a check is in view, also in the narrow column of the steps.
  await page.setViewportSize({ width: 1280, height: 800 });
  await writeFile(path.join(folder, ".minecraft", "stand-in-java.txt"), "exit 7\n");
  await main.getByRole("button", { name: "Play Modded" }).click();
  await found.getByRole("button", { name: "Start anyway" }).click();
  await steps.getByRole("button", { name: "Check game files" }).click({ timeout: 20_000 });
  const answer = steps.getByText("Every file is as it should be");
  await answer.waitFor({ timeout: 20_000 });
  const end = async (part: typeof answer) => part.evaluate((one) => one.getBoundingClientRect().bottom);
  await expect.poll(async () => (await end(answer)) <= (await end(main.locator(".logs-about")))).toBe(true);
  await steps.getByRole("link", { name: "Go to the mods" }).click();
  await main.getByRole("table").waitFor();
  expect(new URL(page.url()).hash).toBe("#/instance/modded/mods");
  await app.finish();
});
