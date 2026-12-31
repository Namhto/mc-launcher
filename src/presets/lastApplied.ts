import { useEffect } from "react";
import type { Task } from "../core/bindings";
import { isGoing } from "../tasks/going";

/** The task that applies a preset, begun on the screen for it. */
interface Applied {
  task: number;
  instance: string;
  preset: string;
}

/** The last one. The player can leave the screen meanwhile, and what came of it is said in the mods of the instance. */
let last: Applied | undefined;

export const setLastApplied = (applied: Applied | undefined) => void (last = applied);

export const lastApplied = () => last;

/** Whether a preset is on its way into an instance. */
export const isApplying = (tasks: Task[], instance: string) => tasks.some((task) => task.instance?.id === instance && task.instance.work === "apply" && isGoing(task));

/** For a screen that says what came of it for one instance: it is said once. While it is still going on, the player can look and leave. */
export function useSaysTheLastApplied(instance: string, tasks: Task[]) {
  const isSaid = last?.instance === instance && tasks.some((task) => task.id === last?.task && !isGoing(task));
  useEffect(() => {
    if (isSaid) return () => setLastApplied(undefined);
  }, [isSaid]);
}
