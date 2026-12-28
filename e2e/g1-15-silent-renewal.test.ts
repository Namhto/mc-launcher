import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { hasCredential, startApp } from "./app";
import { files, PLAYER_ID, renewed, restOfTheWay, signInWithCode, standIn, xboxLive } from "./microsoft";
import { TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-15 The session is renewed without a question, or the player is told", async () => {
  const microsoft = await standIn();
  const services = { MC_LAUNCHER_TEST_SERVICES: microsoft.address };
  const first = await startApp(inject("executable"), undefined, services);
  const { dataFolder } = first;
  await first.page.getByRole("link", { name: "Account Not signed in" }).click();
  await signInWithCode(first.page, microsoft);
  await first.finish();
  const player = { name: "PixelMarten Microsoft account" };

  // At the start: Microsoft gets the kept token, and the player notices nothing.
  const asked = microsoft.paths.length;
  microsoft.answers.push(renewed, ...restOfTheWay);
  const second = await startApp(inject("executable"), dataFolder, services);
  await second.page.getByRole("link", player).waitFor();
  await expect.poll(() => microsoft.answers.length).toBe(0);
  expect(microsoft.paths[asked]).toBe("/token");
  expect(microsoft.forms[asked]!.get("grant_type")).toBe("refresh_token");
  expect(microsoft.forms[asked]!.get("refresh_token")).toBe("marked-refresh");
  await second.page.getByRole("link", { name: "Settings" }).click();
  await second.page.getByText("Signed in as PixelMarten. When you sign out").waitFor();
  await second.finish();
  const everything = await Promise.all((await files(dataFolder)).map((file) => readFile(file, "utf8").catch(() => "")));
  expect(everything.join("\n")).not.toContain("marked");

  // Without a network the player is signed in all the same, and reads what that means.
  const nobody = { MC_LAUNCHER_TEST_SERVICES: "http://127.0.0.1:9" };
  const third = await startApp(inject("executable"), dataFolder, nobody);
  await third.page.setViewportSize({ width: 960, height: 600 });
  await third.page.getByRole("link", player).waitFor();
  await third.page.getByRole("link", { name: "Settings" }).click();
  await third.page.getByText("Your session was not renewed. You can still play in single-player").waitFor();
  expect(await third.page.locator("main").innerText()).not.toMatch(TECHNICAL);
  const layout = await third.page.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    outside: [...document.querySelectorAll("a, button, select, summary")].filter(
      (control) => control.getBoundingClientRect().bottom > innerHeight,
    ).length,
  }));
  expect(layout).toEqual({ sideways: 0, outside: 0 });
  await third.finish();

  // Something about the account that only the player can put right. Nothing tells them to sign out.
  microsoft.answers.push(renewed, xboxLive, [401, { Identity: "0", XErr: 2148916238, Message: "marked" }]);
  const child = await startApp(inject("executable"), dataFolder, services);
  await child.page.getByRole("link", { name: "PixelMarten Account problem" }).waitFor();
  await child.page.getByRole("link", { name: "Settings" }).click();
  await child.page.getByRole("alert").getByText("This account belongs to a child").waitFor();
  expect(await child.page.locator("main").innerText()).not.toMatch(/sign in (here )?again/i);
  await child.page.getByText("You do not have to sign out").waitFor();
  await child.finish();

  // Microsoft wants to see the player again. The instances stay as they are.
  const world = path.join(dataFolder, "instances", "one", ".minecraft", "saves", "World");
  await mkdir(world, { recursive: true });
  await writeFile(path.join(world, "level.dat"), "a world");
  expect(await hasCredential(third, PLAYER_ID)).toBe(true);
  microsoft.answers.push([400, { error: "invalid_grant", error_description: "marked" }]);
  const fourth = await startApp(inject("executable"), dataFolder, services);
  await fourth.page.getByRole("link", { name: "Account Sign in again" }).click();
  await fourth.page.getByText("Microsoft wants to see you again").waitFor();
  expect(await hasCredential(fourth, PLAYER_ID)).toBe(false);
  expect(await readFile(path.join(world, "level.dat"), "utf8")).toBe("a world");
  const left = await Promise.all((await files(dataFolder)).map((file) => readFile(file, "utf8").catch(() => "")));
  expect(left.join("\n")).not.toContain("PixelMarten");
  await signInWithCode(fourth.page, microsoft);
  await fourth.page.getByRole("button", { name: "Go to your instances" }).click();
  await fourth.page.getByRole("link", player).waitFor();
  await fourth.finish();
});
