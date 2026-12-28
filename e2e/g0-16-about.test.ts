import { readFile } from "node:fs/promises";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

const HOME = "https://github.com/Namhto/mc-launcher";

test.skipIf(!inject("testBuild"))("G0-16 About, the last of the settings, leads to the pages of the launcher in the browser", async () => {
  const app = await startApp(inject("executable"));
  const { page } = app;
  await page.getByRole("link", { name: "Settings" }).click();
  const about = page.getByRole("region", { name: "About" });
  await about.getByText(/^\d+\.\d+\.\d+$/).waitFor();
  expect((await page.getByRole("main").getByRole("heading", { level: 2 }).allInnerTexts()).at(-1)).toBe("About");
  await about.getByText("Not released yet").waitFor();

  const opened = async () => (await readFile(app.browserFile, "utf8").catch(() => "")).trim().split("\n");
  const pages = { [HOME.slice(8)]: HOME, "Report an issue": `${HOME}/issues`, "Read more about privacy": `${HOME}#sign-in-game-files-and-privacy` };
  const asked: string[] = [];
  for (const [name, address] of Object.entries(pages)) {
    // With the keyboard, as a link is used.
    await about.getByRole("link", { name }).focus();
    await page.keyboard.press("Enter");
    asked.push(address);
    await expect.poll(opened).toEqual(asked);
  }
  // The window has stayed where it was.
  expect(new URL(page.url()).hash).toBe("#/settings");

  await app.finish();
});
