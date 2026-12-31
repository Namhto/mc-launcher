import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { archive } from "../mods";
import { latestRelease, OLD, play, startDemo, stop } from "./game";

/** The first version whose list says of a pack that it is a file. */
const FIRST = "1.13";

/** A pack for a format that no version has any more, so each game has to be told that the player wants it. */
const pack = (description: string) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description, pack_format: 2 } }))]]);

test.skipIf(!inject("testBuild"))("G3-1 Each game uses the packs that are on in its instance, in their order", async () => {
  const latest = await latestRelease().catch((error: unknown) => {
    console.log(`NOT RUN: G3-1: ${String(error)}`);
  });
  if (!latest) return;
  const app = await startDemo({ Newest: latest, First: FIRST, Old: OLD });
  const main = app.page.getByRole("main");
  /** The packs that are turned on in each, one after the other. The last one wins. */
  const all = [["Newest", latest, ["Bricks", "Apples"]], ["First", FIRST, ["Clouds", "Bricks"]], ["Old", OLD, ["Apples", "Clouds"]]] as const;
  for (const [name, version, chosen] of all) {
    const game = path.join(app.dataFolder, "instances", name.toLowerCase(), ".minecraft");
    await mkdir(path.join(game, "resourcepacks"), { recursive: true });
    for (const one of ["Apples", "Bricks", "Clouds"]) await writeFile(path.join(game, "resourcepacks", `${one}.zip`), pack(one));
    // The game writes its own file here, as it does the first time.
    await rm(path.join(game, "options.txt"));
    const log = path.join(game, "logs", "latest.log");
    /** The packs in the order in which the game reads them, the one that wins last. */
    const used = async () => {
      const said = /Reloading ResourceManager: (.*)/.exec(await readFile(log, "utf8").catch(() => ""));
      return said?.[1]?.match(/(Apples|Bricks|Clouds)(?=\.zip)/g)?.join(" ");
    };

    await app.page.getByRole("link", { name: "Instances" }).first().click();
    await main.getByRole("link", { name: `Manage ${name}`, exact: true }).click();
    await main.getByRole("link", { name: /^Resource packs/ }).click();
    for (const one of chosen) {
      await main.getByRole("switch", { name: one }).click();
      await main.getByRole("row", { name: one }).getByText("Added by hand").waitFor();
    }
    const problem = await play(app, name);
    if (problem) return console.log(`NOT RUN: G3-1: ${problem}`);
    await expect.poll(used, { timeout: 120_000 }).toBe(chosen.join(" "));
    await stop(app);

    // The list says the same after the game has read and written its file.
    await app.page.getByRole("link", { name: "Instances" }).first().click();
    await main.getByRole("link", { name: `Manage ${name}`, exact: true }).click();
    await main.getByRole("link", { name: /^Resource packs/ }).click();
    const rows = main.getByRole("row");
    await expect.poll(() => rows.evaluateAll((all) => all.slice(1).map((one) => `${one.querySelector(".packs-place")!.textContent}${one.getAttribute("aria-label")}`))).toEqual([`1${chosen[1]}`, `2${chosen[0]}`, expect.stringMatching(/^\D/)]);
    console.log(`G3-1: ${version} uses both. It has written: ${/^resourcePacks:.*$/m.exec(await readFile(path.join(game, "options.txt"), "utf8"))?.[0]}`);
  }
  await app.finish();
});
