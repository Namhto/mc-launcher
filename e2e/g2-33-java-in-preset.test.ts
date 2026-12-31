import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { choose } from "./dropdown";
import { LOADER, mojang } from "./mojang";
import { frameProblems, WIDTHS, WINDOWS } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G2-33 An instance follows the Java settings of its preset until it has its own", async () => {
  const server = await mojang();
  // The demo asks for no account.
  const more = { MC_LAUNCHER_TEST_SERVICES: server.address, MC_LAUNCHER_TEST_DEMO: "1" };
  const app = await startApp(inject("executable"), undefined, more);
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances", "tuned");
  await mkdir(path.join(folder, ".minecraft"), { recursive: true });
  const instance = { schema: 1, name: "Tuned", game: { version: "1.1", type: "release" }, loader: { kind: "fabric", version: LOADER } };
  await writeFile(path.join(folder, "instance.json"), JSON.stringify(instance));
  const read = async <Kept>(...file: string[]) => JSON.parse(await readFile(path.join(dataFolder, ...file), "utf8")) as Kept;
  const kept = () => read<{ java?: object; presets?: string[] }>("instances", "tuned", "instance.json");
  const main = page.getByRole("main");
  const goTo = (part: string) => page.evaluate((part) => void (window.location.hash = `#/instance/tuned/${part}`), part);
  const looks = async (what: string, frame: Parameters<typeof frameProblems>[1]) => {
    for (const size of WINDOWS) {
      await page.setViewportSize(size);
      expect(await frameProblems(page, frame), `${what} ${size.width}`).toEqual([]);
    }
    await page.setViewportSize(WINDOWS[1]!);
  };
  /** What the game was started with. The command of the launch before is there until then. */
  const play = async (has: RegExp) => {
    await main.getByRole("button", { name: "Play" }).click();
    await goTo("logs");
    const command = main.locator(".launch-command").filter({ hasText: has });
    await command.waitFor({ timeout: 30_000 });
    return command.innerText();
  };
  await page.setViewportSize(WINDOWS[1]!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  // A preset with Java settings and no mods.
  await page.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("button", { name: "New preset" }).click();
  await page.getByRole("dialog").getByRole("textbox").fill("Heavy");
  await page.keyboard.press("Enter");
  await main.getByRole("heading", { level: 1, name: "Heavy" }).waitFor();
  await main.getByRole("link", { name: "Settings" }).click();
  const memory = main.getByRole("slider", { name: "Memory for the game" });
  await memory.waitFor();
  await main.getByText("The preset leaves this as usual, which is 4 GB here. Move the slider to set it.").waitFor();
  await looks("as usual", { width: WIDTHS.form, head: WIDTHS.list });
  // Every step of the slider is there, also those that no list would have.
  await memory.focus();
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => read("presets", "heavy.json")).toMatchObject({ java: { memoryMb: 4608 } });
  await main.getByText("Set by this preset").waitFor();
  await main.getByRole("button", { name: "Leave it as usual" }).click();
  await expect.poll(async () => (await read<{ java?: object }>("presets", "heavy.json")).java).toBeUndefined();
  for (let steps = 0; steps < 4; steps += 1) await page.keyboard.press("ArrowRight");
  await expect.poll(() => read("presets", "heavy.json")).toMatchObject({ java: { memoryMb: 6144 } });
  await main.getByText("More options").click();
  await choose(main.getByRole("combobox", { name: "Garbage collector" }), /^ZGC/);
  await main.getByRole("textbox", { name: "Extra Java options" }).fill("-server -Dmine=1");
  await page.keyboard.press("Enter");
  const java = { memoryMb: 6144, gc: "zgc", extraArgs: ["-server", "-Dmine=1"] };
  await expect.poll(() => read("presets", "heavy.json")).toMatchObject({ java });
  await main.getByText("1 option may do more than tune Java, and stays off until you add it to the instance itself.").waitFor();
  await looks("the preset", { width: WIDTHS.form, head: WIDTHS.list });

  // A preset with Java settings alone opens on them.
  await main.getByRole("link", { name: "Presets" }).click();
  await main.getByRole("link", { name: "Heavy", exact: true }).click();
  await memory.waitFor();
  await main.getByRole("link", { name: "Apply to an instance" }).click();
  // Without mods it needs no Fabric, so the Vanilla instance of the first start is there to be chosen as well.
  await choose(main.getByRole("combobox", { name: "Apply to" }), "Tuned");
  await main.getByText("The instance follows these until you set its own: 6 GB for the game, ZGC as garbage collector, 1 extra option. 1 option stays off, because it may do more than tune Java.").waitFor();
  await looks("the plan", { width: WIDTHS.form });
  await main.getByRole("button", { name: "Apply" }).click();
  await expect.poll(async () => (await kept()).presets).toEqual(["heavy"]);

  // What changed is seen in the settings.
  await main.getByText("Heavy is applied").waitFor();
  await main.getByText("From the preset", { exact: true }).waitFor();
  await main.getByText("More options").click();
  await main.getByRole("link", { name: "Java options Garbage collector: ZGC · 1 extra option · From the preset" }).waitFor();
  await looks("where Apply leads", { width: WIDTHS.form, head: WIDTHS.list });

  // The Java of this version has no ZGC, and what may do more than tune Java stays off.
  const command = await play(/ -Xmx6144M /);
  expect(command).toContain(" -server ");
  expect(command).not.toMatch(/-XX:\+Use\w*GC|-Dmine=/);

  // The slider has the value of the preset, then its own, and gets the other back with one press.
  await goTo("settings");
  const slider = main.getByRole("slider", { name: "Memory for the game" });
  await main.getByText("From the preset", { exact: true }).waitFor();
  expect(await slider.inputValue()).toBe("6144");
  await slider.focus();
  await page.keyboard.press("ArrowLeft");
  await expect.poll(async () => (await kept()).java).toEqual({ memoryMb: 5632 });
  await looks("the settings", { width: WIDTHS.form, head: WIDTHS.list });
  await main.getByRole("button", { name: "Back to the preset's 6 GB" }).click();
  await expect.poll(async () => (await kept()).java).toBeUndefined();
  expect(await slider.inputValue()).toBe("6144");

  await goTo("java");
  await main.getByText("Java 8, which this instance runs on, has no ZGC, so Automatic holds.").waitFor();
  await main.getByText("Ignored: it is from a preset, and may do more than tune Java. Add it below if you trust it.").waitFor();
  await looks("the options", { width: WIDTHS.form, head: WIDTHS.list });
  const collector = page.getByRole("combobox", { name: "Garbage collector" });
  const field = main.getByRole("textbox", { name: "Add a Java option" });
  const heightOfRow = async () => (await main.locator(".row").filter({ has: collector }).boundingBox())!.height;
  const before = await heightOfRow();
  await choose(collector, /^G1/);
  const back = main.getByRole("button", { name: "Back to the preset's ZGC" });
  await back.waitFor();
  await looks("the way back", { width: WIDTHS.form, head: WIDTHS.list });
  expect(await heightOfRow()).toBeCloseTo(before, 2);
  await back.click();
  await expect.poll(() => collector.innerText()).toBe("ZGC");
  // Whoever trusts the option adds it to the instance.
  await field.fill("-Dmine=1");
  await page.keyboard.press("Enter");
  await expect.poll(async () => (await kept()).java).toEqual({ extraArgs: ["-Dmine=1"] });

  // Another value in the preset holds at the next start.
  await writeFile(path.join(dataFolder, "presets", "heavy.json"), JSON.stringify({ ...(await read<object>("presets", "heavy.json")), java: { memoryMb: 4096 } }));
  expect(await play(/ -Xmx4096M /)).toContain(" -Dmine=1 ");
});
