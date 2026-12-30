import { useEffect, useState } from "react";
import type { Task } from "../core/bindings";
import { goToInstance } from "../shell/route";

/** The task of the copy that the player has just asked for. */
let last: number | undefined;

export const setLastCopy = (task: number) => void (last = task);

/** Opens the copy once it is made, for a player who waits on the screen that this is for and does nothing else there. */
export function useOpensTheCopy(tasks: Task[], isBusy: boolean) {
  const [copy, setCopy] = useState(() => last);
  useEffect(() => {
    last = undefined;
  }, []);
  // Whoever does something else meanwhile is not taken away from it.
  if (isBusy && copy !== undefined) setCopy(undefined);
  const task = tasks.find(({ id }) => id === copy);
  const made = task?.state.type === "finished" ? task.made : undefined;
  useEffect(() => {
    if (made) goToInstance(made);
  }, [made]);
}
