import { expect, inject, test } from "vitest";
import { startApp } from "./app";

test("G0-7 A second start shows the first window", async () => {
  const app = await startApp(inject("executable"));
  app.minimize();
  await expect.poll(() => app.isMinimized()).toBe(true);

  expect(await app.startAgain()).toBe(0);

  expect(await app.isMinimized()).toBe(false);
  await app.finish();
});
