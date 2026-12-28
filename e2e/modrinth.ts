import type { RequestListener } from "node:http";

/** A mod as this Modrinth has it. */
export interface Mod {
  name: string;
  category?: string;
  downloads?: number;
  /** How finished its builds are, each for one version of the game. A loader other than Fabric is named. */
  builds?: { stage?: "release" | "beta" | "alpha"; game?: string; loader?: string }[];
}

/**
 * Stands in for Modrinth, as what `mojang` asks for the paths it does not know. It finds a mod by a word of its name
 * and, as Modrinth does, by a version of the game and a loader that any of its builds has. `busy` makes it answer
 * 429 for so many seconds, from the next question on.
 */
export function modrinth(mods: Mod[]) {
  const asked: URL[] = [];
  let quiet = 0;
  let until = 0;
  const id = (at: number) => `mod${String(at).padStart(5, "0")}`;
  const builds = ({ builds = [{}] }: Mod) =>
    builds.map(({ stage = "release", game = "1.1", loader = "fabric" }) => ({ stage, game, loader }));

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
      const facts = (mod: Mod) => [
        "project_type:mod",
        `categories:${mod.category}`,
        ...builds(mod).flatMap(({ game, loader }) => [`versions:${game}`, `categories:${loader}`]),
      ];
      const words = url.searchParams.get("query")!.toLowerCase();
      const found = mods
        .map((mod, at) => ({ mod, at }))
        .filter(({ mod }) => mod.name.toLowerCase().includes(words) && facets.every((group) => group.some((one) => facts(mod).includes(one))));
      if (url.searchParams.get("index") === "downloads") found.sort((one, other) => (other.mod.downloads ?? 0) - (one.mod.downloads ?? 0));
      const [skip, take] = ["offset", "limit"].map((name) => Number(url.searchParams.get(name))) as [number, number];
      const hits = found.slice(skip, skip + take).map(({ mod, at }) => ({
        project_id: id(at),
        slug: id(at),
        title: mod.name,
        description: `What ${mod.name} does.`,
        icon_url: "https://cdn.modrinth.com/data/icon.png",
        downloads: mod.downloads ?? 0,
        categories: ["fabric", mod.category].filter(Boolean),
      }));
      return send({ hits, total_hits: found.length });
    }
    const at = mods.findIndex((_, at) => path === `/project/${id(at)}/version`);
    if (at < 0) return void response.writeHead(404).end();
    const wanted = (name: string) => JSON.parse(url.searchParams.get(name)!) as string[];
    const fitting = builds(mods[at]!).filter(({ game, loader }) => wanted("game_versions").includes(game) && wanted("loaders").includes(loader));
    send(
      fitting.map(({ stage, game }, number) => ({
        id: `build${number}`,
        project_id: id(at),
        version_number: `1.${number}`,
        version_type: stage,
        date_published: "2026-12-01T10:00:00Z",
        game_versions: [game],
        files: [
          {
            url: `http://127.0.0.1/${id(at)}.jar`,
            filename: `${id(at)}.jar`,
            size: 1,
            hashes: { sha1: "0".repeat(40), sha512: "0".repeat(128) },
          },
        ],
      })),
    );
  };
  return { answers, asked, busy: (seconds: number) => void (quiet = seconds) };
}
