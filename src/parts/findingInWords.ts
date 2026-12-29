import type { FaultyMod, ModFinding } from "../core/bindings";
import { say } from "../text/say";

export const namesOf = (mods: FaultyMod[]) => mods.map(({ name }) => name).join(", ");

/** What does not fit, in a sentence. */
export function findingInWords({ problem, other, mods, off }: ModFinding): string {
  const [first, second] = mods;
  const name = first?.name ?? "";
  switch (problem) {
    case "missing":
      return say(off ? "findings.off" : "findings.missing", { name: other, names: namesOf(mods) });
    case "otherBuild":
      return say("findings.other-build", { name, other });
    case "together":
      return say("findings.together", { name, other });
    case "otherGame":
      return say("findings.other-game", { name, version: other });
    case "otherLoader":
      return say("findings.other-loader", { name, version: other });
    case "sameId":
      return say("findings.same", { name, other });
    case "twice":
      if (!first?.version || !second?.version || first.version === second.version) return say("findings.twice", { name });
      return say("findings.twice-versions", { name, version: first.version, other: second.version });
  }
}
