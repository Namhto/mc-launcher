import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { mojang } from "./mojang";
import { filledActions } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-30 The Java options of an instance are what the game gets", async () => {
  const server = await mojang();
  // The demo asks for no account.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances", "tuned");
  await mkdir(path.join(folder, ".minecraft"), { recursive: true });
  const content = { schema: 1, name: "Tuned", game: { version: "1.1", type: "release" }, java: { mode: "managed" } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(content));
  const main = page.getByRole("main");
  const kept = async () => (JSON.parse(await readFile(path.join(folder, "instance.json"), "utf8")) as { java: object }).java;

  await page.setViewportSize({ width: 960, height: 600 });
  // The launcher looks at the folders when its window gets the focus.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("link", { name: "Manage Tuned" }).click();
  // Two steps away, with the keyboard as well.
  await main.getByText("More options").click();
  const link = main.getByRole("link", { name: "Java options Nothing extra is set" });
  await link.focus();
  await page.keyboard.press("Enter");
  await main.getByRole("heading", { name: "Java options", exact: true }).waitFor();
  await expect.poll(() => page.evaluate(() => document.activeElement?.textContent)).toBe("Java options");
  expect(await filledActions(page)).toEqual(["Play"]);

  // A line of a guide, as it is on the clipboard: more than Java's part of it, over two lines.
  const field = main.getByRole("textbox", { name: "Add a Java option" });
  const rows = main.locator(".java-row");
  /** As from the clipboard, which is the player's. Without a line that ends, the page itself would have to put it in. */
  const paste = async (text: string) => {
    await field.evaluate((field, text) => {
      const clipboardData = new DataTransfer();
      clipboardData.setData("text/plain", text);
      (field as HTMLElement).focus();
      field.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }));
    }, text);
    await field.press("Enter");
  };
  await paste('java -Xmx8G -XX:+AlwaysPreTouch \\\n -Dmy.name="two words" --strange:x=y -cp a.jar net.minecraft.client.main.Main --username Notch --accessToken abc');
  await expect.poll(() => rows.count()).toBe(5);
  const says = (option: string) => rows.filter({ hasText: option }).innerText();
  expect(await says("-Xmx8G")).toContain("Ignored: the memory is set with the slider.");
  expect(await says("-XX:+AlwaysPreTouch")).toContain("Takes all its memory at the start");
  expect(await says("-Dmy.name=two words")).toContain("MC Launcher does not know this one.");
  expect(await says("--strange:x=y")).toContain("This instance");
  expect(await says("-cp a.jar")).toContain("Ignored: MC Launcher or the game sets this");
  expect(await readFile(path.join(folder, "instance.json"), "utf8")).not.toContain("abc");
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.body.offsetWidth)).toBe(0);

  // The same for quotes that end in a backslash, which would hold the rest of the line together.
  await paste(String.raw`java "-Dmy.path=C:\my natives\\" "Main" "--accessToken" "abc" --gameDir "C:\my games"` + "\n");
  await expect.poll(() => rows.count()).toBe(6);
  expect(await rows.last().locator(".java-option").innerText()).toBe("-Dmy.path=C:\\my natives\\");
  expect(await readFile(path.join(folder, "instance.json"), "utf8")).not.toContain("abc");
  await main.getByRole("button", { name: "Remove -Dmy.path" }).click();
  await expect.poll(() => rows.count()).toBe(5);

  // Something that is no option stays in the field, with the reason.
  await field.fill("nothing");
  await field.press("Enter");
  await main.getByText("There is no Java option in this.").waitFor();
  expect(await field.inputValue()).toBe("nothing");
  await field.fill("");
  await main.getByRole("button", { name: "Remove --strange:x=y" }).click();
  await main.getByRole("button", { name: "Remove -cp a.jar" }).click();
  await expect.poll(kept).toEqual({ mode: "managed", extraArgs: ["-Xmx8G", "-XX:+AlwaysPreTouch", "-Dmy.name=two words"] });

  // Every instance gets one more, and this one does without it.
  await writeFile(path.join(dataFolder, "launcher.json"), JSON.stringify({ schema: 1, java: { extraArgs: ["-Deverywhere=1"] } }));
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("button", { name: "Leave out -Deverywhere=1" }).click();
  await main.getByRole("button", { name: "Use again: -Deverywhere=1" }).waitFor();
  expect(await says("-Deverywhere=1")).toContain("Left out for this instance.");
  await expect.poll(kept).toMatchObject({ droppedArgs: ["-Deverywhere=1"] });

  // The preview is what the game gets, in the same order.
  await main.getByText("What will run").click();
  const preview = await main.locator(".java-runs code").allInnerTexts();
  expect(preview).toEqual([expect.stringMatching(/^-Xmx\d+M$/), "-XX:+AlwaysPreTouch", "-Dmy.name=two words"]);
  expect(await main.locator(".java-runs span").allInnerTexts()).toEqual(["As usual", "This instance", "This instance"]);
  await main.getByText("The game is not installed yet.").waitFor();
  await main.getByRole("button", { name: "Play" }).click();
  // The stand-in for the game ends at once, and with the game come its own options.
  await main.getByText(/^Java also gets \d+ options that the game and MC Launcher need\.$/).waitFor({ timeout: 30_000 });
  await main.getByRole("link", { name: "Go to the slider" }).click();
  await main.getByRole("slider", { name: "Memory for the game" }).waitFor();
  await main.getByText("Changed").waitFor();
  await page.evaluate(() => void (window.location.hash = "#/instance/tuned/logs"));
  const command = main.getByText(/ -Xmx\d+M /);
  await command.waitFor({ timeout: 20_000 });
  expect(await command.innerText()).toContain(` ${preview[0]!} ${preview[1]!} "-Dmy.name=two words" `);
  expect(await command.innerText()).not.toMatch(/everywhere|-Xmx8G/);
});
