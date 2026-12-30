import { execFileSync } from "node:child_process";
import { readdir } from "node:fs/promises";
import path from "node:path";

/** The newest version of the game for which a project of Modrinth has a release with Fabric. */
export async function newestFor(project: string): Promise<string> {
  const answer = await fetch(`https://api.modrinth.com/v2/project/${project}/version?loaders=["fabric"]`);
  if (!answer.ok) throw new Error(`Modrinth answered ${answer.status}`);
  const builds = (await answer.json()) as { version_type: string; game_versions: string[] }[];
  // A build for an older game can come out after one for a newer.
  const named = builds.filter(({ version_type }) => version_type === "release").flatMap((build) => build.game_versions);
  const releases = named.filter((version) => /^[\d.]+$/.test(version));
  return releases.sort((a, b) => a.localeCompare(b, "en", { numeric: true })).at(-1)!;
}

/** What each mod in a folder says about itself. */
export async function modsIn(folder: string) {
  return (await readdir(folder)).map((file) => {
    // Node reads no archives, and Windows has a tar that does.
    const text = execFileSync("C:/Windows/System32/tar.exe", ["-xOf", path.join(folder, file), "fabric.mod.json"], { encoding: "utf8" });
    // Some have line breaks within their texts, which JSON does not allow.
    const { id, version } = JSON.parse(text.replace(/[\r\n\t]/g, " ")) as { id: string; version: string };
    return { file, id, version };
  });
}
