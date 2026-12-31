import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { beginSignInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions, TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-20 The settings of one instance leave the others alone", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances");
  const main = page.getByRole("main");
  const file = (id: string) => path.join(folder, id, "instance.json");
  const kept = async (id: string) => JSON.parse(await readFile(file(id), "utf8")) as Record<string, unknown>;
  const survival = { schema: 1, name: "Survival", game: { version: "1.1", type: "release" }, pack: null };
  for (const [id, content] of [
    ["survival", survival],
    ["pvp", { ...survival, name: "PvP" }],
  ] as const) {
    await mkdir(path.join(folder, id, ".minecraft"), { recursive: true });
    await writeFile(file(id), JSON.stringify(content));
  }
  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Survival" }).click();

  // The memory, the name and the window come first, and the rest is closed.
  const name = main.getByRole("textbox", { name: "Name" });
  const size = main.getByRole("combobox", { name: "Game window" });
  await expect.poll(() => size.innerText(), { timeout: 10_000 }).toBe("As usual: Maximised");
  const check = main.getByRole("button", { name: /^Check game files/ });
  expect(await check.isVisible()).toBe(false);
  // Nobody is signed in, so Play cannot be pressed.
  expect(await filledActions(page)).toEqual(["Sign in"]);
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  // In a high contrast mode the tab has a line below it that can be seen, while it is the open one alone.
  await page.emulateMedia({ forcedColors: "active" });
  const tab = main.getByRole("navigation").getByRole("link", { name: "Settings" });
  const hasLine = () =>
    tab.evaluate((tab) => getComputedStyle(tab).borderBottomColor !== getComputedStyle(document.body).backgroundColor);
  expect(await hasLine()).toBe(true);
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Logs" }).click();
  await main.getByRole("navigation").getByRole("link", { name: "Logs" }).waitFor();
  expect(await hasLine()).toBe(false);
  await tab.click();
  await page.emulateMedia({ forcedColors: "none" });
  await expect.poll(() => size.innerText()).toBe("As usual: Maximised");

  // It can be renamed from its menu as well.
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await page.getByRole("dialog", { name: "Rename Survival" }).getByRole("textbox", { name: "Name" }).fill("Old survival");
  await page.getByRole("dialog").getByRole("button", { name: "Rename" }).click();
  await main.getByRole("heading", { name: "Old survival" }).waitFor();
  await name.fill("Long-term survival");
  await name.press("Enter");
  await main.getByRole("heading", { name: "Long-term survival" }).waitFor();
  await choose(size, "Full screen");
  await expect.poll(() => kept("survival")).toEqual({ ...survival, name: "Long-term survival", window: "fullScreen" });
  expect(await kept("pvp")).toEqual({ ...survival, name: "PvP" });
  expect((await readdir(folder)).sort()).toEqual(["pvp", "survival"]);
  // A name has to be there, and the old one stays.
  await name.fill("");
  await name.press("Tab");
  await main.getByText("Give the instance a name.").waitFor();
  expect(await name.inputValue()).toBe("Long-term survival");
  await choose(size, "As usual: Maximised");
  await expect.poll(() => kept("survival")).toEqual({ ...survival, name: "Long-term survival" });

  // The check brings what is missing, here all of it, and then finds nothing to do.
  await main.getByText("More options").click();
  const news = check.locator("xpath=following-sibling::p[1]");
  // A screen reader knows the line before there is something in it.
  expect(await news.count()).toBe(1);
  await check.click();
  await expect.poll(() => news.innerText(), { timeout: 20_000 }).toMatch(/^Downloaded again: game files \(2\), /);
  await rm(path.join(dataFolder, "shared", "versions", "1.1", "1.1.jar"));
  await check.click();
  await expect.poll(() => news.innerText(), { timeout: 20_000 }).toBe("Downloaded again: game files (1)");
  await check.click();
  await expect.poll(() => news.innerText(), { timeout: 20_000 }).toBe("Every file is as it should be");
  const layout = await page.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    small: [...document.querySelectorAll("a, button, summary, input, select")]
      .map((control) => control.getBoundingClientRect())
      .filter(({ width, height, right }) => width < 44 || height < 44 || right > innerWidth).length,
  }));
  expect(layout).toEqual({ sideways: 0, small: 0 });

  // The card has the new name. A refusal that comes when the player has gone on is not said about another one.
  await name.fill("");
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("heading", { name: "Long-term survival" }).waitFor();
  await main.getByRole("link", { name: "Manage PvP" }).click();
  await main.getByRole("heading", { name: "PvP" }).waitFor();
  await size.waitFor();
  expect(await main.getByText("Give the instance a name.").count()).toBe(0);

  // Who signs in from a tab of an instance is back at it by themselves.
  await main.getByRole("link", { name: /^Resource packs/ }).click();
  await main.getByRole("link", { name: "Sign in" }).click();
  await beginSignInWithCode(page, microsoft);
  await main.getByRole("heading", { name: "PvP" }).waitFor({ timeout: 20_000 });
  expect(await main.getByRole("link", { name: /^Resource packs/ }).getAttribute("aria-current")).toBe("page");
  await app.finish();
});
