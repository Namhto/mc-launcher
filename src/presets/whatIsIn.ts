import type { EntrySeen, PresetSeen } from "../core/bindings";
import type { PresetPart } from "../shell/route";
import { say } from "../text/say";
import { inWords } from "../parts/Memory";
import { hasJava } from "./PresetJava";
import { entriesOn, SHELVES } from "./shelves";

/** Whether an instance needs Fabric for a preset. */
export const hasMods = ({ entries }: PresetSeen) => entries.some(({ kind }) => kind === "mod");

/** Whether it brings something into an instance that is a file there. */
export const bringsFiles = ({ entries }: PresetSeen) => entries.some(({ kind }) => kind !== "datapack");

/** Whether there is anything in it that an instance can get. */
export const isFilled = ({ entries, java }: PresetSeen) => entries.length > 0 || hasJava(java);

/** The first part that shows something of it, on its own screen and in an instance that has it. */
export const partFor = (preset: PresetSeen): PresetPart => SHELVES.find((shelf) => entriesOn(shelf, preset).length > 0) ?? "settings";

/** How many mods and packs a preset has, each kind for itself. */
export function kindsIn({ entries, java }: PresetSeen): string[] {
  if (entries.length === 0) return [hasJava(java) ? say("presets.only-java") : say("presets.no-entries")];
  /** These in words, when there are any. */
  const some = (of: EntrySeen["kind"], words: (values: { count: number }) => string) => {
    const count = entries.filter(({ kind }) => kind === of).length;
    return count > 0 ? [words({ count })] : [];
  };
  return [
    ...some("mod", (values) => say("presets.mods", values)),
    ...some("resourcepack", (values) => say("presets.resource-packs", values)),
    ...some("shaderpack", (values) => say("presets.shader-packs", values)),
    ...some("datapack", (values) => say("presets.packs", values)),
  ];
}

/** The same for a row of the list, which says the memory as well. */
export const inRow = (preset: PresetSeen) => {
  const { memoryMb } = preset.java;
  return [...kindsIn(preset), ...(memoryMb != null ? [say("presets.java.memory", { size: inWords(memoryMb) })] : [])].join(" · ");
};

/** The same within a sentence, such as "12 mods, 1 data pack". */
export const whatIsIn = (preset: PresetSeen) => kindsIn(preset).join(", ");
