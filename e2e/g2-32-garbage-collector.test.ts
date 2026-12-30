import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";
import { frameProblems, WIDTHS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-32 The garbage collector is one that the Java of the instance has", async () => {
  const server = await mojang();
  // The demo asks for no account.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances", "tuned");
  await mkdir(path.join(folder, ".minecraft"), { recursive: true });
  await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: "Tuned", game: { version: "1.1", type: "release" } }));
  const kept = async () => (JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8")) as { java?: object }).java;
  const main = page.getByRole("main");
  const choice = main.getByRole("combobox", { name: "Garbage collector" });
  const entry = (name: RegExp) => main.getByRole("option", { name });
  const goTo = (part: string) => page.evaluate((part) => void (window.location.hash = `#/instance/tuned/${part}`), part);
  /** What the game was started with. The command of the launch before is there until then. */
  const play = async (has: RegExp) => {
    await main.getByRole("button", { name: "Play" }).click();
    await goTo("logs");
    const command = main.locator(".launch-command").filter({ hasText: has });
    await command.waitFor({ timeout: 30_000 });
    return command.innerText();
  };

  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Tuned" }).click();
  await goTo("java");

  // Before the game is there, nobody knows which Java it gets.
  await choice.focus();
  await page.keyboard.press("Enter");
  expect(await frameProblems(page, { width: WIDTHS.form, head: WIDTHS.list })).toEqual([]);
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect.poll(kept).toEqual({ gc: "zgc" });
  await expect.poll(() => choice.innerText()).toBe("ZGC");

  // Java 8 has none, and the game starts all the same.
  expect(await play(/ -Xmx/)).not.toMatch(/-XX:\+Use\w*GC/);
  await goTo("java");
  const instead = main.getByText("Java 8, which this instance runs on, has no ZGC, so Automatic holds.");
  await instead.waitFor();
  expect(await choice.innerText()).toBe("ZGC");
  await choice.click();
  const zgc = entry(/^ZGC Java 8, which this instance runs on, has no ZGC\.$/);
  expect(await zgc.getAttribute("aria-disabled")).toBe("true");
  await zgc.click({ force: true });
  expect(await kept()).toEqual({ gc: "zgc" });
  await entry(/^G1/).click();
  await expect.poll(kept).toEqual({ gc: "g1" });
  await expect.poll(() => instead.count()).toBe(0);
  expect(await frameProblems(page, { width: WIDTHS.form, head: WIDTHS.list })).toEqual([]);

  await play(/ -XX:\+UseG1GC /);
  await goTo("java");
  // An option for the same gives way, and says where the choice is.
  await main.getByRole("textbox", { name: "Add a Java option" }).fill("-XX:+UseSerialGC");
  await page.keyboard.press("Enter");
  await main.getByRole("button", { name: "Go to the choice" }).click();
  await expect.poll(() => choice.evaluate((button) => button === document.activeElement)).toBe(true);
});
