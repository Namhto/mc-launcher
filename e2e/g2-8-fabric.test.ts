import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { beginSignInWithCode, standIn } from "./microsoft";
import { LOADER, mojang } from "./mojang";
import { filledActions, frameProblems, TECHNICAL, WIDTHS } from "./screen-rules";

const ID = `fabric-loader-${LOADER}-1.1`;

test.skipIf(!inject("testBuild"))("G2-8 An instance with Fabric is made with one choice, and starts with it", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  await page.setViewportSize({ width: 960, height: 600 });
  await page.getByRole("link", { name: /^Account/ }).click();
  await beginSignInWithCode(page, microsoft);

  // The first start leads there, and mods are chosen already.
  await main.getByRole("link", { name: /^Play with mods/ }).click();
  const modded = page.getByRole("radio", { name: "Modded" });
  const name = page.getByRole("textbox", { name: "Name", exact: true });
  await expect.poll(() => name.inputValue()).toBe("Fabric 1.1");
  expect(await modded.isChecked()).toBe(true);
  await page.getByText("Will download Minecraft 1.1, Fabric and the Java it needs.").waitFor();
  expect(await filledActions(page)).toEqual(["Create instance"]);
  expect(await page.locator("body").innerText()).not.toMatch(TECHNICAL);
  expect(await frameProblems(page, { width: WIDTHS.form })).toEqual([]);

  // A version without Fabric can be Vanilla only.
  await page.getByRole("radio", { name: "Another version" }).click();
  await page.getByRole("radiogroup", { name: "Versions" }).getByRole("radio", { name: /^1\.0/ }).click();
  await page.getByText("Fabric does not support 1.0.").waitFor();
  expect(await modded.isDisabled()).toBe(true);
  expect(await name.inputValue()).toBe("Vanilla 1.0");
  await page.getByRole("radio", { name: "Latest release" }).click();
  await expect.poll(() => name.inputValue()).toBe("Fabric 1.1");
  await main.getByRole("button", { name: "Create instance" }).click();

  // Its mods are the next thing, and nobody has to choose any.
  await main.getByRole("heading", { level: 1, name: /^Add mods/ }).waitFor();
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Instances" }).click();

  // The game comes with the loader, which is a version of its own.
  const card = main.getByRole("listitem").filter({ hasText: "Fabric 1.1" });
  const play = card.getByRole("button", { name: "Play Fabric 1.1" });
  await play.waitFor({ timeout: 20_000 });
  const instance = path.join(dataFolder, "instances", "fabric-1-1");
  expect(JSON.parse(await readFile(path.join(instance, "instance.json"), "utf8"))).toMatchObject({
    name: "Fabric 1.1",
    game: { version: "1.1", type: "release" },
    loader: { kind: "fabric", version: LOADER },
  });
  const versions = path.join(dataFolder, "shared", "versions");
  expect((await readdir(versions)).sort()).toEqual(["1.1", ID]);
  expect(JSON.parse(await readFile(path.join(versions, ID, `${ID}.json`), "utf8"))).toMatchObject({ inheritsFrom: "1.1" });
  const jar = `net/fabricmc/fabric-loader/${LOADER}/fabric-loader-${LOADER}.jar`;
  expect(await readFile(path.join(dataFolder, "shared", "libraries", jar), "utf8")).toBe("the loader");

  // It starts with Fabric's class, and without Fabric's servers.
  server.away("/fabric/", "/maven/");
  await mkdir(path.join(instance, ".minecraft"), { recursive: true });
  await writeFile(path.join(instance, ".minecraft", "stand-in-java.txt"), "wait\n");
  await play.click();
  await card.getByRole("button", { name: "Logs: Fabric 1.1" }).click({ timeout: 20_000 });
  const command = await page.getByRole("region", { name: "Launch command" }).innerText();
  expect(command).toContain("net.fabricmc.loader.impl.launch.knot.KnotClient");
  expect(command).toContain(`--version ${ID}`);
  await page.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("button", { name: "Play Fabric 1.1" }).waitFor();
  await app.finish();
});
