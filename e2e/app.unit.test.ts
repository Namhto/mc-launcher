// @vitest-environment node
import { mkdir, mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, test } from "vitest";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { removeCredentials, removeOldFolders, startApp } from "./app";

test("nothing but the entries of a scenario is taken out of the credential store", async () => {
  // A name that no entry has, so that nothing is lost should the harness ever take it.
  await expect(removeCredentials("not-ours")).rejects.toThrow('not in "not-ours"');
  // Such an app does not even start.
  await expect(startApp("nowhere.exe", "data")).rejects.toThrow("has to be in a folder");
  await expect(startApp("nowhere.exe", path.join(tmpdir(), "not-ours", "data"))).rejects.toThrow('not in "not-ours"');
});

test("only the folders of the harness are removed, and only after a day", async () => {
  const where = await mkdtemp(path.join(tmpdir(), "mc-launcher-unit-"));
  const run = promisify(execFile);
  const killed = `mc-launcher-e2e-unit${process.pid}`;
  try {
    await mkdir(path.join(where, killed, "data"), { recursive: true });
    await mkdir(path.join(where, "something-else"));
    // What a killed run has left in the credential store goes with its folder.
    await run("cmdkey", [`/generic:one.${killed}`, "/user:one", "/pass:nothing"]);

    await removeOldFolders(where, Date.now() + 23 * 60 * 60 * 1000);
    expect(await readdir(where)).toEqual([killed, "something-else"]);
    expect((await run("cmdkey", ["/list"])).stdout).toContain(`one.${killed}`);

    await removeOldFolders(where, Date.now() + 25 * 60 * 60 * 1000);
    expect(await readdir(where)).toEqual(["something-else"]);
    expect((await run("cmdkey", ["/list"])).stdout).not.toContain(`one.${killed}`);
  } finally {
    await run("cmdkey", [`/delete:one.${killed}`]).catch(() => undefined);
    await rm(where, { recursive: true, force: true });
  }
  // It starts several programs, which takes long on a busy computer.
}, 60_000);

test("a scenario that also runs with a release opens nothing outside of the launcher", async () => {
  const names = (await readdir(import.meta.dirname)).filter((name) => name.endsWith(".test.ts") && !name.endsWith(".unit.test.ts"));
  expect(names).not.toEqual([]);
  // It takes `opensOutside`. A button whose name does not begin with "Open" is not noticed here.
  const wrong = await Promise.all(
    names.map(async (name) => {
      const text = await readFile(path.join(import.meta.dirname, name), "utf8");
      const isForReleases = /^test\(/m.test(text);
      return isForReleases && /browserFile|"Open .*\.click\(/.test(text) ? [name] : [];
    }),
  );
  expect(wrong.flat()).toEqual([]);
});
