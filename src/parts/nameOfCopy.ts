import { LONGEST_INSTANCE_NAME } from "../core/bindings";
import { say } from "../text/say";

/** A name for a copy that the core takes, also when the one of the original is long. Presets have the same limit. */
export function nameOfCopy(name: string): string {
  const room = LONGEST_INSTANCE_NAME - [...say("duplicate.name-of-copy", { name: "" })].length;
  return say("duplicate.name-of-copy", { name: [...name].slice(0, room).join("").trimEnd() });
}
