import { useEffect, useState } from "react";
import type { Task } from "../core/bindings";
import { goToInstance } from "../shell/route";

/** The task of the copy that the player has just asked for. */
let last: number | undefined;

export const setLastCopy = (task: number) => void (last = task);

const DOES_SOMETHING = ["pointerdown", "keydown", "click"] as const;

/** Opens the copy once it is made, for a player who waits on the screen that this is for. */
export function useOpensTheCopy(tasks: Task[]) {
  const [copy, setCopy] = useState(() => last);
  useEffect(() => {
    last = undefined;
    // Whoever does anything else meanwhile is not taken away from it.
    const forget = () => setCopy(undefined);
    for (const what of DOES_SOMETHING) window.addEventListener(what, forget, true);
    return () => {
      for (const what of DOES_SOMETHING) window.removeEventListener(what, forget, true);
    };
  }, []);
  const task = tasks.find(({ id }) => id === copy);
  const made = task?.state.type === "finished" ? task.made : undefined;
  useEffect(() => {
    if (made) goToInstance(made);
  }, [made]);
}
