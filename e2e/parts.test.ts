import path from "node:path";
import type { Page } from "playwright-core";
import { build, type Rolldown } from "vite";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { filledActions, TECHNICAL } from "./screen-rules";

// The shared parts of src/parts, in the web view that players have. The place of a menu, what lies
// over what and the way of the keyboard are the browser's work, which no unit test sees.

/** Puts the made-up screen of parts/sample.tsx into the running app. */
async function showSample(page: Page) {
  const { output } = (await build({
    root: import.meta.dirname,
    configFile: false,
    // Vitest sets NODE_ENV to "test", for which Vite would take the React of development.
    oxc: { jsx: { runtime: "automatic", development: false } },
    logLevel: "error",
    define: { "process.env.NODE_ENV": '"production"' },
    build: {
      write: false,
      cssCodeSplit: false,
      lib: { entry: path.join(import.meta.dirname, "parts/sample.tsx"), name: "sample", formats: ["iife"], cssFileName: "sample" },
    },
  }).then((result) => (Array.isArray(result) ? result[0] : result))) as Rolldown.RolldownOutput;
  const code = output.find((file) => file.type === "chunk")!.code;
  const css = output.filter((file) => file.type === "asset").map((file) => String(file.source)).join("\n");
  await page.evaluate((css) => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    document.adoptedStyleSheets = [sheet];
  }, css);
  await page.evaluate(code);
  await page.locator("#sample").waitFor();
}

const menu = (page: Page) => page.getByRole("menu");
const tab = (page: Page) => page.locator("#tabs button").first();
const keyboard = (page: Page) => page.evaluate(() => (document.activeElement as HTMLElement).innerText);

/** Where a menu is, and whether each of its entries can be seen and pressed. */
const layout = (page: Page, button: string) =>
  page.evaluate((button) => {
    const menu = document.querySelector("[role=menu]")!;
    const box = menu.getBoundingClientRect();
    const from = document.querySelector(button)!.getBoundingClientRect();
    const entries = [...menu.querySelectorAll("button")];
    return {
      inWindow: box.top >= 0 && box.left >= 0 && box.bottom <= innerHeight && box.right <= innerWidth,
      side: box.top >= from.bottom ? "below" : box.bottom <= from.top ? "above" : "over",
      alignedRight: Math.abs(box.right - from.right) < 1,
      alignedLeft: Math.abs(box.left - from.left) < 1,
      covered: entries.filter((entry) => {
        const { left, top, width, height } = entry.getBoundingClientRect();
        return !entry.contains(document.elementFromPoint(left + width / 2, top + height / 2));
      }).length,
      small: entries.filter((entry) => entry.getBoundingClientRect().height < 44).length,
    };
  }, button);

test("a More menu opens under its button, over everything, and stays inside the window", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  await showSample(page);
  const good = { inWindow: true, covered: 0, small: 0 };

  await tab(page).click();
  expect(await layout(page, "#tabs button")).toMatchObject({ ...good, side: "below", alignedRight: true });
  // The smallest window, and one row at its lower edge.
  await page.setViewportSize({ width: 960, height: 600 });
  expect(await layout(page, "#tabs button")).toMatchObject({ ...good, side: "below", alignedRight: true });
  await page.keyboard.press("Escape");

  await page.evaluate(() => {
    document.querySelector<HTMLElement>("#sample")!.style.paddingTop = "330px";
  });
  await page.getByRole("button", { name: "More for Iris" }).scrollIntoViewIfNeeded();
  await page.getByRole("button", { name: "More for Iris" }).click();
  expect(await layout(page, "[aria-label='More for Iris']")).toMatchObject({ ...good, side: "above", alignedRight: true });
  await page.keyboard.press("Escape");

  // At the left of the window there is no room to the left of a button.
  await page.evaluate(() => {
    const tools = document.querySelector<HTMLElement>("#tools")!;
    Object.assign(tools.style, { position: "fixed", left: "0", top: "0", zIndex: "9" });
    document.querySelector("nav")!.style.visibility = "hidden";
  });
  await page.locator("#tools button").first().click();
  expect(await layout(page, "#tools button")).toMatchObject({ ...good, side: "below", alignedLeft: true });
  await page.keyboard.press("Escape");
  // In the middle of the height a long menu fits neither above nor below. Nor does it on a page that
  // is higher than the window, before it is scrolled and after.
  for (const { below, scrolled } of [
    { below: 0, scrolled: 0 },
    { below: 900, scrolled: 0 },
    { below: 900, scrolled: 60 },
  ]) {
    await page.evaluate(
      ({ below, scrolled }) => {
        const { style } = document.querySelector<HTMLElement>("#sample")!;
        style.paddingTop = `${230 + scrolled}px`;
        style.paddingBottom = `${below}px`;
        document.documentElement.scrollTop = scrolled;
      },
      { below, scrolled },
    );
    await tab(page).focus();
    await page.keyboard.press("Enter");
    expect(await layout(page, "#tabs button")).toMatchObject({ ...good, alignedRight: true });
    await page.keyboard.press("Escape");
  }

  await app.finish();
});

