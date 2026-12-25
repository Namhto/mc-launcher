import { readFile } from "node:fs/promises";
import path from "node:path";
import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

const choice = (page: Page) => page.getByRole("combobox", { name: "When a game starts" });

test("G1-10 A setting is there after a restart, and the data folder is one step deeper", async () => {
  const first = await startApp(inject("executable"));
  const { page, dataFolder } = first;
  await page.getByRole("link", { name: "Settings" }).click();
  expect(await choice(page).inputValue()).toBe("keepOpen");

  await choice(page).selectOption("Minimise the launcher");

  const file = path.join(dataFolder, "launcher.json");
  const saved = async () => JSON.parse(await readFile(file, "utf8").catch(() => "null")) as unknown;
  await expect.poll(saved).toEqual({ schema: 1, whenGameStarts: "minimise" });
  await first.finish();

  const second = await startApp(inject("executable"), dataFolder);
  const again = second.page;
  await again.setViewportSize({ width: 960, height: 600 });
  await again.getByRole("link", { name: "Settings" }).click();
  await expect.poll(() => choice(again).inputValue()).toBe("minimise");

  // With the keyboard alone: the section opens, and Tab goes on to what is in it.
  const folder = again.getByText(dataFolder, { exact: true });
  await folder.waitFor({ state: "attached" });
  expect(await folder.isVisible()).toBe(false);
  await again.locator("summary").focus();
  await again.keyboard.press("Enter");
  expect(await folder.isVisible()).toBe(true);
  await again.keyboard.press("Tab");
  expect(await again.evaluate(() => document.activeElement!.getAttribute("aria-label"))).toBe("Copy: Data folder");
  expect(await again.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  await second.finish();
});
