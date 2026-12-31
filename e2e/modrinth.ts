import { createHash } from "node:crypto";
import type { RequestListener } from "node:http";

/** The loader of the builds of each kind, unless a build names another one. */
const LOADERS = { mod: "fabric", resourcepack: "minecraft", shader: "iris" };

/** A mod or a pack as this Modrinth has it. */
export interface Mod {
  name: string;
  /** The ID of its project, for one that the launcher knows by it. */
  id?: string;
  /** A mod, unless it says something else. The files of the others are zip files. */
  kind?: keyof typeof LOADERS;
  category?: string;
  /** The others that it has. */
  categories?: string[];
  downloads?: number;
  /** How finished its builds are, each for one version of the game. A loader other than the usual one of its kind is named. */
  builds?: { stage?: "release" | "beta" | "alpha"; game?: string; loader?: string }[];
  /** The names of the mods that it needs, and of those that it does not run with. */
  needs?: string[];
  against?: string[];
  /** The same for its second build alone. */
  newerAgainst?: string[];
  /** Its file is another one than its build says, and as long. */
  isDamaged?: boolean;
  /** What its file is, for one that has to be a real mod. Without it the file is a text. */
  jar?: Buffer;
  /** The icon of its project. */
  icon?: Buffer;
  /** It has a second build for the same version of the game, which came later. */
  hasNewer?: boolean;
  /** What the file of that build is, when it is a real mod. */
  newerJar?: Buffer;
  /** A file from before, for another version of the game. Only who has it can ask about it. */
  older?: { jar: Buffer; game: string };
}

/** What is in the file of a mod. The files are on the stand-in as well. */
export const contentOf = (mod: Mod, isNewer = false) => `the ${isNewer ? "newer " : ""}file of ${mod.name}`;
/** The same, or the real mod. */
const fileOf = (mod: Mod, isNewer = false) => (isNewer && mod.newerJar) || mod.jar || Buffer.from(contentOf(mod, isNewer));
const damaged = (file: Buffer) => file.toString().toUpperCase();
const hash = (kind: string, content: Buffer) => createHash(kind).update(content).digest("hex");

/**
 * Stands in for Modrinth, as what `mojang` asks for the paths it does not know. It finds a mod by a word of its name
 * and, as Modrinth does, by a version of the game and a loader that any of its builds has. `busy` makes it answer
 * 429 for so many seconds, from the next question on.
 */
