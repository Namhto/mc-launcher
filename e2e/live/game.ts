import { mkdir, readdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { inject } from "vitest";
import { type App, startApp } from "../app";
import type { ErrorCode, Launch } from "../../src/core/bindings";

/** These say that Mojang gave no answer, which says nothing about the launcher. */
const NO_ANSWER: ErrorCode[] = ["network", "unavailable"];

/** The version of these scenarios that is small, and the one whose log has the token in it. */
export const OLD = "1.8.9";

/** Of the hidden desktop the sound is heard, so the game has none. */
const SILENCE = "soundCategory_master:0.0\nsoundCategory_music:0.0\nsound:0.0\nmusic:0.0\n";

/**
 * Starts the app in a data folder that stays between the runs, so that the game is fetched once. Its
 * instances are gone each time. It has a space and an accent in its path, as the folder of a user can have. It
 * starts the demo of the game, which needs no account. An instance is a version of the game, or one with a version of
 * Fabric's loader.
 */
export async function startDemo(instances: Record<string, string | { version: string; loader: string }>, more: Record<string, string> = {}): Promise<App> {
  const dataFolder = path.resolve(import.meta.dirname, "../../target/live/mc-launcher-e2e-live/données du jeu");
  await rm(path.join(dataFolder, "instances"), { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  for (const [name, played] of Object.entries(instances)) {
    const { version, loader } = typeof played === "string" ? { version: played } : played;
    const game = path.join(dataFolder, "instances", name.toLowerCase(), ".minecraft");
    await mkdir(game, { recursive: true });
    await writeFile(path.join(game, "options.txt"), SILENCE);
    const content = { schema: 1, name, game: { version, type: "release" }, loader: loader && { kind: "fabric", version: loader } };
    await writeFile(path.join(game, "..", "instance.json"), JSON.stringify(content));
  }
  return startAgain(dataFolder, more);
}

export const startAgain = (dataFolder: string, more: Record<string, string> = {}) =>
  startApp(inject("executable"), dataFolder, { MC_LAUNCHER_TEST_DEMO: "1", ...more });

/** The release that Mojang names as the latest. */
export async function latestRelease(): Promise<string> {
  const answer = await fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json");
  return ((await answer.json()) as { latest: { release: string } }).latest.release;
}

/** The newest version of its loader that Fabric recommends. */
export async function fabricsLoader(): Promise<string> {
  const answer = await fetch("https://meta.fabricmc.net/v2/versions/loader");
  const loaders = (await answer.json()) as { version: string; stable: boolean }[];
  return loaders.find(({ stable }) => stable)!.version;
}

/** The part of the screen that has the log. */
export const logOf = ({ page }: App) => page.getByRole("main").getByRole("region", { name: "Game log" });

/**
 * Presses Play on the card of an instance and waits until the game has written the name of its player into
 * its log, which it does long after Java has started. Gives why Mojang could not be reached, if so.
 */
export async function play(app: App, name: string): Promise<string | undefined> {
  const { page } = app;
  const main = page.getByRole("main");
  await page.getByRole("link", { name: "Instances" }).first().click();
  await main.getByRole("button", { name: `Play ${name}` }).click();
  // The button leads to the logs from the first moment on.
  await main.getByRole("button", { name: new RegExp(`${name}.*logs|Logs: ${name}`, "i") }).click();
  const said = logOf(app).getByText(/Setting user: Player/).first();
  const failed = main.locator(".launch-step-failed");
  await said.or(failed).first().waitFor({ timeout: 1_500_000 });
  if ((await failed.count()) === 0) return undefined;
  const error = await page.evaluate(async (instance) => {
    const core = window as unknown as { __TAURI_INTERNALS__: { invoke(command: string, args: unknown): Promise<Launch> } };
    const launch = await core.__TAURI_INTERNALS__.invoke("launch_of", { instance });
    return launch.steps.map(({ state }) => (state.type === "failed" ? state.error : undefined)).find(Boolean);
  }, name.toLowerCase());
  if (error && NO_ANSWER.includes(error.code)) return error.message;
  throw new Error(`The game did not start: ${error?.message}`);
}

/** The process of the game of an instance. */
export async function processOf({ dataFolder }: App, id: string): Promise<number> {
  const file = path.join(dataFolder, "instances", id, "running.json");
  return (JSON.parse(await readFile(file, "utf8")) as { process: number }).process;
}

/** Every file in a folder, by its path in there. */
export async function filesIn(folder: string): Promise<string[]> {
  const entries = await readdir(folder, { recursive: true, withFileTypes: true });
  return entries.filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
}

/** Stops the game that runs, on the screen of its instance. */
export async function stop({ page }: App) {
  await page.getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Stop game" }).click();
  await page.getByRole("button", { name: /^Play / }).waitFor();
}
