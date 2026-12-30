import type { PresetSeen } from "../core/bindings";
import { say } from "../text/say";
import { hasJava } from "./PresetJava";

/** How many mods and data packs a preset has, such as "12 mods, 1 data pack". */
export function whatIsIn({ entries, java }: PresetSeen): string {
  const packs = entries.filter(({ kind }) => kind === "datapack").length;
  const mods = entries.length - packs;
  const counted = [...(mods ? [say("presets.mods", { count: mods })] : []), ...(packs ? [say("presets.packs", { count: packs })] : [])];
  return counted.join(", ") || (hasJava(java) ? say("presets.only-java") : say("presets.no-entries"));
}
