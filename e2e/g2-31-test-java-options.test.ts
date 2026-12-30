import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";

test.skipIf(!inject("testBuild"))("G2-31 A wrong Java option is said before the game, and can be left out once", async () => {
  const server = await mojang();
  // The demo asks for no account. The stand-in for Java does not know the second option, as a real one.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances", "tuned");
  await mkdir(path.join(folder, ".minecraft"), { recursive: true });
  const java = { extraArgs: ["-Dmine=1", "-XX:+Nonsense"] };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name: "Tuned", game: { version: "1.1", type: "release" }, java }));
  const kept = async () => (JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8")) as { java: object }).java;
  const main = page.getByRole("main");
  const test = main.getByRole("button", { name: "Test", exact: true });
  const said = main.locator(".java-test").getByRole("status");
  const without = main.getByRole("button", { name: "Start once without the extra options" });
  const why = "Java 8 does not know -XX:+Nonsense. Check how it is written, or remove it.";

  await page.setViewportSize({ width: 960, height: 600 });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Tuned" }).click();
  await page.evaluate(() => void (window.location.hash = "#/instance/tuned/java"));
  await said.getByText("The game is not installed yet").waitFor();
  expect(await test.getAttribute("aria-disabled")).toBe("true");

  // The launch brings the game and its Java, and stops there.
  await main.getByRole("button", { name: "Play" }).click();
  await main.getByText(why).waitFor({ timeout: 30_000 });
  await without.waitFor();
  await main.getByRole("link", { name: "Java options" }).click();

  // The player tests them, and plays all the same.
  await main.getByText("Test the options with Java 8").waitFor();
  await test.click();
  await said.getByText(why).waitFor({ timeout: 20_000 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth)).toBe(0);
  await without.click();
  await main.getByText("Java 8 is ready, this time without your extra options").waitFor({ timeout: 20_000 });
  const command = main.getByText(/ -Xmx\d+M /);
  await command.waitFor();
  expect(await command.innerText()).not.toMatch(/-Dmine=|Nonsense/);
  expect(await kept()).toEqual(java);

  // Without the wrong one Java takes them.
  await page.evaluate(() => void (window.location.hash = "#/instance/tuned/java"));
  await main.getByRole("button", { name: "Remove -XX:+Nonsense" }).click();
  await said.getByText("Starts Java with them").waitFor();
  await test.click();
  await said.getByText("Java 8 accepts them.").waitFor({ timeout: 20_000 });
});
