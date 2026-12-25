import { type ReactNode, useEffect, useRef, useState } from "react";
import { commands, type Task } from "../core/bindings";
import { clock, count, progress } from "./format";
import "./tasks.css";
import { useTasks } from "./useTasks";

type Kind = Task["state"]["type"];

const isGoing = (task: Task) => task.state.type === "running" || task.state.type === "cancelling";
const hasFailed = (task: Task) => task.state.type === "failed";
const isOver = (task: Task) => task.state.type === "finished" || task.state.type === "cancelled";

/** The drawings are decoration: every row says its state in words. */
const DRAWINGS: Record<Kind, ReactNode> = {
  running: <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />,
  cancelling: <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />,
  failed: (
    <>
      <path d="M12 4 3 20h18L12 4Z" />
      <path d="M12 10v5M12 17.5v.5" />
    </>
  ),
  finished: <path d="m5 12 5 5 9-10" />,
  cancelled: <path d="M6 6l12 12M18 6 6 18" />,
};

function Drawing({ kind }: { kind: Kind }) {
  return (
    <span aria-hidden="true" className={`task-drawing task-drawing-${kind}`}>
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={kind === "finished" ? 3 : 2}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {DRAWINGS[kind]}
      </svg>
    </span>
  );
}

/** A bar that is named after what it measures. Without a number it says only that work goes on. */
function Bar({ name, percent }: { name: string; percent: number | null }) {
  return (
    <span
      role="progressbar"
      aria-label={name}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent ?? undefined}
      className="task-bar"
    >
      <span style={{ width: `${percent ?? 0}%` }} />
    </span>
  );
}

/** What stands at the right of the title, and the line below it. */
function wordsOf(task: Task): { aside: string; line: string } {
  const ended = task.ended == null ? "" : clock(task.ended);
  switch (task.state.type) {
    case "running":
      return { aside: progress(task), line: task.stage };
    case "cancelling":
      return { aside: "", line: "Cancelling" };
    case "failed":
      return { aside: `Stopped at ${ended}`, line: task.state.error.message };
    case "finished":
      return { aside: ended, line: task.stage };
    case "cancelled":
      return { aside: ended, line: "Cancelled by you. No file was left behind." };
  }
}

function Row({ task }: { task: Task }) {
  const { aside, line } = wordsOf(task);
  return (
    <li className="task-row">
      <Drawing kind={task.state.type} />
      <span className="task-words">
        <span className="task-head">
          <span className="task-title">{task.title}</span>
          {aside && <span className="task-aside">{aside}</span>}
        </span>
        {line && <span className="task-line">{line}</span>}
        {isGoing(task) && <Bar name={task.title} percent={task.percent ?? null} />}
      </span>
      {isGoing(task) && (
        <button
          type="button"
          className="task-button"
          aria-label={`Cancel ${task.title}`}
          // Not `disabled`, which would take the focus away from the button just pressed. The
          // core leaves a task alone that is being cancelled already.
          aria-disabled={task.state.type === "cancelling"}
          onClick={() => void commands.cancelTask(task.id)}
        >
          Cancel
        </button>
      )}
      {hasFailed(task) && (
        <span className="task-actions">
          <button
            type="button"
            className="task-button task-button-main"
            aria-label={`Retry ${task.title}`}
            // A try that cannot begin leaves the task as it is, and the core logs why.
            onClick={() => void commands.retryTask(task.id)}
          >
            Retry
          </button>
          <button
            type="button"
            className="task-button"
            aria-label={`Dismiss ${task.title}`}
            onClick={() => void commands.dismissTask(task.id)}
          >
            Dismiss
          </button>
        </span>
      )}
    </li>
  );
}

function Group({ name, tasks, needsYou }: { name: string; tasks: Task[]; needsYou?: boolean }) {
  if (tasks.length === 0) return null;
  return (
    <>
      <h2 className={needsYou ? "task-group task-group-needs-you" : "task-group"}>{name}</h2>
      <ul className="task-list">
        {tasks.map((task) => (
          <Row key={task.id} task={task} />
        ))}
      </ul>
    </>
  );
}

/**
 * The button at the bottom of the sidebar that says how much work is going on, and the list of
 * tasks that it opens. Both are there only while the launcher has a task to show.
 */
export function TaskTray() {
  const tasks = useTasks();
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const tray = useRef<HTMLElement>(null);

  // With the last task the tray goes, and it stays closed when the next task comes.
  if (open && tasks.length === 0) setOpen(false);

  useEffect(() => {
    if (!open) return;
    const onPress = (event: PointerEvent) => {
      const where = event.target as Node;
      if (!tray.current?.contains(where) && !button.current?.contains(where)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener("pointerdown", onPress);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onPress);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  if (tasks.length === 0) return null;

  const going = tasks.filter(isGoing);
  const failed = tasks.filter(hasFailed);
  const over = tasks.filter(isOver);
  const overall =
    going.length === 0
      ? null
      : Math.floor(going.reduce((sum, task) => sum + (task.percent ?? 0), 0) / going.length);

  return (
    <>
      <button
        ref={button}
        type="button"
        className="task-tray-button"
        aria-expanded={open}
        aria-controls="task-tray"
        onClick={() => setOpen(!open)}
      >
        <span className="task-tray-counts">
          <span>{going.length === 0 ? "Tasks" : `${count(going.length)} running`}</span>{" "}
          {failed.length > 0 && <span className="task-tray-failed">{failed.length} failed</span>}
        </span>
        {overall !== null && <Bar name="All running tasks" percent={overall} />}
      </button>
      {open && (
        <section ref={tray} id="task-tray" aria-label="Tasks" className="task-tray">
          <Group name="Running" tasks={going} />
          <Group name="Needs you" tasks={failed} needsYou />
          <Group name="Finished" tasks={over} />
          {over.length > 0 && (
            <div className="task-tray-foot">
              <span>Finished tasks are cleared when the launcher closes.</span>
              <button
                type="button"
                className="task-button"
                onClick={() => void commands.clearFinishedTasks()}
              >
                Clear finished
              </button>
            </div>
          )}
        </section>
      )}
    </>
  );
}
