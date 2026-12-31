import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { aMod } from "./mods";
import { mojang } from "./mojang";
import { behindTheNotice, frameProblems, setCollapsed, WIDTHS, WINDOWS } from "./screen-rules";

/** How wide the content of each screen of the sidebar is. One that is not here fails the scenario. */
const SIDEBAR: Record<string, number> = {
  Instances: WIDTHS.list,
  Presets: WIDTHS.list,
  Modpacks: WIDTHS.list,
  Servers: WIDTHS.list,
  Screenshots: WIDTHS.list,
  Settings: WIDTHS.form,
  Account: WIDTHS.form,
};

test.skipIf(!inject("testBuild"))("G0-13 Every screen has the same frame in every window", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const main = page.getByRole("main");
  const items = page.getByRole("navigation", { name: "Main" }).getByRole("link");
  const looked: Record<string, string[]> = {};
  /** Looks at the screen that is open in every window, beside the open sidebar and the collapsed one, with all that can be opened on it, and goes through it with the keyboard. */
  const look = async (name: string, frame: Parameters<typeof frameProblems>[1]) => {
    await page.evaluate(() => document.querySelectorAll("main details").forEach((part) => ((part as HTMLDetailsElement).open = true)));
    looked[name] = [];
    for (const window of WINDOWS) {
      await page.setViewportSize(window);
      for (const collapsed of [true, false]) {
        await setCollapsed(page, collapsed);
        const problems = await frameProblems(page, frame);
        looked[name].push(...problems.map((problem) => `${window.width} x ${window.height}${collapsed ? ", collapsed" : ""}: ${problem}`));
      }
    }
    await page.setViewportSize(WINDOWS[0]!);
    const { hidden } = await behindTheNotice(page);
    looked[name].push(...hidden.map((control) => `behind the notice: ${control}`));
  };

  await main.getByText("You have no instance yet.").waitFor();
  await look("No instance", { width: WIDTHS.list });
  await items.filter({ hasText: "Not signed in" }).click();
  await page.getByRole("button", { name: "Sign in with Microsoft" }).waitFor();
  await look("Sign-in", { width: WIDTHS.form });

  // Enough cards for a screen that scrolls, one of them with a name as long and as wide as it can be.
  for (let at = 1; at <= 12; at++) {
    const folder = path.join(dataFolder, "instances", `world-${at}`);
    await mkdir(path.join(folder, ".minecraft"), { recursive: true });
    const name = at === 1 ? `Vanilla+ ${"W".repeat(51)}` : `World ${at}`;
    const loader = at % 2 ? { kind: "fabric", version: "0.20.1" } : undefined;
    const java = at === 1 ? { extraArgs: [`-Dlong=${"W".repeat(600)}`, "-Xmx8G"] } : undefined;
    await writeFile(path.join(folder, "instance.json"), JSON.stringify({ schema: 1, name, game: { version: "1.1", type: "release" }, loader, java, presets: at <= 6 ? ["long"] : [] }));
  }
  await page.evaluate(() => (location.hash = "#/sign-in/world-1/settings"));
  await main.getByRole("link", { name: /^Vanilla/ }).waitFor();
  await look("Sign-in from an instance", { width: WIDTHS.form });
  await page.evaluate(() => (location.hash = "#/instances"));
  // It has Fabric, and a mod with such a name asks for a newer one.
  const mods = path.join(dataFolder, "instances", "world-1", ".minecraft", "mods");
  await mkdir(mods);
  await writeFile(path.join(mods, "long.jar"), aMod("W".repeat(80), ">=0.30.0"));
  await writeFile(path.join(mods, `${"W".repeat(120)}.jar`), "added by hand");
  // The game shows the name of a world in the same way, and this one is found by the name of its folder.
  const world = path.join(dataFolder, "instances", "world-2", ".minecraft", "saves", `Castle ${"W".repeat(93)}`);
  await mkdir(world, { recursive: true });
  await writeFile(path.join(world, "level.dat"), "");
  const lookForWorld = async (name: string, width: number) => {
    await main.getByRole("searchbox").fill("castle");
    await main.getByText("World: Castle").waitFor();
    await look(name, { width });
    await main.getByRole("searchbox").fill("");
  };
  await items.filter({ hasText: "Instances" }).click();
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await main.getByRole("heading", { name: "World 12" }).waitFor();
  await look("Nobody signed in", { width: WIDTHS.list });
  const long = main.getByRole("heading", { name: /^Vanilla\+/ });
  expect(await long.evaluate((name) => name.clientHeight / parseFloat(getComputedStyle(name).lineHeight))).toBeCloseTo(2, 1);
  await lookForWorld("Found by a world", WIDTHS.list);
  const places = () => page.evaluate(() => [...document.querySelectorAll("main .screen-head, main .screen-head a, main .instances-bar > *, main > ul")].map((part) => {
    const { left, right, top } = part.getBoundingClientRect();
    return [left, right, top];
  }));
  const asCards = [];
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    asCards.push(await places());
  }
  await main.getByRole("button", { name: "List" }).click();
  await main.locator(".entry-list").waitFor();
  // Nothing moves when the player chooses the other layout.
  for (const [at, window] of WINDOWS.entries()) {
    await page.setViewportSize(window);
    expect(await places()).toEqual(asCards[at]);
  }
  await look("Nobody signed in, as a list", { width: WIDTHS.list });
  await lookForWorld("Found by a world, as a list", WIDTHS.list);
  await items.filter({ hasText: "Not signed in" }).click();
  await signInWithCode(page, microsoft);
  await look("Signed in", { width: WIDTHS.form });
  await page.getByRole("button", { name: "Go to your instances" }).click();
  await items.first().waitFor();

  // A preset with a name as long and as wide as it can be, which half of the instances have, and a file that cannot be used.
  const presets = path.join(dataFolder, "presets");
  const entries = Array.from({ length: 12 }, (_, at) => ({ source: "modrinth", project: `mod${String(at).padStart(5, "0")}`, slug: "w".repeat(at ? 20 : 64) }));
  await writeFile(path.join(presets, "long.json"), JSON.stringify({ schema: 1, name: "W".repeat(60), loader: "fabric", entries }));
  await writeFile(path.join(presets, `${"w".repeat(80)}.json`), "{");

  for (const name of await items.allInnerTexts()) {
    const isAccount = name.includes("PixelMarten");
    const title = isAccount ? "Account" : name;
    await items.filter({ hasText: name }).click();
    await expect.poll(() => page.getByRole("heading", { level: 1 }).innerText()).toBe(title);
    expect(Object.keys(SIDEBAR)).toContain(title);
    if (name === "Settings") await main.getByRole("combobox").first().waitFor();
    if (name === "Presets") await main.getByRole("listitem").nth(1).waitFor();
    // The list stays chosen, so the cards come after it.
    if (title === "Instances") {
      await main.getByRole("listitem").first().waitFor();
      await look("Instances as a list", { width: WIDTHS.list });
      await main.getByRole("button", { name: "Cards" }).click();
    }
    await look(title, { width: SIDEBAR[title]! });
  }

  // The preset itself: its mods, its settings and one that is gone.
  for (const [address, what] of [["long/mods", "The mods of a preset"], ["long/settings", "The settings of a preset"], ["gone", "A preset that is gone"]] as const) {
    await page.evaluate((address) => (location.hash = `#/preset/${address}`), address);
    await (address === "gone" ? main.getByText("This preset is not there any more.") : address === "long/mods" ? main.getByRole("row", { name: /^w+/ }).first() : main.getByRole("slider")).waitFor();
    await look(what, address === "long/settings" ? { width: WIDTHS.form, head: WIDTHS.list } : { width: WIDTHS.list });
  }

  // Both have the name of the preset as the way back.
  for (const [screen, what] of [["add-to-preset", "Add mods to a preset"], ["apply-preset", "Apply a preset"]] as const) {
    await page.evaluate((screen) => (location.hash = `#/${screen}/long`), screen);
    await main.getByRole("link", { name: "W".repeat(60) }).waitFor();
    await main.getByRole("button", { name: "Try again" }).waitFor();
    await look(what, { width: screen === "apply-preset" ? WIDTHS.form : WIDTHS.list });
  }

  await items.filter({ hasText: "Instances" }).click();
  await main.getByRole("link", { name: "New instance" }).click();
  await main.getByRole("radio").first().waitFor();
  await look("New instance", { width: WIDTHS.form });
  await main.getByRole("radio", { name: /^Modded/ }).check();
  await main.getByRole("combobox", { name: "Fabric Loader" }).waitFor();
  await main.getByRole("textbox", { name: "Folder name" }).fill("world-1");
  await main.getByRole("button", { name: "Create instance" }).click();
  await main.getByText("There is a folder with this name already.").waitFor();
  await look("New instance, refused", { width: WIDTHS.form });
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: "Manage World 3" }).click();
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByText("No mods yet.").waitFor();
  await look("No mods", { width: WIDTHS.list });
  for (const window of WINDOWS) {
    await page.setViewportSize(window);
    const [box, tabs] = await page.evaluate(() => ["main .not-here-yet", "main .tabs"].map((of) => {
      const { left, right } = document.querySelector(of)!.getBoundingClientRect();
      return [left, right];
    }));
    expect(box).toEqual(tabs);
  }
  await main.getByRole("link", { name: "Instances" }).click();
  await main.getByRole("link", { name: /^Manage Vanilla\+/ }).click();
  // The number on the tab is not there in the small window.
  await main.getByRole("link", { name: /^Mods/ }).click();
  await main.getByText(/^W+\.jar$/).waitFor();
  // Nobody has said yet whether there are updates.
  await main.getByRole("button", { name: "Try again" }).waitFor();
  await look("Mods of an instance", { width: WIDTHS.list });
  await main.getByRole("button", { name: "More for Mods" }).click();
  await page.getByRole("menuitemcheckbox", { name: "Show versions and sources" }).click();
  await look("Mods with their versions and sources", { width: WIDTHS.list });
  // Every button of the app has the same corners.
  const corners = (of: string) => main.locator(of).first().evaluate((button) => getComputedStyle(button).borderRadius);
  expect(await corners(".more-menu-dots")).toBe(await corners(".button"));
  await main.getByRole("link", { name: "Settings" }).click();
  await main.getByRole("slider").waitFor();
  await main.getByText(/^W+ needs Fabric Loader/).waitFor({ state: "attached" });
  await look("Settings of an instance", { width: WIDTHS.form, head: WIDTHS.list });
  await main.getByRole("link", { name: /^Java options/ }).click();
  await main.getByText("Ignored: the memory is set with the slider.").waitFor();
  await look("Java options", { width: WIDTHS.form, head: WIDTHS.list });
  await main.getByRole("navigation").getByRole("link", { name: "Settings" }).click();
  await main.getByText("More options").click();
  await main.getByRole("button", { name: /^Check game files/ }).click();
  await page.getByRole("button", { name: /^(Tasks|1 failed|1 task running)/ }).click();
  await page.locator(".task-tray .task-row").waitFor();
  await look("Task tray", { width: WIDTHS.form, head: WIDTHS.list });
  await main.getByRole("button", { name: "More", exact: true }).click();
  await page.getByRole("menuitem", { name: "Logs" }).click();
  await main.getByRole("region", { name: "Game log" }).waitFor();
  await look("Logs", { width: WIDTHS.list });

  await page.evaluate(() => (location.hash = "#/instance/gone"));
  await main.getByText("This instance is not there any more.").waitFor();
  await look("An instance that is gone", { width: WIDTHS.list });
  await page.goBack();
  await main.getByRole("region", { name: "Game log" }).waitFor();

  expect(Object.fromEntries(Object.entries(looked).filter(([, problems]) => problems.length > 0))).toEqual({});
  expect(Object.keys(looked)).toHaveLength(31);

  // What is wrong is noticed: each of these breaks one rule on the screen that is open.
  const wrong: Record<string, [string, string]> = {
    "px from the sidebar": ["main", "padding-left: 40px"],
    "px wide": [".screen-head", "max-width: none"],
    "scrolls sideways": [".tabs", "min-width: 3000px"],
    "outside of the window": [".tabs", "margin-left: -300px"],
    "is too small": [".tabs a", "height: 30px"],
    "lies over": [".tabs a", "position: relative; left: 60px"],
    "cut off at the side": [".tabs", "width: 40px"],
    "cut off below": [".game-log-tools", "height: 20px; overflow: hidden"],
    "its name is cut off": [".game-log-tools > .search", "flex: 0 0 110px"],
    "goes into the title": [".screen-back", "margin-bottom: -60px"],
    "from the top": ["main", "padding-top: 40px"],
    "more than 600 px": [".game-log-tools > .button:last-child", "white-space: nowrap; word-spacing: 300px"],
    "not at the lower edge": [".notice", "position: static"],
    "px below the notice": [".notice", "padding-bottom: 0"],
    "the notice is not there once": [".notice", "display: none"],
    "the end of the screen is behind": [".logs", "min-height: 3000px; margin-bottom: -60px"],
  };
  await page.setViewportSize(WINDOWS[3]!);
  const set = (part: string, style: string) =>
    page.evaluate(([part, style]) => (document.querySelector<HTMLElement>(part!)!.style.cssText = style!), [part, style]);
  const unnoticed: string[] = [];
  for (const [problem, [part, style]] of Object.entries(wrong)) {
    await set(part, style);
    const found = await frameProblems(page, { width: WIDTHS.list });
    if (!found.some((each) => each.includes(problem))) unnoticed.push(problem);
    await set(part, "");
  }
  expect(unnoticed).toEqual([]);

  // The end of a form stays in view, and what the keyboard reaches scrolls clear of it.
  await page.evaluate(() => (location.hash = "#/new-instance"));
  await main.getByRole("radio").first().waitFor();
  await page.setViewportSize(WINDOWS[0]!);
  await set(".form-foot", "position: static");
  expect(await frameProblems(page, { width: WIDTHS.form })).toContain("the end of the form is not above the notice");
  await set(".form-foot", "");
  await main.getByText("More options").click();
  // With the bar of a running task the words fill the button, and no style puts them out of its middle.
  await page.getByRole("button", { name: /^(Tasks|1 failed)/ }).waitFor();
  const inForm: Record<string, [string, string]> = {
    "takes 2 lines": [".screen-head p", "max-width: 300px"],
    "one text is over another": [".row-line", "position: absolute"],
    "from the middle of its row": [".row:not(.row-steady) > .row-control", "position: relative; top: 4px"],
    "not in the middle": [".task-tray-button", "justify-content: flex-start"],
  };
  for (const [problem, [part, style]] of Object.entries(inForm)) {
    await set(part, style);
    expect((await frameProblems(page, { width: WIDTHS.form })).filter((each) => each.includes(problem)), problem).not.toEqual([]);
    await set(part, "");
  }
  await set("html", "scroll-padding-bottom: 44px");
  expect((await behindTheNotice(page)).hidden).not.toEqual([]);
  await set("html", "");
  await page.goBack();
  await main.getByRole("region", { name: "Game log" }).waitFor();

  // Without the padding of the scrolling, the keyboard gets behind the notice.
  await page.setViewportSize(WINDOWS[0]!);
  // All that the keyboard reaches there would be in view without scrolling.
  await set(".logs", "margin-top: 280px");
  expect((await behindTheNotice(page)).hidden).toEqual([]);
  await set("html", "scroll-padding: 0");
  expect((await behindTheNotice(page)).hidden).not.toEqual([]);
  await set("html", "");

  await app.finish();
});
