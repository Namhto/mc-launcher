import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";

const choice = (page: Page) => page.getByRole("combobox", { name: "When a game starts" });

test("G1-10 A setting is there after a restart, and the data folder is one step deeper", async () => {
  const first = await startApp(inject("executable"));
  const { page, dataFolder } = first;
  await page.getByRole("link", { name: "Settings" }).click();
  expect(await choice(page).innerText()).toBe("Keep MC Launcher open");

  await choose(choice(page), "Minimise MC Launcher");

  const file = path.join(dataFolder, "launcher.json");
  const saved = async () => JSON.parse(await readFile(file, "utf8").catch(() => "null")) as unknown;
  await expect.poll(saved).toMatchObject({ schema: 2, whenGameStarts: "minimise" });
  await first.finish();

  const second = await startApp(inject("executable"), dataFolder);
  const again = second.page;
  await again.setViewportSize({ width: 960, height: 600 });
  await again.getByRole("link", { name: "Settings" }).click();
  await expect.poll(() => choice(again).innerText()).toBe("Minimise MC Launcher");

  // The log of the launcher is a file, and its folder is one press away.
  await second.opensOutside(again.getByRole("button", { name: "Open log folder" }), path.join(dataFolder, "logs"));

  // With the keyboard alone: the section opens, and Tab goes on to what is in it.
  const folder = again.getByTitle(dataFolder, { exact: true });
  await folder.waitFor({ state: "attached" });
  expect(await folder.isVisible()).toBe(false);
  expect(await again.locator("summary").innerText()).toMatch(/^More options\s+The search for worlds, backups and /);
  await again.locator("summary").focus();
  await again.keyboard.press("Enter");
  expect(await folder.isVisible()).toBe(true);
  // The path has one line. When it is too long its middle goes, and the last folder can still be read.
  const [start, end] = [folder.locator("span").first(), folder.locator("span").last()];
  const isCut = (part: typeof start) => part.evaluate((element) => element.scrollWidth > element.clientWidth);
  expect((await folder.boundingBox())!.height).toBeLessThan(24);
  expect(await isCut(end)).toBe(false);
  await start.evaluate((element) => (element.textContent = `${element.textContent}${"\\folder".repeat(30)}`));
  expect([await isCut(start), await isCut(end)]).toEqual([true, false]);
  expect((await folder.boundingBox())!.height).toBeLessThan(24);
  const inside = [again.getByRole("switch", { name: "Search in world names" }), again.getByRole("combobox", { name: /^World backups kept/ }), again.getByRole("button", { name: "Copy: Data folder" })];
  for (const control of inside) {
    await again.keyboard.press("Tab");
    expect(await control.evaluate((element) => element === document.activeElement)).toBe(true);
  }
  expect(await again.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth)).toBe(0);

  // In a high contrast mode the switch has a knob on a ground of another colour in both its states, and
  // the screen that is open stands out in the sidebar.
  await again.emulateMedia({ forcedColors: "active" });
  const ground = (selector: string) => again.locator(selector).evaluate((element) => getComputedStyle(element).backgroundColor);
  const grounds = [];
  for (const isOn of [true, false]) {
    expect(await again.getByRole("switch").getAttribute("aria-checked")).toBe(String(isOn));
    const [track, knob] = [await ground(".switch > span"), await ground(".switch > span > span")];
    expect(knob).not.toBe(track);
    grounds.push(track);
    await again.getByRole("switch").click();
    // Below the file is damaged by hand, and a save that comes later would repair it.
    await expect.poll(saved).toMatchObject({ searchWorldNames: !isOn });
  }
  expect(grounds[0]).not.toBe(grounds[1]);
  expect(await again.locator(".switch > span").evaluate((element) => getComputedStyle(element).outlineStyle)).toBe("solid");
  // Settings is open, and stands out from the ground that it is on.
  const open = again.locator(".sidebar-screen[aria-current=page]");
  expect(await open.innerText()).toBe("Settings");
  expect(await open.evaluate((item) => getComputedStyle(item).backgroundColor)).not.toBe(await ground("body"));
  await again.emulateMedia({ forcedColors: "none" });

  // A damaged file is said, and is put aside when a setting is changed.
  await writeFile(file, "{");
  await again.getByRole("link", { name: "Servers" }).click();
  await again.getByRole("link", { name: "Settings" }).click();
  await again.getByText("The file launcher.json is damaged. The usual settings are used for now.").waitFor();
  expect(await choice(again).innerText()).toBe("Keep MC Launcher open");
  await choose(choice(again), "Close MC Launcher");
  await expect.poll(saved).toMatchObject({ schema: 2, whenGameStarts: "close" });
  await expect.poll(() => again.getByRole("alert").first().innerText()).toBe("");
  expect(await readFile(`${file}.damaged`, "utf8")).toBe("{");
  await second.finish();
});
