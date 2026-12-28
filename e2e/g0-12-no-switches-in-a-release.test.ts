import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";

// The other way round than elsewhere: this is about the executable that a player gets.
test.skipIf(inject("testBuild"))("G0-12 A release has no switches for tests", async () => {
  const program = await readFile(inject("executable"), "latin1");
  expect(program.includes("MC_LAUNCHER_DATA"), "names of variables can be found").toBe(true);
  expect(program.includes("MC_LAUNCHER_TEST_"), "a switch for tests is inside").toBe(false);

  const first = await startApp(inject("executable"));
  const { dataFolder } = first;
  await first.finish();
  const instance = path.join(dataFolder, "instances", "old");
  await mkdir(instance, { recursive: true });
  const content = { schema: 1, name: "Old", game: { version: "1.8.9", type: "release" } };
  await writeFile(path.join(instance, "instance.json"), JSON.stringify(content));

  // With the switch of the demo a test build plays without an account.
  const second = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_DEMO: "1" });
  const { page } = second;
  await page.getByText("Not signed in").first().waitFor();
  expect(await page.getByRole("button", { name: "Play Old" }).isDisabled()).toBe(true);
  // About names the day on which it was built.
  await page.getByRole("link", { name: "Settings" }).click();
  await page.getByRole("region", { name: "About" }).getByText(/^\d{1,2} \w{3,4} \d{4}$/).waitFor();
  await second.finish();
});
