import { expect, inject, test } from "vitest";
import { startApp } from "./app";

test("the window stays on the page of the launcher and behaves like an app", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  const address = page.url();

  // Nobody listens on this port. The window refuses the address before it is asked for.
  await page.evaluate(() => {
    window.location.href = "http://127.0.0.1:9/";
  });
  const opened = await page.evaluate(() => window.open("http://127.0.0.1:9/") !== null);
  await new Promise((done) => setTimeout(done, 1_000));

  expect(opened).toBe(false);
  expect(page.context().pages()).toHaveLength(1);
  expect(page.url()).toBe(address);
  expect(await page.getByRole("heading", { level: 1 }).innerText()).toBe("Instances");

  // The menu of the browser does not open.
  const menu = await page.evaluate(() =>
    document.querySelector("h1")!.dispatchEvent(
      new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
    ),
  );
  expect(menu).toBe(false);

  // The fonts come out of the executable, and the policy of the page lets them in.
  const missing = await page.evaluate(async () => {
    const fonts = ['14px "Inter Variable"', '12px "JetBrains Mono Variable"', '36px "Jersey 20"'];
    const loaded = await Promise.all(fonts.map((font) => document.fonts.load(font, "Aa1")));
    return fonts.filter((_, at) => loaded[at]!.length === 0);
  });
  expect(missing).toEqual([]);

  await app.finish();
});
