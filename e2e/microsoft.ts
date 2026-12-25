import { readdir } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";
import { afterEach } from "vitest";

const cleanups: (() => void)[] = [];
afterEach(() => cleanups.splice(0).forEach((clean) => clean()));

/** Stands in for Microsoft: gives the answers in their order, and keeps what was sent and where to. */
export async function standIn() {
  const forms: URLSearchParams[] = [];
  const paths: string[] = [];
  const answers: [number, object][] = [];
  const server = createServer((request, response) => {
    let body = "";
    request.on("data", (part) => (body += String(part)));
    request.on("end", () => {
      forms.push(new URLSearchParams(body));
      paths.push(request.url!);
      const [status, answer] = answers.shift() ?? [404, {}];
      response.writeHead(status, { "Content-Type": "application/json" }).end(JSON.stringify(answer));
    });
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  cleanups.push(() => server.close());
  const { port } = server.address() as AddressInfo;
  return { address: `http://127.0.0.1:${port}`, forms, paths, answers };
}

const pass = (token: string): [number, object] => [
  200,
  { NotAfter: "2027-01-01T00:00:00Z", Token: token, DisplayClaims: { xui: [{ uhs: "4711" }] } },
];

/** What Xbox Live says to Microsoft's token. */
export const xboxLive = pass("marked-user");

/** What the three questions after Microsoft get when all is well. */
export const restOfTheWay: [number, object][] = [
  xboxLive,
  pass("marked-xsts"),
  [200, { username: "x", access_token: "marked-minecraft", token_type: "Bearer", expires_in: 86400 }],
];

/** Every file in a folder, with its path. */
export async function files(folder: string) {
  const entries = await readdir(folder, { recursive: true, withFileTypes: true });
  return entries.filter((entry) => entry.isFile()).map((entry) => path.join(entry.parentPath, entry.name));
}
