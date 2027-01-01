import type { Begun, CoreError, InstanceWork, Task } from "../core/bindings";
import { say } from "../text/say";

export const isGoing = (task: Task) => task.state.type === "running" || task.state.type === "cancelling";

/** Whether mods are added, updated or put back, one by one or with a preset. That says nothing about the game of the instance. */
export const isForMods = ({ instance }: Task) => instance != null && ["mods", "update", "undo", "apply"].includes(instance.work);

/** Whether packs of any kind are added or updated. */
export const isForPacks = ({ instance }: Task) => instance != null && ["packs", "updatePacks", "shaders", "updateShaders"].includes(instance.work);

/** Whether a world gets a backup, comes back from one or is deleted. */
export const isForWorlds = ({ instance }: Task) => instance != null && ["backUpWorld", "restoreWorld", "deleteWorld"].includes(instance.work);

/** Whether something is done to what the player has in the instance, which says nothing about its game either. */
export const isForContent = (task: Task) => isForMods(task) || isForPacks(task) || isForWorlds(task);

/**
 * The work that goes on for an instance now. New work may begin while the one before it is still being cancelled.
 * Work on mods, packs and worlds comes last, because the rest is what the player waits for.
 */
export function goingFor(tasks: Task[], instance: string): Task | undefined {
  const going = tasks.filter((task) => task.instance?.id === instance && isGoing(task));
  return going.findLast((task) => !isForContent(task)) ?? going.at(-1);
}

/** Why the work that somebody asked for did not begin, or nothing when it did. */
export const whyNotBegun = (answer: { status: "ok"; data: Begun } | { status: "error"; error: CoreError }) => {
  if (answer.status === "error") return answer.error.message;
  if (answer.data.type === "task") return "";
  return say(answer.data.data === "game" ? "task.game-in-the-way" : "task.in-the-way");
};

/** What goes on now. A launch can have a part that is work of another kind, such as the backup of a world. */
export const workOf = ({ instance, part }: Task): InstanceWork | undefined => part ?? instance?.work;

/** Whether the files of a game are on their way. A launch fetches what is missing first. */
export const isFetching = (task: Task) => {
  const work = workOf(task);
  return work === "install" || (work === "launch" && task.totalBytes != null && task.percent !== 100);
};

/** What a button says in place of its name while the work that it started goes on: "Downloading 62%". */
export function inShort(task: Task): string {
  const { state, percent } = task;
  const work = workOf(task);
  if (state.type === "cancelling") return say("task.cancelling");
  const words: Partial<Record<InstanceWork, string>> = {
    install: say("task.downloading"),
    verify: say("task.checking"),
    mods: say("task.adding-mods"),
    update: say("task.updating"),
    undo: say("task.going-back"),
    apply: say("task.applying"),
    packs: say("task.adding-packs"),
    updatePacks: say("task.updating"),
    shaders: say("task.adding-packs"),
    updateShaders: say("task.updating"),
    backUpWorld: say("task.backing-up"),
    restoreWorld: say("task.restoring"),
    deleteWorld: say("task.deleting"),
    launch: isFetching(task) ? say("task.downloading") : say("task.starting"),
  };
  const word = (work && words[work]) ?? say("task.running");
  // Nobody knows how long the start takes.
  const isCounted = percent != null && (work !== "launch" || isFetching(task));
  return isCounted ? say("task.so-far", { task: word, percent }) : word;
}

/** The event that opens the tray. The button of the tray is elsewhere on the window. */
export const OPEN_TRAY = "open-task-tray";

export const openTray = () => void window.dispatchEvent(new Event(OPEN_TRAY));
