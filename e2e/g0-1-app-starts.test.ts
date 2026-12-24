import { afterEach, expect, inject, test } from "vitest";
import { type App, startApp } from "./app";

let app: App | undefined;
afterEach(() => app?.dispose());

test("G0-1 The app starts", async () => {
  app = await startApp(inject("executable"));

  expect(await app.windowTitle()).toBe("MC Launcher");
  expect(app.problems).toEqual([]);
  await app.page.getByRole("main", { name: "MC Launcher" }).waitFor({ state: "attached" });

  expect(await app.close()).toBe(0);
});
