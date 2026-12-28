import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { WIDTHS } from "./screen-rules";

test("G0-17 A surprise in the empty part of Settings, in a wide window only", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  const egg = page.locator(".egg");
  const item = (name: string) => page.getByRole("navigation", { name: "Main" }).getByRole("link", { name, exact: true });
  const drawing = () => egg.locator("svg").innerHTML();
  const open = async () => {
    await item("Settings").click();
    await page.getByRole("heading", { level: 1, name: "Settings" }).waitFor();
  };

  await page.setViewportSize({ width: 1687, height: 900 });
  await open();
  expect(await egg.isVisible()).toBe(false);
  const picture = await drawing();

  for (const [width, size] of [
    [1688, 520],
    [1920, 520],
    [2560, 728],
  ] as const) {
    await page.setViewportSize({ width, height: 900 });
    expect(await egg.isVisible()).toBe(true);
    // Day and night are not drawn on top of each other.
    expect(await egg.locator("g").evaluateAll((all) => all.filter((layer) => getComputedStyle(layer).display !== "none").map((layer) => layer.getAttribute("class")))).toEqual(["egg-always", "egg-dark"]);
    await egg.getByText("You don't need all this space").waitFor();
    const { free, ...place } = await page.evaluate((column) => {
      const box = document.querySelector(".egg svg")!.getBoundingClientRect();
      const words = document.querySelector(".egg p")!.getBoundingClientRect();
      const free = document.querySelector("main > *")!.getBoundingClientRect().left + column;
      const root = document.documentElement;
      const isTheEgg = () => document.elementFromPoint(box.left + box.width / 2, innerHeight - 5)!.closest(".egg") !== null;
      const pressed = isTheEgg();
      const egg = document.querySelector<HTMLElement>(".egg")!;
      egg.style.pointerEvents = "auto";
      const isOnTop = isTheEgg();
      egg.style.pointerEvents = "";
      return {
        free,
        size: box.width,
        below: innerHeight - box.bottom,
        isBeside: Math.min(box.left, words.left) >= free && Math.max(box.right, words.right) <= document.body.offsetWidth,
        // It is in the middle of what is free.
        aside: Math.abs((box.left + box.right) / 2 - (free + document.body.offsetWidth) / 2) <= 1,
        sideways: root.scrollWidth - document.body.offsetWidth,
        // The strip of the notice does not cover its lower end, and a press goes through it.
        isOnTop,
        pressed,
      };
    }, WIDTHS.form);
    expect(free).toBe(968);
    expect(place).toEqual({ size, below: 0, isBeside: true, aside: true, sideways: 0, isOnTop: true, pressed: false });
  }

  // The same one comes back after the window was narrow, and does not go with the screen as it scrolls.
  await page.setViewportSize({ width: 1280, height: 400 });
  expect(await egg.isVisible()).toBe(false);
  await page.setViewportSize({ width: 1920, height: 400 });
  expect(await drawing()).toBe(picture);
  const top = () => egg.locator("svg").evaluate((svg) => svg.getBoundingClientRect().top);
  const before = await top();
  expect(
    await page.evaluate(() => {
      document.documentElement.scrollTop = 9999;
      return document.documentElement.scrollTop;
    }),
  ).toBeGreaterThan(0);
  expect(await top()).toBe(before);

  // Another one comes with the next visit, and no other screen has one.
  await item("Presets").click();
  await egg.waitFor({ state: "detached" });
  await open();
  expect(await drawing()).not.toBe(picture);
  await app.finish();
});
