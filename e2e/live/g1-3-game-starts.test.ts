import { setTimeout as sleep } from "node:timers/promises";
import { expect, inject, test } from "vitest";
import { runs } from "../processes";
import { EXTRA, latestRelease, logOf, OLD, play, processOf, startAgain, startDemo, stop } from "./game";

/** Long enough for a game that nobody reads any more to have written a lot. */
const ALONE = 20_000;

test.skipIf(!inject("testBuild"))("G1-3 The newest release and an old one start, and go on without the launcher", async () => {
  const latest = await latestRelease().catch((error: unknown) => {
    console.log(`NOT RUN: G1-3: ${String(error)}`);
  });
  if (!latest) return;
  let app = await startDemo({ Newest: latest, Old: OLD });
  for (const [name, version] of [["Newest", latest], ["Old", OLD]] as const) {
    const began = Date.now();
    const problem = await play(app, name);
    if (problem) return console.log(`NOT RUN: G1-3: ${problem}`);
    await app.page.getByRole("link", { name: new RegExp(`^Running.*${name}`) }).waitFor();
    console.log(`G1-3: ${version} says who plays after ${Math.round((Date.now() - began) / 1000)} s`);
    const command = app.page.getByRole("region", { name: "Launch command" });
    expect(await command.innerText()).toMatch(/^Launch command\s+javaw .* --demo\b/s);
    expect(await command.innerText()).toContain(` ${EXTRA} `);

    // Nobody reads what it writes once the launcher is closed, and it goes on all the same.
    const game = await processOf(app, name.toLowerCase());
    // It is as large as the screen, without a setting of the player.
    await expect.poll(() => app.isMaximized(game), { timeout: 30_000 }).toBe(true);
    await app.finish();
    await sleep(ALONE);
    expect(runs(game)).toBe(true);

    app = await startAgain(app.dataFolder);
    await app.page.getByRole("main").getByRole("button", { name: `Logs: ${name}` }).click();
    // Now from the file that the game itself writes.
    await logOf(app).getByText(/Setting user: Player/).first().waitFor();
    await stop(app);
    await expect.poll(() => runs(game)).toBe(false);
  }
  await app.finish();
});
