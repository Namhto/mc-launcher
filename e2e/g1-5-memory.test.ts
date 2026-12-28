import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";

test.skipIf(!inject("testBuild"))("G1-5 The memory of one instance is that of its game alone", async () => {
  const server = await mojang();
  // The demo asks for no account.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  for (const name of ["Large", "Usual"]) {
    const folder = path.join(dataFolder, "instances", name.toLowerCase());
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    const content = { schema: 1, name, game: { version: "1.1", type: "release" } };
    await writeFile(path.join(folder, "instance.json"), JSON.stringify(content));
  }
  const main = page.getByRole("main");
  const slider = main.getByRole("slider", { name: "Memory for the game" });
  /** What the slider says, in megabytes. */
  const memory = async () => parseFloat((await slider.getAttribute("aria-valuetext"))!) * 1024;
  const open = async (screen: "Instances" | "Settings") => {
    await page.getByRole("link", { name: screen, exact: true }).first().click();
  };

  // The first thing on the settings of an instance. In the smallest window all of it is in view.
  await page.setViewportSize({ width: 960, height: 600 });
  // The launcher looks at the folders when its window gets the focus.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Large" }).click();
  await slider.waitFor();
  const nameField = (await main.getByRole("textbox", { name: "Name" }).boundingBox())!;
  expect((await slider.boundingBox())!.y).toBeLessThan(nameField.y);
  await main.getByText(/^This computer has [\d.]+\s?GB, so [\d.]+\s?GB are left for Windows /).waitFor();
  const usual = await memory();
  const top = async () => (await slider.boundingBox())!.y;
  const before = await top();
  await slider.focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await main.getByText("Set for this instance").waitFor();
  // It stays where it is, so that a second press finds it.
  expect(await top()).toBe(before);
  expect(await memory()).toBe(usual + 1024);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth)).toBe(0);

  // Dragged away and back to where it was, the slider still follows the way back to the usual.
  const { x, y, width, height } = (await slider.boundingBox())!;
  const [least, most] = [Number(await slider.getAttribute("min")), Number(await slider.getAttribute("max"))];
  const at = (await slider.evaluate((input: HTMLInputElement) => input.valueAsNumber) - least) / (most - least);
  // The thumb is 16 px wide.
  const thumb = x + 8 + at * (width - 16);
  await page.mouse.move(thumb, y + height / 2);
  await page.mouse.down();
  await page.mouse.move(x + width - 2, y + height / 2, { steps: 5 });
  expect(await memory()).toBe(most);
  await page.mouse.move(thumb, y + height / 2, { steps: 5 });
  expect(await memory()).toBe(usual + 1024);
  await page.mouse.up();
  await main.getByRole("button", { name: /^Back to the usual/ }).click();
  await main.getByText("As usual").first().waitFor();
  expect(await memory()).toBe(usual);
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await main.getByText("Set for this instance").waitFor();

  /** Starts an instance, and waits for the launch command with this memory. */
  const plays = async (name: string, megabytes: number) => {
    await open("Instances");
    await main.getByRole("button", { name: `Play ${name}` }).click();
    await page.evaluate((id) => void (window.location.hash = `#/instance/${id}/logs`), name.toLowerCase());
    await main.getByText(new RegExp(` -Xmx${megabytes}M `)).waitFor({ timeout: 20_000 });
  };
  // Nobody has set any for this one, so the game gets what is usual on this computer.
  await plays("Usual", usual);

  // The launcher default is that of all others.
  await open("Settings");
  await slider.waitFor();
  expect(await memory()).toBe(usual);
  await slider.focus();
  // With the least there is a warning on every computer, and the slider stays under the pointer.
  const place = await slider.boundingBox();
  await page.keyboard.press("Home");
  await main.getByText("The game needs about").waitFor();
  expect(await slider.boundingBox()).toEqual(place);
  while ((await memory()) < usual) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowLeft");
  const kept = async (file: string) => JSON.parse(await readFile(path.join(dataFolder, file), "utf8").catch(() => "{}")) as object;
  await expect.poll(() => kept("launcher.json")).toMatchObject({ java: { memoryMb: usual - 512 } });
  expect(await kept("instances/large/instance.json")).toMatchObject({ java: { memoryMb: usual + 1024 } });

  await plays("Large", usual + 1024);
  await plays("Usual", usual - 512);
  await app.finish();
});
