import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { startApp } from "./app";
import { signInWithCode, standIn } from "./microsoft";
import { mojang } from "./mojang";
import { filledActions, TECHNICAL } from "./screen-rules";

test.skipIf(!inject("testBuild"))("G1-19 The cards of the instances say how each stands, and Play gets what is missing", async () => {
  const microsoft = await standIn();
  const server = await mojang(microsoft.listener);
  // The game stops arriving after a third of it, until the test lets it go on.
  let goOn = () => {};
  const mayGoOn = new Promise<void>((done) => (goOn = done));
  server.client = (response) => {
    response.writeHead(200, { "Content-Length": server.size });
    response.write(server.content.subarray(0, server.size / 3));
    void mayGoOn.then(() => response.end(server.content.subarray(server.size / 3)));
  };
  const app = await startApp(inject("executable"), undefined, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const { page, dataFolder } = app;
  const folder = path.join(dataFolder, "instances");
  const main = page.getByRole("main");
  const names = () => main.getByRole("heading", { level: 2 }).allInnerTexts();
  const card = (name: string) => main.getByRole("listitem").filter({ has: page.getByRole("link", { name, exact: true }) });
  const make = async (id: string, content: object) => {
    await mkdir(path.join(folder, id, ".minecraft"), { recursive: true });
    await writeFile(path.join(folder, id, "instance.json"), JSON.stringify({ schema: 1, ...content }));
  };
  const put = async (file: string) => {
    await mkdir(path.dirname(path.join(folder, file)), { recursive: true });
    await writeFile(path.join(folder, file), "");
  };
  const yesterday = new Date();
  yesterday.setDate(yesterday.getDate() - 1);

  // No date can hold when this one was played.
  await make("pvp", { name: "PvP", game: { version: "1.1", type: "release" }, lastPlayed: 1e13 });
  await make("été 100%", { name: "Summer", game: { version: "26.4.1-rc-4", type: "snapshot" } });
  await make("performance", {
    name: "Fabric Performance",
    game: { version: "26.4.1", type: "release" },
    loader: { kind: "fabric", version: "0.20.1" },
    lastPlayed: Math.floor(yesterday.getTime() / 1000),
    presets: ["my-mods"],
  });
  for (const file of ["sodium.jar", "lithium.jar.disabled", "notes.txt"]) await put(`performance/.minecraft/mods/${file}`);
  await put("performance/.minecraft/saves/Oakridge/level.dat");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));

  // The one played last is first, and each says what it is and what is in it.
  await expect.poll(names).toEqual(["Fabric Performance", "PvP", "Summer"]);
  // The filter counts them, and nothing else does.
  await main.getByRole("button", { name: "All 3" }).waitFor();
  expect(await main.innerText()).not.toMatch(/3 instances/i);
  expect(await card("Fabric Performance").innerText()).toMatch(
    /^Fabric Performance\s+26\.4\.1\s+Fabric\s+Not installed yet · 2 mods · 1 world\s+Play downloads it first/,
  );
  expect(await card("Summer").innerText()).toMatch(/^Summer\s+26\.4\.1-rc-4\s+Vanilla\s+Snapshot · Not installed yet\s/);
  expect(await main.innerText()).not.toMatch(TECHNICAL);

  // In the smallest window every control is large enough and inside.
  await page.setViewportSize({ width: 960, height: 600 });
  const layout = await page.evaluate(() => ({
    sideways: document.documentElement.scrollWidth - document.body.offsetWidth,
    small: [...document.querySelectorAll("a, button, label")]
      .map((control) => control.getBoundingClientRect())
      .filter(({ width, height, right }) => width < 44 || height < 44 || right > innerWidth).length,
  }));
  expect(layout).toEqual({ sideways: 0, small: 0 });
  // The switch of the layout is in the row of the filters.
  const filters = main.getByRole("group", { name: "Show" }).getByRole("button");
  const [lastFilter, cards] = await Promise.all([filters.last(), main.getByRole("button", { name: "Cards" })].map((one) => one.boundingBox()));
  expect(cards!.y).toBe(lastFilter!.y);

  // Filter and search.
  expect(await filters.allInnerTexts()).toEqual(["All 3", "Modded 1", "Modpack 0", "Preset 1", "Vanilla 2"]);
  await main.getByRole("button", { name: "Preset 1" }).click();
  expect(await names()).toEqual(["Fabric Performance"]);
  await main.getByRole("button", { name: "Vanilla 2" }).click();
  expect(await names()).toEqual(["PvP", "Summer"]);
  // In a high contrast mode what is chosen has another ground than the page: a filter, and the cards.
  await page.emulateMedia({ forcedColors: "active" });
  const chosen = await main.locator("button[aria-pressed=true]").evaluateAll((all) => all.map((one) => getComputedStyle(one).backgroundColor));
  expect(chosen).toHaveLength(2);
  expect(chosen).not.toContain(await page.evaluate(() => getComputedStyle(document.body).backgroundColor));
  await page.emulateMedia({ forcedColors: "none" });
  const search = main.getByRole("searchbox", { name: "Search instances and worlds" });
  await search.fill("fabric");
  await main.getByText("No instance or world fits what you are looking for.").waitFor();
  await main.getByRole("button", { name: "Show all instances" }).click();
  expect(await names()).toHaveLength(3);

  // Nobody plays without a sign-in.
  const play = main.getByRole("button", { name: "Play PvP" });
  expect(await play.getAttribute("aria-disabled")).toBe("true");
  await main.getByText("Sign in with your Microsoft account to play.").waitFor();
  await main.getByRole("link", { name: "Sign in" }).click();
  await signInWithCode(page, microsoft);
  await page.getByRole("button", { name: "Go to your instances" }).click();
  await expect.poll(() => play.getAttribute("aria-disabled"), { timeout: 10_000 }).toBe("false");
  await expect.poll(() => main.getByText("Sign in with your Microsoft account to play.").count()).toBe(0);
  expect(await filledActions(page)).toEqual(["Play"]);
  const filled = main.locator(".button-primary");
  expect(await filled.evaluateAll((all) => all.map((each) => each.getAttribute("aria-label")))).toEqual(["Play Fabric Performance"]);

  // Play gets the game first, once, and the card follows it.
  await play.click();
  await card("PvP").getByText("Getting the game").waitFor();
  await card("PvP").getByRole("button", { name: /^Downloading/ }).click();
  await main.getByRole("region", { name: "Launch steps" }).getByText("Checking the game files").waitFor();
  await main.getByRole("link", { name: "Instances" }).click();
  const trayButton = page.getByRole("button", { name: /tasks? running|failed|^Tasks/ });
  await expect.poll(() => trayButton.innerText()).toMatch(/^1 task running/);
  await card("Summer").getByText("Play downloads it first").waitFor();
  goOn();
  await card("PvP").getByText("Played today").waitFor();
  expect(await card("PvP").innerText()).toMatch(/Vanilla\s+No worlds\s+Played today/);
  const kept = JSON.parse(await readFile(path.join(folder, "pvp", "instance.json"), "utf8")) as { name: string };
  expect(kept.name).toBe("PvP");

  // One that is gone meanwhile says so on its card. The screen has looked at the folders after the task, and
  // looks again only when it is opened anew.
  await rm(path.join(folder, "pvp"), { recursive: true });
  await play.click();
  await card("PvP").getByText("This instance is not there any more.").waitFor();

  // Manage opens the instance, whatever its folder is called, and the way back is there.
  await main.getByRole("link", { name: "Manage Summer" }).click();
  await main.getByRole("heading", { name: "Summer" }).waitFor();
  expect(await main.innerText()).not.toMatch(TECHNICAL);
  await main.getByRole("link", { name: "Instances" }).click();
  await expect.poll(names).toEqual(["Fabric Performance", "Summer"]);

  // The same as a list, also after a restart.
  await main.getByRole("button", { name: "List" }).click();
  const row = card("Summer");
  await expect.poll(() => row.innerText()).toMatch(/^Summer\s+26\.4\.1-rc-4 · Vanilla · Snapshot · Not installed yet/);
  await app.finish();
  const again = await startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_SERVICES: server.address });
  const list = again.page.getByRole("main").getByRole("listitem");
  await list.first().waitFor();
  expect(await again.page.getByRole("button", { name: "List" }).getAttribute("aria-pressed")).toBe("true");
  expect(await list.locator("h2").allInnerTexts()).toEqual(["Fabric Performance", "Summer"]);

  // It says how each stands once: at the right, or in a narrow window below the name.
  const state = list.last().getByText("Play downloads it first").filter({ visible: true });
  for (const width of [960, 1280]) {
    await again.page.setViewportSize({ width, height: 800 });
    expect(await state.count()).toBe(1);
  }
  // The row leads into the instance wherever it is pressed.
  const { width, height } = (await list.last().boundingBox())!;
  await list.last().click({ position: { x: width / 2, y: height - 4 } });
  await again.page.getByRole("heading", { name: "Summer", level: 1 }).waitFor();

  // After Create the new one is in view and has the keyboard, however many there are.
  for (let at = 1; at <= 9; at++) {
    await make(`more-${at}`, { name: `More ${at}`, game: { version: "1.1", type: "release" }, lastPlayed: 1_700_000_000 + at });
  }
  await again.page.setViewportSize({ width: 960, height: 600 });
  const sidebar = again.page.getByRole("navigation").getByRole("link", { name: "Instances" });
  for (const [layout, name] of [["List", "As a row"], ["Cards", "As a card"]] as const) {
    await sidebar.click();
    await again.page.getByRole("button", { name: layout }).click();
    await again.page.getByRole("main").getByRole("link", { name: "New instance" }).click();
    await again.page.getByRole("textbox", { name: "Name", exact: true }).fill(name);
    await again.page.getByRole("button", { name: "Create instance" }).click();
    const made = again.page.getByRole("link", { name, exact: true });
    await expect.poll(() => made.evaluate((link) => link === document.activeElement).catch(() => false), { timeout: 10_000 }).toBe(true);
    const seen = (await list.filter({ has: made }).boundingBox())!;
    const notice = (await again.page.getByText("Not an official Minecraft product").boundingBox())!;
    expect(seen.y).toBeGreaterThanOrEqual(0);
    expect(seen.y + seen.height).toBeLessThanOrEqual(notice.y);
  }
  await again.finish();
});
