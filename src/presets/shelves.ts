import type { EntrySeen, PackKind, PresetSeen } from "../core/bindings";
import type { PresetShelf } from "../shell/route";
import { say } from "../text/say";

/** The tabs of a preset that hold what it brings, from left to right. */
export const SHELVES = ["mods", "resource-packs", "shader-packs"] as const satisfies PresetShelf[];

interface AboutShelf {
  /** What stands on it. The data packs are among the mods until they have a tab of their own (E23-1). */
  kinds: EntrySeen["kind"][];
  /** Which packs they are. Nothing for the mods, whose order says nothing. */
  packs?: PackKind;
  title: () => string;
  /** What the list is for whoever does not see it. */
  list: () => string;
  /** The name of the first column. */
  column: () => string;
  /** What an empty one says. */
  none: () => string;
  /** The way to more of them. */
  add: () => string;
}

export const ABOUT_SHELF: Record<PresetShelf, AboutShelf> = {
  mods: {
    kinds: ["mod", "datapack"],
    title: () => say("instance-mods.title"),
    list: () => say("presets.entries"),
    column: () => say("presets.mod"),
    none: () => say("presets.empty"),
    add: () => say("mods.title"),
  },
  "resource-packs": {
    kinds: ["resourcepack"],
    packs: "resource",
    title: () => say("instance-packs.title"),
    list: () => say("presets.entries.resource"),
    column: () => say("instance-packs.pack"),
    none: () => say("presets.empty.resource"),
    add: () => say("instance-packs.browse"),
  },
  "shader-packs": {
    kinds: ["shaderpack"],
    packs: "shader",
    title: () => say("instance-shaders.title"),
    list: () => say("presets.entries.shader"),
    column: () => say("instance-packs.pack"),
    none: () => say("presets.empty.shader"),
    add: () => say("instance-packs.browse"),
  },
};

/** One project can be there as a mod and as a data pack. */
export const keyOf = ({ kind, project }: Pick<EntrySeen, "kind" | "project">) => `${kind} ${project}`;

/** What a preset has on one of them, in its order. */
export const entriesOn = (shelf: PresetShelf, { entries }: Pick<PresetSeen, "entries">) => entries.filter(({ kind }) => ABOUT_SHELF[shelf].kinds.includes(kind));

/** What an entry is called while nobody knows its name. */
export function unnamed(kind: EntrySeen["kind"]): string {
  if (kind === "datapack") return say("presets.unknown-pack");
  if (kind === "resourcepack") return say("presets.unknown-pack.resource");
  return say(kind === "shaderpack" ? "presets.unknown-pack.shader" : "presets.unknown-mod");
}
