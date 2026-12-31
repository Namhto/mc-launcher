import { useState } from "react";
import { commands, type Task } from "../core/bindings";
import { goingFor, isForContent, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";

/** The check of the game files of an instance, for whatever has a button for it. */
export function useFileCheck(id: string, tasks: Task[]) {
  /** The number of the task. */
  const [started, setStarted] = useState<number>();
  const [refused, setRefused] = useState("");
  const task = tasks.find((task) => task.id === started);
  const going = goingFor(tasks, id);
  const checking = going?.instance?.work === "verify" ? going : undefined;
  // No check begins while something else runs for the instance, so a press shows what it waits for.
  const isBusy = !checking && going?.state.type === "running" && !isForContent(going);
  const check = async () => {
    const answer = await commands.verifyInstance(id);
    setRefused(whyNotBegun(answer));
    if (answer.status === "ok" && answer.data.type === "task") setStarted(answer.data.data);
  };
  return {
    checking,
    isBusy,
    /** Begins it, or shows it in the tasks. */
    press: () => (checking || isBusy ? openTray() : void check()),
    /** How it went, or why it did not begin. */
    news: refused || (task ? lineOf(task) : ""),
    isFailed: refused !== "" || task?.state.type === "failed",
  };
}