test("long names stay inside a menu and a section, whatever stands around them", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  await showSample(page);
  await page.setViewportSize({ width: 960, height: 600 });
  await tab(page).click();

  const facts = await page.evaluate(() => {
    document.querySelector<HTMLElement>("#tabs")!.style.font = "600 18px/2 serif";
    const long = "x".repeat(200);
    document.querySelector(".fold-hint")!.textContent = long;
    const menu = document.querySelector("[role=menu]")!;
    const entry = menu.querySelector("button")!;
    entry.textContent = long;
    const { fontSize, fontWeight, lineHeight } = getComputedStyle(entry);
    return {
      type: [fontSize, fontWeight, lineHeight],
      width: menu.getBoundingClientRect().width,
      sideways: [menu.scrollWidth - menu.clientWidth, document.documentElement.scrollWidth - document.body.offsetWidth],
    };
  });

  expect(facts).toEqual({ type: ["14px", "400", "20.3px"], width: 400, sideways: [0, 0] });
  await app.finish();
});

test("the parts work with the mouse and with the keyboard alone", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  await showSample(page);
  const chosen = () => page.evaluate(() => (window as unknown as { chosen: string[] }).chosen);

  // A second press on the button closes the menu.
  await tab(page).click();
  expect(await menu(page).count()).toBe(1);
  await tab(page).click();
  expect(await menu(page).count()).toBe(0);
  // One menu at a time, and a press elsewhere closes it.
  await page.getByRole("button", { name: "More for Iris" }).click();
  await page.getByRole("button", { name: "More for Sodium" }).click();
  expect(await menu(page).count()).toBe(1);
  await page.getByRole("menuitem", { name: "Remove Sodium" }).click();
  expect(await chosen()).toEqual(["Remove Sodium"]);
  await tab(page).click();
  await page.getByText("Sodium", { exact: true }).click();
  expect(await menu(page).count()).toBe(0);

  // The keyboard: Enter opens at the first entry, Tab goes on behind the button.
  await tab(page).focus();
  await page.keyboard.press("Enter");
  expect(await keyboard(page)).toBe("History");
  await page.keyboard.press("ArrowUp");
  expect(await keyboard(page)).toBe("Delete");
  await page.keyboard.press("Tab");
  expect(await menu(page).count()).toBe(0);
  expect(await page.evaluate(() => document.activeElement!.closest("#tools") !== null)).toBe(true);
  await page.keyboard.press("Shift+Tab");
  expect(await tab(page).evaluate((button) => button === document.activeElement)).toBe(true);
  // Enter held down opens the menu and chooses nothing.
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter");
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");
  expect(await keyboard(page)).toBe("History");
  expect(await chosen()).toEqual(["Remove Sodium"]);
  await page.keyboard.press("Escape");

  // The details switch, with the space bar.
  expect(await page.getByRole("columnheader", { name: "Version" }).count()).toBe(0);
  await page.locator("#tools button").first().focus();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Space");
  await page.getByRole("columnheader", { name: "Version" }).waitFor();
  await page.locator("#tools button").first().click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions", checked: true }).waitFor();
  await page.keyboard.press("Escape");

  // The section: closed, with its line and its tag. The keyboard passes by what is inside.
  const summary = page.locator("summary");
  const inside = page.getByRole("button", { name: "Loader version" });
  expect(await summary.innerText()).toMatch(/^More options\s+Fabric Loader .* 4 GB memory\s+Changed$/);
  expect((await summary.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  expect(await inside.isVisible()).toBe(false);
  // The look that G0-10 takes at every screen: Play on two cards is one action. Once the section is
  // open, it sees the second action and the technical value in there.
  expect(await filledActions(page)).toEqual(["Play"]);
  const shown = () => page.locator("body").innerText();
  expect(await shown()).not.toMatch(TECHNICAL);
  const expanded = async () => {
    const debug = await page.context().newCDPSession(page);
    const { nodes } = await debug.send("Accessibility.getFullAXTree");
    const node = nodes.find((node) => String(node.name?.value).startsWith("More options"));
    return node?.properties?.find((property) => property.name === "expanded")?.value.value as unknown;
  };
  expect(await expanded()).toBe(false);
  await summary.focus();
  await page.keyboard.press("Enter");
  expect(await inside.isVisible()).toBe(true);
  expect(await shown()).toMatch(TECHNICAL);
  expect(await filledActions(page)).toEqual(["Loader version", "Play"]);
  expect(await expanded()).toBe(true);
  await page.keyboard.press("Tab");
  expect(await keyboard(page)).toBe("Loader version");

  // A technical value is in there, and can be copied. The clipboard is the one of the user who works
  // on this computer meanwhile, so nothing is written to it.
  await page.evaluate(() => {
    navigator.clipboard.writeText = (text) => {
      (window as unknown as { chosen: string[] }).chosen.push(text);
      return Promise.resolve();
    };
  });
  const copy = page.getByRole("button", { name: "Copy: Folder" });
  const place = await copy.boundingBox();
  await copy.click();
  await page.getByText("Copied. You can paste it now.").waitFor();
  expect((await chosen()).at(-1)).toMatch(/^C:\\Users\\.*\\fabric-performance$/);
  // The button stays under the pointer.
  expect(await copy.boundingBox()).toEqual(place);
  expect((await page.locator(".detail-row").boundingBox())!.height).toBe(44);

  await app.finish();
});
