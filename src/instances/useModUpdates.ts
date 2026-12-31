import { useEffect, useState } from "react";
import { commands, type Instance, MODRINTH_HOLDS, type ModUpdates, type Task } from "../core/bindings";
import { lastEnding } from "../tasks/useTasks";

interface Known {
  /** Which mods that was found out for. */
  of: string;
  count: number;
  at: number;
}

/** What was found out about each instance, by its ID. It is there at once when the screen opens again. */
let known = new Map<string, Known>();
/** The questions that wait for an answer. The core reads every file of a mod for each. */
const waiting = new Map<string, ReturnType<typeof commands.modUpdates>>();

/** Forgets all of it. */
export function forgetModUpdates() {
  known = new Map();
  waiting.clear();
}

const countOf = ({ newer, left }: Pick<ModUpdates, "newer" | "left">) => newer.filter((project) => !left.includes(project)).length;

/** Takes over what the tab Mods has just been told, so that both say the same. */
export function tellModUpdates(id: string, updates: ModUpdates) {
  const before = known.get(id);
  if (before) known = new Map(known).set(id, { ...before, count: countOf(updates), at: Date.now() });
}

/** Asks about an instance, once at a time for the same mods, also when the screen is left and opened again meanwhile. */
async function ask(id: string, of: string) {
  const which = JSON.stringify([id, of]);
  const question = waiting.get(which) ?? commands.modUpdates(id, false);
  waiting.set(which, question);
  const answer = await question;
  // Whoever asked first writes it down.
  if (waiting.delete(which) && answer.status === "ok") known = new Map(known).set(id, { of, count: countOf(answer.data), at: Date.now() });
  return answer;
}

/**
 * How many mods of each instance have an update, by its ID, as far as somebody has said so about the mods that it has now.
 * A task of an instance may have changed its mods, so they are asked about again when one has ended.
 */
export function useModUpdates(instances: Instance[] | undefined, tasks: Task[]): Map<string, number> {
  const [found, setFound] = useState(() => known);
  const modded = (instances ?? []).filter(({ loader, mods }) => loader && mods > 0);
  const of = ({ id, game, loader, mods }: Instance) =>
    `${game.version} ${loader!.version} ${mods} ${lastEnding(tasks.filter(({ instance }) => instance?.id === id))}`;
  const wanted = modded.map((one): [string, string] => [one.id, of(one)]);
  const asked = JSON.stringify(wanted);
  useEffect(() => {
    let active = true;
    const look = async () => {
      // One after the other: the files of all of them are a lot to read.
      for (const [id, of] of JSON.parse(asked) as [string, string][]) {
        const before = known.get(id);
        if (before?.of === of && Date.now() - before.at < MODRINTH_HOLDS * 1000) continue;
        const answer = await ask(id, of);
        if (!active) return;
        setFound(known);
        // Without an answer nothing is said, and the next ones would get none either.
        if (answer.status === "error" && answer.error.code === "network") return;
      }
    };
    void look();
    return () => {
      active = false;
    };
  }, [asked]);
  // What was said about the mods from before an update is no longer true.
  return new Map(wanted.flatMap(([id, of]) => (found.get(id)?.of === of ? [[id, found.get(id)!.count]] : [])));
}
