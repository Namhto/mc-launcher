import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands, type Task } from "../core/bindings";
import { clock, count, progress } from "./format";
import "./tasks.css";
import { useTasks } from "./useTasks";

type Kind = Task["state"]["type"];

const isGoing = (task: Task) => task.state.type === "running" || task.state.type === "cancelling";
const hasFailed = (task: Task) => task.state.type === "failed";
const isOver = (task: Task) => task.state.type === "finished" || task.state.type === "cancelled";

/** The task that ended last comes first. */
const newestFirst = (one: Task, other: Task) =>
  (other.ended ?? 0) - (one.ended ?? 0) || other.id - one.id;

/**
 * Whether a second try can end differently from the first. A task that was refused for what it
 * was asked to do would be refused again.
 */
const canBeRetried = (task: Task) =>
  task.state.type === "failed" && task.state.error.code !== "invalidInput";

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
  cancelled: (
    <>
      <path d="M21 8 12 3 3 8v8l9 5 9-5V8Z" />
      <path d="m3 8 9 5 9-5M12 13v8" />
    </>
  ),
};

/** The warning is drawn a little larger than the others, as on the mockup. */
const sizeOf = (kind: Kind) => (kind === "failed" ? 18 : 16);

function Drawing({ kind }: { kind: Kind }) {
  return (
    <span aria-hidden="true" className={`task-drawing task-drawing-${kind}`}>
      <svg
        width={sizeOf(kind)}
        height={sizeOf(kind)}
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

/**
 * A bar that is named after what it measures. Without a number it shows that work goes on, and
 * not how far it is.
 */
function Bar({ name, percent }: { name: string; percent: number | null }) {
  return (
    <span
      role="progressbar"
      aria-label={name}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent ?? undefined}
      className={percent === null ? "task-bar task-bar-unknown" : "task-bar"}
    >
      <span style={percent === null ? undefined : { width: `${percent}%` }} />
    </span>
  );
}

/** What stands at the right of the title, and the line below it. */
function wordsOf(task: Task): { aside: string; line: string } {
  const ended = task.ended == null ? "" : clock(task.ended);
  switch (task.state.type) {
    case "running":
      return { aside: progress(task), line: task.stage || "Starting" };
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
    <li className="task-row" data-task={task.id}>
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
          {canBeRetried(task) && (
            <button
              type="button"
              className="task-button task-button-main"
              aria-label={`Retry ${task.title}`}
              // A try that cannot begin leaves the task as it is, and the core logs why.
              onClick={() => void commands.retryTask(task.id)}
            >
              Retry
            </button>
          )}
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
  // Where in the tray the keyboard is: on which element, and in the row of which task.
  const held = useRef<{ element: Element; task: string | null } | null>(null);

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
    const onFocus = (event: FocusEvent) => {
      const where = event.target as Element;
      const row = where.closest<HTMLElement>("[data-task]");
      held.current = tray.current?.contains(where)
        ? { element: where, task: row?.dataset.task ?? null }
        : null;
    };
    document.addEventListener("pointerdown", onPress);
    document.addEventListener("keydown", onKey);
    document.addEventListener("focusin", onFocus);
    return () => {
      document.removeEventListener("pointerdown", onPress);
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("focusin", onFocus);
      held.current = null;
    };
  }, [open]);

  // A button goes away with what it was for: Retry when the task runs again, Cancel when it has
  // ended, Dismiss with its row. The keyboard then stays in the tray: on the first button of the
  // same task where it has one, and on the tray itself otherwise.
  useLayoutEffect(() => {
    const was = held.current;
    if (!was || was.element.isConnected || !tray.current) return;
    const row = was.task === null ? null : tray.current.querySelector(`[data-task="${was.task}"]`);
    const next = row?.querySelector("button") ?? tray.current;
    next.focus();
    held.current = { element: next, task: row ? was.task : null };
  });

  if (tasks.length === 0) return null;

  const going = tasks.filter(isGoing);
  const failed = tasks.filter(hasFailed);
  const over = tasks.filter(isOver).sort(newestFirst);
  // The share of all running work that is done. A task that has no number yet counts as not
  // begun; when none has one, the bar shows only that work goes on.
  const overall = going.some((task) => task.percent != null)
    ? Math.floor(going.reduce((sum, task) => sum + (task.percent ?? 0), 0) / going.length)
    : null;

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
        {going.length > 0 && <Bar name="All running tasks" percent={overall} />}
      </button>
      {open && (
        <section ref={tray} id="task-tray" aria-label="Tasks" tabIndex={-1} className="task-tray">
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
