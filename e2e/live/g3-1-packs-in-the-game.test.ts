import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { archive } from "../mods";
import { latestRelease, OLD, play, startDemo, stop } from "./game";

/** The first version whose list says of a pack that it is a file. */
const FIRST = "1.13";

const pack = (description: string, formats: object) => archive([["pack.mcmeta", Buffer.from(JSON.stringify({ pack: { description, ...formats } }))]]);

/** What a pack says that is made for every version from 1.20 on. The versions before each want their own number. */
const NEW = { pack_format: 15, supported_formats: [15, 9999], min_format: 15, max_format: 9999 };

/** No version has this format any more, so each game leaves such a pack out unless the player has agreed to it. */
const GONE = { pack_format: 2 };

test.skipIf(!inject("testBuild"))("G3-1 Each game uses the packs that are on in its instance, in their order, whatever version they are made for", async () => {
  const latest = await latestRelease().catch((error: unknown) => {
    console.log(`NOT RUN: G3-1: ${String(error)}`);
  });
  if (!latest) return;
  const app = await startDemo({ Newest: latest, First: FIRST, Old: OLD });
  const main = app.page.getByRole("main");
  const toThePacks = async (name: string) => {
    await app.page.getByRole("link", { name: "Instances" }).first().click();
    await main.getByRole("link", { name: `Manage ${name}`, exact: true }).click();
    await main.getByRole("link", { name: /^Resource packs/ }).click();
  };
  /** The packs that are turned on in each, one after the other. The last one wins. Bricks is made for the version. */
  const all = [
    { name: "Newest", version: latest, chosen: ["Bricks", "Apples"], own: NEW, hint: "Too old" },
    { name: "First", version: FIRST, chosen: ["Clouds", "Bricks"], own: { pack_format: 4 }, hint: "Too old" },
    { name: "Old", version: OLD, chosen: ["Bricks", "Clouds"], own: { pack_format: 1 }, hint: "For a newer version" },
  ];
  for (const { name, version, chosen, own, hint } of all) {
    const game = path.join(app.dataFolder, "instances", name.toLowerCase(), ".minecraft");
    await mkdir(path.join(game, "resourcepacks"), { recursive: true });
    for (const one of ["Apples", "Bricks", "Clouds"]) await writeFile(path.join(game, "resourcepacks", `${one}.zip`), pack(one, one === "Bricks" ? own : GONE));
    const log = path.join(game, "logs", "latest.log");
    const logged = () => readFile(log, "utf8").catch(() => "");
    /** The packs in the order in which the game reads them, the one that wins last. */
    const used = async () => /Reloading ResourceManager: (.*)/.exec(await logged())?.[1]?.match(/(Apples|Bricks|Clouds)(?=\.zip)/g)?.join(" ");
    const start = async () => {
      await rm(log, { force: true });
      const problem = await play(app, name);
      if (problem) console.log(`NOT RUN: G3-1: ${problem}`);
      else await expect.poll(used, { timeout: 120_000 }).toBe(chosen.join(" "));
      return !problem;
    };

    /** What the tab says of a pack that is on. The others are made for another version, and are used all the same. */
    const says = (one: string) => main.getByRole("row", { name: one }).getByText(one === "Bricks" ? "Added by hand" : hint, { exact: true });

    await toThePacks(name);
    for (const one of chosen) {
      await main.getByRole("switch", { name: one }).click();
      await says(one).waitFor();
    }
    if (!(await start())) return;
    // The game has seen for itself that Bricks is made for it.
    expect((await logged()).includes("from incompatibility list because it's now compatible")).toBe(version !== OLD);
    // The newest one has written all of its options by now, the older ones do so only when the player changes one.
    const options = () => readFile(path.join(game, "options.txt"), "utf8");
    if (version === latest) await expect.poll(options, { timeout: 30_000 }).toMatch(/^fov:/m);
    await stop(app);

    await toThePacks(name);
    const rows = main.getByRole("row");
    await expect.poll(() => rows.evaluateAll((all) => all.slice(1).map((one) => `${one.querySelector(".packs-place")!.textContent}${one.getAttribute("aria-label")}`))).toEqual([`1${chosen[1]}`, `2${chosen[0]}`, expect.stringMatching(/^\D/)]);
    // The game is installed now, and says itself which format it takes.
    for (const one of chosen) await says(one).waitFor();
    console.log(`G3-1: ${version} uses both. The file says: ${/^resourcePacks:.*$/m.exec(await options())?.[0]}`);
    if (!(await start())) return;
    await stop(app);
  }
  await app.finish();
});
