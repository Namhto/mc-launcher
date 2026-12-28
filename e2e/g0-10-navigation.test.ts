import type { Page } from "playwright-core";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { filledActions, TECHNICAL } from "./screen-rules";

/** Each item of the sidebar and the title of its screen, from the top to the bottom. */
const SCREENS = [
  ["Instances", "Instances"],
  ["Presets", "Presets"],
  ["Modpacks", "Modpacks"],
  ["Servers", "Servers"],
  ["Screenshots", "Screenshots"],
  ["Settings", "Settings"],
] as const;

/** The last item. While nobody is signed in it leads to the sign-in, which has the window alone. */
const ACCOUNT = "Account Not signed in";
const SIGN_IN = "Sign in to play";

const link = (page: Page, name: string) =>
  page.getByRole("navigation", { name: "Main" }).getByRole("link", { name, exact: true });
const title = (page: Page) => page.getByRole("heading", { level: 1 });

/** What has the keyboard, and whether the ring around it can be seen. */
const keyboard = (page: Page) =>
  page.evaluate(() => {
    const element = document.activeElement!;
    const { outlineStyle, outlineWidth } = getComputedStyle(element);
    const { top, bottom, left, right } = element.getBoundingClientRect();
    return {
      name: (element as HTMLElement).innerText.replace(/\s+/g, " "),
      ring: outlineStyle === "solid" && parseFloat(outlineWidth) >= 2,
      inWindow: top >= 0 && left >= 0 && bottom <= innerHeight && right <= innerWidth,
    };
  });

test("G0-10 The player moves between the screens", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;

  // With the mouse, in the size the window opens with.
  for (const [name, heading] of [...SCREENS.slice(1), SCREENS[0]]) {
    await link(page, name).click();
    await expect.poll(() => title(page).innerText()).toBe(heading);
    expect(await link(page, name).getAttribute("aria-current")).toBe("page");
    expect(await page.locator("[aria-current]").count()).toBe(1);
    // One main action at most, and nothing technical.
    expect((await filledActions(page)).length).toBeLessThanOrEqual(1);
    expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  }

  await link(page, ACCOUNT).click();
  await expect.poll(() => title(page).innerText()).toBe(SIGN_IN);
  expect(await page.getByRole("navigation").count()).toBe(0);
  expect(await filledActions(page)).toEqual(["Sign in with Microsoft"]);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  await page.getByRole("link", { name: "Not now" }).click();
  await expect.poll(() => title(page).innerText()).toBe("Instances");

  // The smallest window: nothing is cut off at the side, and every target is large enough. Settings is
  // longer and scrolls, and every other screen has all of its controls in view.
  await page.setViewportSize({ width: 960, height: 600 });
  for (const [name, heading] of [...SCREENS, [ACCOUNT, "Sign in to play"]] as const) {
    await link(page, name).click();
    await expect.poll(() => title(page).innerText()).toBe(heading);
    const layout = await page.evaluate((lowest) => ({
      sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
      small: [...document.querySelectorAll("a, button, input, select")]
        .map((control) => control.getBoundingClientRect())
        .filter(({ width, height, right, bottom }) => width < 44 || height < 44 || right > innerWidth || bottom > lowest)
        .length,
    }), name === "Settings" ? Infinity : 600);
    expect(layout).toEqual({ sideways: 0, small: 0 });
  }

  await page.getByRole("link", { name: "Not now" }).click();

  // With the keyboard: Tab reaches every item, each shows where the keyboard is, and Enter opens it.
  await link(page, "Instances").click();
  await page.reload();
  for (const [name, heading] of SCREENS) {
    await link(page, "Instances").focus();
    for (let at = 0; at < SCREENS.findIndex(([other]) => other === name); at++) {
      await page.keyboard.press("Tab");
    }
    expect(await keyboard(page)).toEqual({ name, ring: true, inWindow: true });
    await page.keyboard.press("Enter");
    await expect.poll(() => title(page).innerText()).toBe(heading);
    // The title of the new screen has the keyboard, so Tab goes on in the screen. Instances was open
    // already.
    if (name === "Instances") continue;
    expect(await keyboard(page)).toEqual({ name: heading, ring: true, inWindow: true });
  }
  await link(page, "Settings").focus();
  await page.keyboard.press("Tab");
  expect(await keyboard(page)).toEqual({ name: ACCOUNT, ring: true, inWindow: true });
  await page.keyboard.press("Enter");
  await expect.poll(() => title(page).innerText()).toBe(SIGN_IN);
  expect(await keyboard(page)).toEqual({ name: SIGN_IN, ring: true, inWindow: true });

  await app.finish();
});
