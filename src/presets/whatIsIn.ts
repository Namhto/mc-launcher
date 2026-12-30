import type { PresetSeen } from "../core/bindings";
import { say } from "../text/say";
import { hasJava } from "./PresetJava";

/** Whether an instance needs Fabric for a preset. */
export const hasMods = ({ entries }: PresetSeen) => entries.some(({ kind }) => kind === "mod");

/** How many mods and data packs a preset has, each kind for itself. */
export function kindsIn({ entries, java }: PresetSeen): string[] {
  const packs = entries.filter(({ kind }) => kind === "datapack").length;
  const mods = entries.length - packs;
  if (mods + packs === 0) return [hasJava(java) ? say("presets.only-java") : say("presets.no-entries")];
  return [...(mods ? [say("presets.mods", { count: mods })] : []), ...(packs ? [say("presets.packs", { count: packs })] : [])];
}

/** The same within a sentence, such as "12 mods, 1 data pack". */
export const whatIsIn = (preset: PresetSeen) => kindsIn(preset).join(", ");
