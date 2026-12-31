import { useEffect, useState } from "react";
import { commands, type Instance } from "../core/bindings";

/** For so long the core gives the answer of Modrinth again. It reads every file of a mod for that each time. */
const FRESH = 5 * 60 * 1000;

/** What was found out about an instance, and for which mods, by its ID. It is there at once when the screen opens again. */
let known = new Map<string, { of: string; count: number; at: number }>();

/** Forgets all of it. */
export const forgetModUpdates = () => (known = new Map());

/** How many mods of each instance have an update, by its ID, as far as somebody has said so. `ending` is another value after each
 * task, because it may have changed the mods. */
export function useModUpdates(instances: Instance[] | undefined, ending: number): Map<string, number> {
  const [found, setFound] = useState(() => known);
  const modded = (instances ?? []).filter(({ loader, mods }) => loader && mods > 0);
  const asked = JSON.stringify(modded.map(({ id, game, loader, mods }) => [id, `${game.version} ${loader!.version} ${mods} ${ending}`]));
  useEffect(() => {
    let active = true;
    const look = async () => {
      // One after the other: the files of all of them are a lot to read.
      for (const [id, of] of JSON.parse(asked) as [string, string][]) {
        const before = known.get(id);
        if (before?.of === of && Date.now() - before.at < FRESH) continue;
        const answer = await commands.modUpdates(id, false);
        if (!active) return;
        // Without an answer nothing is said, and the next ones would get none either.
        if (answer.status === "error") {
          if (answer.error.code === "network") return;
          continue;
        }
        const { newer, left } = answer.data;
        const count = newer.filter((project) => !left.includes(project)).length;
        known = new Map(known).set(id, { of, count, at: Date.now() });
        setFound(known);
      }
    };
    void look();
    return () => {
      active = false;
    };
  }, [asked]);
  return new Map([...found].map(([id, { count }]) => [id, count]));
}
