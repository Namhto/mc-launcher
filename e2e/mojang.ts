import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer, type RequestListener, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { afterEach, inject } from "vitest";

const cleanups: (() => void)[] = [];
afterEach(() => cleanups.splice(0).forEach((clean) => clean()));

const sha1 = (content: Buffer) => createHash("sha1").update(content).digest("hex");

/** Large enough that a part of it is a number the player reads. */
const CLIENT = Buffer.alloc(6 * 2 ** 20, "the game itself");

/** The version of its loader that Fabric recommends, and one from before. */
export const LOADER = "0.20.1";
export const OLDER_LOADER = "0.19.3";

/**
 * Stands in for Mojang with one version of the game, "1.1", and everything it needs, and for Fabric, which has two
 * loaders for it. `client` answers whoever asks for the game itself, the only large file, and `others` whatever
 * else is asked for. `releases` are more versions for its list, each with the day on which it came out.
 */
export async function mojang(others: RequestListener = (_, response) => void response.writeHead(404).end(), releases: Record<string, string> = {}) {
  const files = new Map<string, Buffer>();
  const send = (response: ServerResponse) => void response.writeHead(200, { "Content-Length": CLIENT.length }).end(CLIENT);
  /** From now on nothing below these paths is there. */
  const away = (...paths: string[]) => {
    for (const file of files.keys()) if (paths.some((path) => file.startsWith(path))) files.delete(file);
  };
  const stand = { address: "", client: send, send, away, size: CLIENT.length, content: CLIENT };
  const server = createServer((request, response) => {
    if (request.url === "/client.jar") return stand.client(response);
    const file = files.get(request.url!);
    if (file) response.writeHead(200, { "Content-Length": file.length }).end(file);
    else others(request, response);
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  cleanups.push(() => {
    server.close();
    server.closeAllConnections();
  });
  stand.address = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;

  /** Puts a file on the server, and gives what a description says of it. */
  const put = (at: string, content: Buffer | string | object) => {
    const file = Buffer.isBuffer(content) ? content : Buffer.from(typeof content === "string" ? content : JSON.stringify(content));
    files.set(at, file);
    return { url: stand.address + at, sha1: sha1(file), size: file.length };
  };
  const sound = Buffer.from("a sound");
  put(`/assets/${sha1(sound).slice(0, 2)}/${sha1(sound)}`, sound);
  const index = put("/index.json", { objects: { "sounds/click.ogg": { hash: sha1(sound), size: sound.length } } });
  const program = put("/java/program", await readFile(inject("java")));
  const list = put("/java/list.json", {
    files: { "bin/java.exe": { type: "file", executable: true, downloads: { raw: program } } },
  });
  put("/java", {
    "windows-x64": {
      "jre-legacy": [{ manifest: list, version: { name: "8u51", released: "2026-11-30T12:10:47+00:00" } }],
    },
  });
  const description = put("/1.1.json", {
    id: "1.1",
    type: "release",
    mainClass: "net.minecraft.client.main.Main",
    assetIndex: { ...index, id: "5" },
    downloads: { client: { url: `${stand.address}/client.jar`, sha1: sha1(CLIENT), size: CLIENT.length } },
    libraries: [],
    minecraftArguments: "--username ${auth_player_name} --version ${version_name} --accessToken ${auth_access_token}",
  });
  put("/versions", {
    latest: { release: "1.1" },
    versions: Object.entries({ "1.1": "2026-12-17", "1.0": "2026-12-17", ...releases }).map(([id, day]) => ({
      id,
      type: "release",
      releaseTime: `${day}T12:00:00+00:00`,
      url: description.url,
      sha1: description.sha1,
    })),
  });

  put("/fabric/game", [{ version: "1.1", stable: true }]);
  put("/fabric/loader", [LOADER, OLDER_LOADER].map((version) => ({ version, stable: version === LOADER })));
  // Fabric says how to check its libraries, but for the loader itself.
  const { sha1: hash, size } = put("/maven/net/fabricmc/tiny-remapper/1/tiny-remapper-1.jar", "a library");
  const url = `${stand.address}/maven/`;
  for (const version of [LOADER, OLDER_LOADER]) {
    const loader = `/maven/net/fabricmc/fabric-loader/${version}/fabric-loader-${version}.jar`;
    put(`${loader}.sha1`, put(loader, "the loader").sha1);
    put(`/fabric/loader/1.1/${version}/profile/json`, {
      id: `fabric-loader-${version}-1.1`,
      inheritsFrom: "1.1",
      type: "release",
      mainClass: "net.fabricmc.loader.impl.launch.knot.KnotClient",
      libraries: [
        { name: "net.fabricmc:tiny-remapper:1", url, sha1: hash, size },
        { name: `net.fabricmc:fabric-loader:${version}`, url },
      ],
    });
  }
  return stand;
}
