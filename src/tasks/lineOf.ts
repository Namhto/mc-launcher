import type { Task } from "../core/bindings";
import { say } from "../text/say";

/** How a task stands, in a line: what it is doing, or what came of it. */
export function lineOf({ state, stage }: Task): string {
  switch (state.type) {
    case "running":
      return stage || say("task.starting");
    case "cancelling":
      return say("task.cancelling");
    case "failed":
      return state.error.message;
    case "finished":
      return stage;
    case "cancelled":
      return say("task.cancelled");
  }
}
