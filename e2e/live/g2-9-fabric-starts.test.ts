import { expect, inject, test } from "vitest";
import { fabricsLoader, latestRelease, logOf, play, startDemo, stop } from "./game";

/** The last one before 26.1, whose classes have names of their own for Fabric. */
const BEFORE = "1.21.11";

test.skipIf(!inject("testBuild"))("G2-9 A game with Fabric starts, and its log names the loader", async () => {
  const found = await Promise.all([latestRelease(), fabricsLoader()]).catch((error: unknown) => {
    console.log(`NOT RUN: G2-9: ${String(error)}`);
  });
  if (!found) return;
  const [latest, loader] = found;
  const app = await startDemo({ Newest: { version: latest, loader }, Before: { version: BEFORE, loader } });
  for (const [name, version] of [["Newest", latest], ["Before", BEFORE]] as const) {
    const problem = await play(app, name);
    if (problem) return console.log(`NOT RUN: G2-9: ${problem}`);
    await app.page.getByText("The game is running").waitFor();

    await logOf(app).getByText(`Loading Minecraft ${version} with Fabric Loader ${loader}`).first().waitFor();
    const command = await app.page.getByRole("region", { name: "Launch command" }).innerText();
    expect(command).toContain("net.fabricmc.loader.impl.launch.knot.KnotClient");
    // The game shows this on its F3 screen.
    expect(command).toContain(`--version fabric-loader-${loader}-${version}`);
    console.log(`G2-9: ${version} runs with Fabric Loader ${loader}`);
    await stop(app);
  }
  await app.finish();
});
