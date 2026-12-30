import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { nameBeside, WINDOWS } from "./screen-rules";

test("G0-18 The player collapses the sidebar, and it stays so", async () => {
  const first = await startApp(inject("executable"));
  const { page, dataFolder } = first;
  const sidebar = page.getByRole("navigation", { name: "Main" });
  const width = async () => (await sidebar.boundingBox())!.width;
  const saved = async () => (JSON.parse(await readFile(path.join(dataFolder, "launcher.json"), "utf8").catch(() => "null")) as { collapsedSidebar?: boolean } | null)?.collapsedSidebar;

  // It is open at the first start, in the smallest window too.
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    expect(await width()).toBe(216);
  }

  // With the keyboard, which stays on the button.
  const collapse = sidebar.getByRole("button", { name: "Collapse sidebar", expanded: true });
  const expand = sidebar.getByRole("button", { name: "Expand sidebar", expanded: false });
  await collapse.focus();
  await page.keyboard.press("Enter");
  await expand.waitFor();
  expect(await width()).toBe(68);
  expect(await expand.evaluate((button) => button === document.activeElement)).toBe(true);
  expect(await nameBeside(page)).toBe("Expand sidebar");
  await expect.poll(saved).toBe(true);

  // The name of each item stands beside it at once, and a press opens its screen.
  for (const name of ["Presets", "Modpacks", "Servers", "Screenshots", "Settings", "Instances"]) {
    const item = sidebar.getByRole("link", { name, exact: true });
    await item.hover();
    expect(await nameBeside(page)).toBe(name);
    await item.click();
    await expect.poll(() => page.getByRole("heading", { level: 1 }).innerText()).toBe(name);
  }
  await sidebar.getByRole("link", { name: "Account Not signed in" }).hover();
  expect(await nameBeside(page)).toBe("Account Not signed in");
  await first.finish();

  // After a restart it is as it was left, in every window.
  const second = await startApp(inject("executable"), dataFolder);
  const again = second.page.getByRole("navigation", { name: "Main" });
  for (const window of WINDOWS) {
    await second.page.setViewportSize(window);
    expect((await again.boundingBox())!.width).toBe(68);
  }
  await again.getByRole("button", { name: "Expand sidebar" }).click();
  await expect.poll(async () => (await again.boundingBox())!.width).toBe(216);
  await expect.poll(saved).toBe(false);
  await second.finish();

  // The file of a newer launcher stays as it is, and beside the arrow is why it did not help to press it.
  const newer = JSON.stringify({ schema: 99 });
  await writeFile(path.join(dataFolder, "launcher.json"), newer);
  const third = await startApp(inject("executable"), dataFolder);
  await third.page.setViewportSize(WINDOWS[0]!);
  await third.page.getByRole("button", { name: "Collapse sidebar" }).click();
  const beside = third.page.locator(".sidebar-arrow > .sidebar-label");
  await beside.getByText("your change was not saved").waitFor();
  expect(await beside.innerText()).toMatch(/^Collapse sidebar\s+The file launcher\.json comes from a newer version of MC Launcher\./);
  expect(await beside.evaluate((label) => getComputedStyle(label).opacity)).toBe("1");
  const { x, y, width: wide, height: high } = (await beside.boundingBox())!;
  expect([x > 216, y > 0, x + wide < 960, y + high < 600]).toEqual([true, true, true, true]);
  expect((await third.page.getByRole("navigation", { name: "Main" }).boundingBox())!.width).toBe(216);
  expect(await readFile(path.join(dataFolder, "launcher.json"), "utf8")).toBe(newer);
  await third.finish();
});
