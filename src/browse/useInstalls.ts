import { useState } from "react";
import { commands, type ModPlan, type Task } from "../core/bindings";
import { isGoing, whyNotBegun } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";

/** What has become of the press on Install of one mod. */
interface Pressed {
  /** What comes along, once that is known. */
  plan?: ModPlan;
  /** The number of the task. */
  task?: number;
  /** Why nothing began. */
  refused?: string;
}

/** How a mod stands on this screen. */
export interface Install {
  state: "none" | "looking" | "going" | "done";
  plan?: ModPlan;
  task?: Task;
  /** What went wrong, or nothing. */
  problem: string;
}

/** Installs mods into an instance. A mod whose plan has a problem waits for the word of the player. */
export function useInstalls(instance: string) {
  const [pressed, setPressed] = useState<Record<string, Pressed>>({});
  /** The mod that the player is asked about. */
  const [asked, setAsked] = useState<{ mod: string; plan: ModPlan }>();
  const tasks = useTasks();
  const put = (mod: string, how: Pressed) => setPressed((all) => ({ ...all, [mod]: how }));

  const begin = async (mod: string, plan: ModPlan, despite: boolean) => {
    // What comes along is on the screen before anything begins.
    put(mod, { plan });
    const answer = await commands.addMod(instance, mod, despite);
    if (answer.status === "ok" && answer.data.type === "task") put(mod, { plan, task: answer.data.data });
    else put(mod, { refused: whyNotBegun(answer) });
  };

  const install = async (mod: string) => {
    put(mod, {});
    const answer = await commands.planMod(instance, mod);
    if (answer.status === "error") return put(mod, { refused: answer.error.message });
    const plan = answer.data;
    if (plan.isThere || plan.problems.length === 0) return plan.isThere ? put(mod, { plan }) : begin(mod, plan, false);
    // Another mod may have asked first. Then this one can be pressed again.
    setPressed((all) => Object.fromEntries(Object.entries(all).filter(([other]) => other !== mod)));
    setAsked((before) => before ?? { mod, plan });
  };

  const of = (mod: string): Install => {
    const how = pressed[mod];
    if (!how) return { state: "none", problem: "" };
    const { plan, refused } = how;
    if (refused) return { state: "none", problem: refused };
    if (plan?.isThere) return { state: "done", plan, problem: "" };
    const task = tasks.find((task) => task.id === how.task);
    if (!task) return { state: "looking", plan, problem: "" };
    if (task.state.type === "failed") return { state: "none", problem: task.state.error.message };
    if (task.state.type === "cancelled") return { state: "none", problem: "" };
    return { state: isGoing(task) ? "going" : "done", plan, task, problem: "" };
  };

  return {
    of,
    install: (mod: string) => void install(mod),
    asked,
    /** The answer to the question. */
    answer: (goesOn: boolean) => {
      setAsked(undefined);
      if (asked && goesOn) void begin(asked.mod, asked.plan, true);
    },
  };
}
