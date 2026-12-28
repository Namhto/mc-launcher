import { readdir } from "node:fs/promises";
import { createServer, type IncomingHttpHeaders, type RequestListener } from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import { crc32, deflateSync } from "node:zlib";
import type { Page } from "playwright-core";
import { afterEach } from "vitest";

const cleanups: (() => void)[] = [];
afterEach(() => cleanups.splice(0).forEach((clean) => clean()));

/** A status with an object to send as JSON, or with a picture, and headers of its own. */
export type Reply = [number, object, Record<string, string>?];

/** Stands in for Microsoft and for Mojang: gives the answers in their order, and keeps what was sent and where to. Another
 * server passes on to `listener`. The list of the versions counts only with `hasVersions`, because the launcher asks for
 * it by itself after a sign-in. Fabric is never there, and what it is asked for does not count. */
export async function standIn(hasVersions = false) {
  const forms: URLSearchParams[] = [];
  const paths: string[] = [];
  const headers: IncomingHttpHeaders[] = [];
  const answers: Reply[] = [];
  const listener: RequestListener = (request, response) => {
    if ((!hasVersions && request.url === "/versions") || request.url!.startsWith("/fabric/")) return void response.writeHead(404).end();
    let body = "";
    request.on("data", (part) => (body += String(part)));
    request.on("end", () => {
      forms.push(new URLSearchParams(body));
      paths.push(request.url!.split("?")[0]!);
      headers.push(request.headers);
      const [status, answer, more] = answers.shift() ?? [404, {}];
      if (Buffer.isBuffer(answer)) response.writeHead(status, { "Content-Type": "image/png" }).end(answer);
      else response.writeHead(status, { "Content-Type": "application/json", ...more }).end(JSON.stringify(answer));
    });
  };
  const server = createServer(listener);
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  cleanups.push(() => server.close());
  const { port } = server.address() as AddressInfo;
  return { address: `http://127.0.0.1:${port}`, forms, paths, headers, answers, listener };
}

/** The picture of a skin with one value all over: a grey, or a place in the palette when it has one. */
function skin(value: number, palette?: Buffer) {
  const chunk = (name: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(name), data]);
    const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    length.writeUInt32BE(data.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([length, body, sum]);
  };
  const head = Buffer.from([0, 0, 0, 64, 0, 0, 0, 64, 8, palette ? 3 : 0, 0, 0, 0]);
  // Each row has the number of its filter in front.
  const rows = Buffer.concat(Array.from({ length: 64 }, () => Buffer.from([0, ...Array<number>(64).fill(value)])));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", head),
    ...(palette ? [chunk("PLTE", palette)] : []),
    chunk("IDAT", deflateSync(rows)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** A skin whose palette ends in the middle of a colour. */
export const brokenSkin: Reply = [200, skin(1, Buffer.alloc(5))];

const pass = (token: string): Reply => [
  200,
  { NotAfter: "2027-01-01T00:00:00Z", Token: token, DisplayClaims: { xui: [{ uhs: "4711" }] } },
];

/** What Xbox Live says to Microsoft's token. */
export const xboxLive = pass("marked-user");

/** The ID of the player, which no screen of the sign-in shows. */
export const PLAYER_ID = "986dec87b7ec47ff89ff033fdb95c4b5";

/** What the questions after Microsoft get when all is well. */
export const restOfTheWay: Reply[] = [
  xboxLive,
  pass("marked-xsts"),
  [200, { username: "x", access_token: "marked-minecraft", token_type: "Bearer", expires_in: 86400 }],
  [200, { items: [{ name: "product_minecraft", signature: "marked" }, { name: "game_minecraft" }], keyId: "1" }],
  [
    200,
    {
      id: PLAYER_ID,
      name: "PixelMarten",
      skins: [{ id: "1", state: "ACTIVE", url: "http://textures.minecraft.net/texture/1a4af718", variant: "CLASSIC" }],
      capes: [],
    },
  ],
  [200, skin(0x77)],
];

/** What Microsoft says to the token that was kept, before the rest of the way. */
export const renewed: Reply = [
  200,
  { access_token: "marked-access-2", refresh_token: "marked-refresh-2", expires_in: 3600 },
];

/** Begins to sign the player in with a code, on the screen that is open. */
export async function beginSignInWithCode(page: Page, microsoft: { answers: Reply[] }) {
  microsoft.answers.push(
    [200, { device_code: "marked-device", user_code: "ABCD2345", verification_uri: "https://a.example", expires_in: 900 }],
    [200, { access_token: "marked-access", refresh_token: "marked-refresh", expires_in: 3600 }],
    ...restOfTheWay,
  );
  await page.getByRole("button", { name: "Use a code on another device" }).click();
}

/** Signs the player in with a code. The first time there is a game to go on to, and then the window goes on by itself. */
export async function signInWithCode(page: Page, microsoft: { answers: Reply[] }) {
  await beginSignInWithCode(page, microsoft);
  await page.getByText("MC Launcher keeps you signed in").waitFor();
}

/** Where they are asked. */
export const pathsOfTheRest = ["/xbox", "/xsts", "/minecraft", "/licence", "/profile", "/texture/1a4af718"];

/** Every file in a folder, with its path. */
export async function files(folder: string) {
  const entries = await readdir(folder, { recursive: true, withFileTypes: true });
  return entries.filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
}
