import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";

test.skipIf(!inject("testBuild"))("G1-5 The memory of one instance is that of its game alone", async () => {
  const server = await mojang();
  // The demo asks for no account.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  for (const name of ["Large", "Usual"]) {
    const folder = path.join(dataFolder, "instances", name.toLowerCase());
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    const content = { schema: 1, name, game: { version: "1.1", type: "release" } };
    await writeFile(path.join(folder, "instance.json"), JSON.stringify(content));
  }
  const main = page.getByRole("main");
  const slider = main.getByRole("slider", { name: "Memory for the game" });
  /** What the slider says, in megabytes. */
  const memory = async () => parseFloat((await slider.getAttribute("aria-valuetext"))!) * 1024;
  const open = async (screen: "Instances" | "Settings") => {
    await page.getByRole("link", { name: screen, exact: true }).first().click();
  };

  // The first thing on the settings of an instance. In the smallest window all of it is in view.
  await page.setViewportSize({ width: 960, height: 600 });
  // The launcher looks at the folders when its window gets the focus.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Large" }).click();
  await slider.waitFor();
  expect(await main.getByRole("heading", { level: 2 }).first().innerText()).toBe("Memory for the game");
  await main.getByText(/^This computer has [\d.]+ GB\. The game may use up to [\d.]+ GB, which leaves /).waitFor();
  const usual = await memory();
  await slider.focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await main.getByText("Set for this instance").waitFor();
  expect(await memory()).toBe(usual + 1024);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

  // The launcher default is that of all others.
  await open("Settings");
  await slider.waitFor();
  expect(await memory()).toBe(usual);
  await slider.focus();
  await page.keyboard.press("ArrowLeft");
  const kept = async (file: string) => JSON.parse(await readFile(path.join(dataFolder, file), "utf8").catch(() => "{}")) as object;
  await expect.poll(() => kept("launcher.json")).toMatchObject({ java: { memoryMb: usual - 512 } });
  expect(await kept("instances/large/instance.json")).toMatchObject({ java: { memoryMb: usual + 1024 } });

  for (const [name, megabytes] of [["Large", usual + 1024], ["Usual", usual - 512]] as const) {
    await open("Instances");
    await main.getByRole("button", { name: `Play ${name}` }).click();
    await page.evaluate((id) => void (window.location.hash = `#/instance/${id}/logs`), name.toLowerCase());
    await main.getByText(new RegExp(` -Xmx${megabytes}M `)).waitFor({ timeout: 20_000 });
  }
  await app.finish();
});
