import type { InstanceWork, Task } from "../core/bindings";
import { say } from "../text/say";

export const isGoing = (task: Task) => task.state.type === "running" || task.state.type === "cancelling";

/** The work that goes on for an instance now. New work may begin while the one before it is still being cancelled. */
export const goingFor = (tasks: Task[], instance: string) =>
  tasks.findLast((task) => task.instance?.id === instance && isGoing(task));

/** What a button says in place of its name while the work that it started goes on: "Downloading 62%". */
export function inShort({ state, instance, percent }: Task): string {
  if (state.type === "cancelling") return say("task.cancelling");
  const words: Record<InstanceWork, string> = {
    install: say("task.downloading"),
    verify: say("task.checking"),
  };
  const word = instance ? words[instance.work] : say("task.running");
  return percent == null ? word : say("task.so-far", { task: word, percent });
}

/** The event that opens the tray. The button of the tray is elsewhere on the window. */
export const OPEN_TRAY = "open-task-tray";

export const openTray = () => void window.dispatchEvent(new Event(OPEN_TRAY));
