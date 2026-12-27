import { useEffect, useState } from "react";
import { commands, type Task } from "../core/bindings";
import { onCoreEvent } from "../core/events";

/** Puts a task where the one with its number is, or at its place in the order of the numbers. */
function withTask(tasks: Task[], task: Task): Task[] {
  const others = tasks.filter((other) => other.id !== task.id);
  return [...others, task].sort((one, other) => one.id - other.id);
}

/**
 * The tasks of the core as they are now, in the order they were started. The list follows the
 * events of the core from the moment it is asked for.
 */
export function useTasks(): Task[] {
  const [tasks, setTasks] = useState<Task[]>([]);

  useEffect(() => {
    let active = true;
    // The tasks that an event has spoken of before the list arrived. The event is the newer
    // word on such a task, since the core sends its events in the order of the changes.
    let told: Set<number> | null = new Set();

    const changed = onCoreEvent("task", (task) => {
      told?.add(task.id);
      setTasks((now) => withTask(now, task));
    });
    const gone = onCoreEvent("tasksGone", (ids) => {
      for (const id of ids) told?.add(id);
      setTasks((now) => now.filter((task) => !ids.includes(task.id)));
    });

    void Promise.all([changed.ready, gone.ready])
      .then(() => commands.tasks())
      .then((list) => {
        const known = told ?? new Set<number>();
        told = null;
        if (!active) return;
        setTasks((now) => list.filter((task) => !known.has(task.id)).reduce(withTask, now));
      });

    return () => {
      active = false;
      changed.stop();
      gone.stop();
    };
  }, []);

  return tasks;
}

/** The number of the ending that came last. The core counts them, so another number says that a task ended. */
export const lastEnding = (tasks: Task[]) => Math.max(0, ...tasks.map((task) => task.ending ?? 0));