export function modrinth(mods: Mod[]) {
  const asked: URL[] = [];
  let quiet = 0;
  let until = 0;
  const id = (at: number) => mods[at]?.id ?? `mod${String(at).padStart(5, "0")}`;
  const builds = ({ builds = [{}], kind = "mod" }: Mod) =>
    builds.map(({ stage = "release", game = "1.1", loader = LOADERS[kind] }) => ({ stage, game, loader }));

  const iconOf = (at: number, host: string | undefined) => (mods[at]!.icon ? `http://${host}/modrinth/icons/${id(at)}` : null);

  const answers: RequestListener = (request, response) => {
    const url = new URL(request.url!, "http://modrinth");
    const path = url.pathname.replace(/^\/modrinth/, "");
    if (path === url.pathname) return void response.writeHead(404).end();
    asked.push(url);
    if (quiet > 0) {
      until = Date.now() + quiet * 1000;
      quiet = 0;
    }
    const left = Math.ceil((until - Date.now()) / 1000);
    if (left > 0) return void response.writeHead(429, { "Retry-After": left }).end();
    const send = (content: unknown) => void response.writeHead(200).end(JSON.stringify(content));

    if (path === "/search") {
      const facets = JSON.parse(url.searchParams.get("facets")!) as string[][];
      const facts = (mod: Mod, at: number) => [
        `project_type:${mod.kind ?? "mod"}`,
        `project_id:${id(at)}`,
        ...[mod.category, ...(mod.categories ?? [])].map((category) => `categories:${category}`),
        ...builds(mod).flatMap(({ game, loader }) => [`versions:${game}`, `categories:${loader}`]),
      ];
      const words = url.searchParams.get("query")!.toLowerCase();
      const found = mods
        .map((mod, at) => ({ mod, at }))
        .filter(({ mod, at }) => {
          const isSo = (one: string) => (one.includes("!=") ? !facts(mod, at).includes(one.replace("!=", ":")) : facts(mod, at).includes(one));
          return mod.name.toLowerCase().includes(words) && facets.every((group) => group.some(isSo));
        });
      if (url.searchParams.get("index") === "downloads") found.sort((one, other) => (other.mod.downloads ?? 0) - (one.mod.downloads ?? 0));
      const [skip, take] = ["offset", "limit"].map((name) => Number(url.searchParams.get(name))) as [number, number];
      const hits = found.slice(skip, skip + take).map(({ mod, at }) => ({
        project_id: id(at),
        slug: id(at),
        title: mod.name,
        description: `What ${mod.name} does.`,
        icon_url: iconOf(at, request.headers.host),
        downloads: mod.downloads ?? 0,
        categories: [LOADERS[mod.kind ?? "mod"], mod.category, ...(mod.categories ?? [])].filter(Boolean),
      }));
      return send({ hits, total_hits: found.length });
    }
    const buildsOf = (at: number, isWanted: (one: { game: string; loader: string }) => boolean, isNewer = false) => {
      const mod = mods[at]!;
      const content = fileOf(mod, isNewer);
      const newer = isNewer ? "-2" : "";
      const others = (names: string[] = [], dependency_type: string) =>
        names.map((name) => ({ project_id: id(mods.findIndex((other) => other.name === name)), dependency_type }));
      return builds(mod)
        .filter(isWanted)
        .map(({ stage, game }, number) => ({
          id: `build${at}x${number}${isNewer ? "newer" : ""}`,
          project_id: id(at),
          version_number: `${isNewer ? 2 : 1}.${number}`,
          version_type: stage,
          date_published: isNewer ? "2026-12-20T10:00:00Z" : "2026-12-01T10:00:00Z",
          game_versions: [game],
          dependencies: [...others(mod.needs, "required"), ...others(mod.against, "incompatible"), ...others(isNewer ? mod.newerAgainst : [], "incompatible")],
          files: [
            {
              url: `http://${request.headers.host}/modrinth/files/${id(at)}${newer}.jar`,
              filename: `${mod.name.toLowerCase().replaceAll(" ", "-")}${newer}.${mod.kind ? "zip" : "jar"}`,
              size: content.length,
              hashes: { sha1: hash("sha1", content), sha512: hash("sha512", content) },
            },
          ],
        }));
    };
    if (path === "/version_files" || path === "/version_files/update") {
      let question = "";
      request.on("data", (part) => (question += String(part)));
      request.on("end", () => {
        const { hashes } = JSON.parse(question) as { hashes: string[] };
        const isForUpdate = path.endsWith("/update");
        const known = mods
          .flatMap((mod, at) => [false, true].map((isNewer) => ({ sha512: hash("sha512", fileOf(mod, isNewer)), at, isNewer })))
          .filter(({ sha512 }) => hashes.includes(sha512));
        const answer = ({ at, isNewer }: (typeof known)[number]) => buildsOf(at, () => true, isForUpdate ? mods[at]!.hasNewer : isNewer)[0];
        const older = mods.flatMap(({ older }, at) => {
          const sha512 = older && hash("sha512", older.jar);
          if (!older || !sha512 || !hashes.includes(sha512)) return [];
          const now = buildsOf(at, () => true)[0]!;
          const file = { ...now.files[0], size: older.jar.length, hashes: { sha1: hash("sha1", older.jar), sha512 } };
          return [[sha512, isForUpdate ? now : { ...now, id: `${now.id}older`, game_versions: [older.game], files: [file] }] as const];
        });
        send(Object.fromEntries([...known.map((one) => [one.sha512, answer(one)] as const), ...older]));
      });
      return;
    }
    if (path === "/projects") {
      const ids = JSON.parse(url.searchParams.get("ids")!) as string[];
      const found = mods.map((mod, at) => ({ id: id(at), slug: id(at), title: mod.name, description: "", downloads: 0, icon_url: iconOf(at, request.headers.host) }));
      return send(found.filter((one) => ids.includes(one.id)));
    }
    const icon = mods.find((_, at) => path === `/icons/${id(at)}`)?.icon;
    if (icon) return void response.writeHead(200).end(icon);
    const newerAt = mods.findIndex((_, at) => path === `/files/${id(at)}-2.jar`);
    if (newerAt >= 0) {
      const mod = mods[newerAt]!;
      const content = fileOf(mod, true);
      return void response.writeHead(200).end(mod.isDamaged ? damaged(content) : content);
    }
    const at = mods.findIndex((_, at) => [`/project/${id(at)}`, `/project/${id(at)}/version`, `/files/${id(at)}.jar`].includes(path));
    if (at < 0) return void response.writeHead(404).end();
    if (path.startsWith("/files/")) return void response.writeHead(200).end(mods[at]!.isDamaged ? damaged(fileOf(mods[at]!)) : fileOf(mods[at]!));
    if (!path.endsWith("/version")) {
      const { name, downloads = 0 } = mods[at]!;
      return send({ id: id(at), slug: id(at), title: name, description: "", downloads, game_versions: [], updated: "2026-12-01T10:00:00Z" });
    }
    // Without a list every one is wanted.
    const isIn = (name: string, one: string) => (JSON.parse(url.searchParams.get(name) ?? "null") as string[] | null)?.includes(one) ?? true;
    const isWanted = ({ game, loader }: { game: string; loader: string }) => isIn("game_versions", game) && isIn("loaders", loader);
    send([...(mods[at]!.hasNewer ? buildsOf(at, isWanted, true) : []), ...buildsOf(at, isWanted)]);
  };
  return { answers, asked, busy: (seconds: number) => void (quiet = seconds) };
}
