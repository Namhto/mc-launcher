// @vitest-environment node
import { mkdir, mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, test } from "vitest";
import { removeOldFolders } from "./app";

test("only the folders of the harness are removed, and only after a day", async () => {
  const where = await mkdtemp(path.join(tmpdir(), "mc-launcher-unit-"));
  try {
    await mkdir(path.join(where, "mc-launcher-e2e-abc", "data"), { recursive: true });
    await mkdir(path.join(where, "something-else"));

    await removeOldFolders(where, Date.now() + 23 * 60 * 60 * 1000);
    expect(await readdir(where)).toEqual(["mc-launcher-e2e-abc", "something-else"]);

    await removeOldFolders(where, Date.now() + 25 * 60 * 60 * 1000);
    expect(await readdir(where)).toEqual(["something-else"]);
  } finally {
    await rm(where, { recursive: true, force: true });
  }
});
