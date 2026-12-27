import type { Game } from "../core/bindings";
import { say } from "../text/say";

/** What kind of version an instance plays. A release is the usual case, and nothing is said of it. */
export function kindOf({ type }: Game): string {
  return { release: "", snapshot: say("versions.kind.snapshot"), old: say("versions.kind.old") }[type];
}
