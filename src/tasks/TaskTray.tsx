import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { commands, type Task } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { NeedsMark } from "../shell/NeedsMark";
import { say } from "../text/say";
import { clock, progress } from "./format";
import "./tasks.css";
import { isGoing, OPEN_TRAY } from "./going";
import { lineOf } from "./lineOf";
import { useTasks } from "./useTasks";

type Kind = Task["state"]["type"];

const hasFailed = (task: Task) => task.state.type === "failed";
const isOver = (task: Task) => task.state.type === "finished" || task.state.type === "cancelled";

/** The task that ended last comes first. The core numbers the endings as they come. */
const newestFirst = (one: Task, other: Task) => (other.ending ?? 0) - (one.ending ?? 0);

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
      <Icon size={sizeOf(kind)} strokeWidth={kind === "finished" ? 3 : 2}>
        {DRAWINGS[kind]}
      </Icon>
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

/** What stands at the right of the title. */
function asideOf(task: Task): string {
  const ended = task.ended == null ? "" : clock(task.ended);
  switch (task.state.type) {
    case "running":
      return progress(task);
    case "cancelling":
      return "";
    case "failed":
      return say("task.stopped-at", { time: ended });
    case "finished":
    case "cancelled":
      return ended;
  }
}

function Row({ task }: { task: Task }) {
  const aside = asideOf(task);
  const line = lineOf(task);
  /** Why the last press on Retry began nothing. The task stays as it is then. */
  const [refused, setRefused] = useState("");
  const retry = async () => {
    setRefused("");
    const answer = await commands.retryTask(task.id);
    setRefused(answer.status === "ok" ? "" : answer.error.message);
  };
  return (
    // A row can take the keyboard, though Tab does not stop at it: see `TaskTray`.
    <li className="task-row" data-task={task.id} tabIndex={-1}>
      <Drawing kind={task.state.type} />
      <span className="task-words">
        <span className="task-head">
          <span className="task-title">{task.title}</span>
          {aside && <span className="task-aside">{aside}</span>}
        </span>
        {line && <span className="task-line">{line}</span>}
        {hasFailed(task) && refused && (
          <span role="alert" className="task-line">
            {refused}
          </span>
        )}
        {isGoing(task) && <Bar name={task.title} percent={task.percent ?? null} />}
      </span>
      {isGoing(task) && (
        <Button
          aria-label={say("task.cancel-which", { task: task.title })}
          // Not `disabled`, which would take the focus away from the button just pressed. The
          // core leaves a task alone that is being cancelled already.
          aria-disabled={task.state.type === "cancelling"}
          onClick={() => void commands.cancelTask(task.id)}
        >
          {say("task.cancel")}
        </Button>
      )}
      {hasFailed(task) && (
        <span className="task-actions">
          {canBeRetried(task) && (
            <Button
              primary
              aria-label={say("task.retry-which", { task: task.title })}
              onClick={() => void retry()}
            >
              {say("task.retry")}
            </Button>
          )}
          <Button
            aria-label={say("task.dismiss-which", { task: task.title })}
            onClick={() => void commands.dismissTask(task.id)}
          >
            {say("task.dismiss")}
          </Button>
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

/** Where in the tray the keyboard is: on which element, and to which rows it goes from there. */
interface Held {
  element: Element;
  rows: string[];
}

/** The tasks whose rows take the keyboard when `element` goes: its own, the next, the one before. */
function rowsAround(tray: HTMLElement, element: Element): string[] {
  const all = [...tray.querySelectorAll<HTMLElement>("[data-task]")];
  const at = all.findIndex((row) => row.contains(element));
  if (at < 0) return [];
  const near = [...all.slice(at, at + 2), ...all.slice(Math.max(at - 1, 0), at)];
  return near.flatMap((row) => row.dataset.task ?? []);
}

/**
 * The button at the bottom of the sidebar that says how much work is going on, and the list of
 * tasks that it opens. Both are there only while the launcher has a task to show. `onGone` is called
 * when they went away while the keyboard was on them, so that it can be given another place.
 */
export function TaskTray({ onGone }: { onGone?: () => void }) {
  const tasks = useTasks();
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const tray = useRef<HTMLElement>(null);
  const held = useRef<Held | null>(null);
  const hadKeyboard = useRef(false);

  // With the last task the tray goes, and it stays closed when the next task comes.
  if (open && tasks.length === 0) setOpen(false);

  // Another button shows how far its work is, and leads here.
  useEffect(() => {
    const onOpen = () => {
      flushSync(() => setOpen(true));
      tray.current?.focus();
    };
    window.addEventListener(OPEN_TRAY, onOpen);
    return () => window.removeEventListener(OPEN_TRAY, onOpen);
  }, []);

  useEffect(() => {
    if (!open) return;
    // One press closes one thing, and a question lies above the tray.
    const isBehind = () => document.querySelector("dialog[open]") !== null;
    const onPress = (event: PointerEvent) => {
      const where = event.target as Node;
      if (!isBehind() && !tray.current?.contains(where) && !button.current?.contains(where)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || isBehind()) return;
      setOpen(false);
      button.current?.focus();
    };
    const onFocus = (event: FocusEvent) => {
      const where = event.target as Element;
      held.current = tray.current?.contains(where)
        ? { element: where, rows: rowsAround(tray.current, where) }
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

  // Whether the keyboard is on the tray or its button. An element that is taken away says nothing of
  // it, so this still holds when the two have just gone.
  useEffect(() => {
    const isInside = (event: Event) =>
      [tray, button].some((part) => part.current?.contains(event.target as Element));
    const onFocus = (event: FocusEvent) => {
      hadKeyboard.current = isInside(event);
    };
    // A press on an empty place takes the keyboard away, and nothing else gets it.
    const onPress = (event: PointerEvent) => {
      if (!isInside(event)) hadKeyboard.current = false;
    };
    document.addEventListener("focusin", onFocus);
    document.addEventListener("pointerdown", onPress);
    return () => {
      document.removeEventListener("focusin", onFocus);
      document.removeEventListener("pointerdown", onPress);
    };
  }, []);

  const none = tasks.length === 0;
  useLayoutEffect(() => {
    if (!none || !hadKeyboard.current) return;
    hadKeyboard.current = false;
    onGone?.();
  }, [none, onGone]);

  // A button goes away with what it was for: Retry when the task runs again, Cancel when it has
  // ended, Dismiss with its row. The keyboard then stays where it was in the tray: on the row of
  // the same task, or on the row that came after it, or on the one before. It goes to the row and
  // not to a button in it, so that a key held down cannot press what has just appeared there.
  // Only when no such row is left does it go to the tray itself.
  useLayoutEffect(() => {
    const was = held.current;
    const all = tray.current;
    if (!was || !all) return;
    if (was.element.isConnected) {
      was.rows = rowsAround(all, was.element);
      return;
    }
    const rows = was.rows.map((task) => all.querySelector<HTMLElement>(`[data-task="${task}"]`));
    const next = rows.find((row) => row !== null) ?? all;
    next.focus();
    held.current = { element: next, rows: rowsAround(all, next) };
  });

  if (none) return null;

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
        {/* What the collapsed sidebar has in the place of the words. */}
        <span aria-hidden="true" className="task-tray-sign">
          {going.length > 0 ? going.length : <Icon size={18}>{DRAWINGS.running}</Icon>}
        </span>
        <span className="sidebar-label">
          <span className="task-tray-counts">
            <span>
              {going.length === 0
                ? say("tasks.title")
                : say("tasks.running-count", { count: going.length })}
            </span>{" "}
            {failed.length > 0 && (
              <span className="task-tray-failed">
                {say("tasks.failed-count", { count: failed.length })}
              </span>
            )}
          </span>
        </span>
        {going.length > 0 && <Bar name={say("tasks.all-running")} percent={overall} />}
        {failed.length > 0 && <NeedsMark />}
      </button>
      {open && (
        <section ref={tray} id="task-tray" aria-label={say("tasks.title")} tabIndex={-1} className="task-tray">
          <Group name={say("tasks.running")} tasks={going} />
          <Group name={say("tasks.needs-you")} tasks={failed} needsYou />
          <Group name={say("tasks.finished")} tasks={over} />
          {over.length > 0 && (
            <div className="task-tray-foot">
              <span>{say("tasks.clear-line")}</span>
              <Button onClick={() => void commands.clearFinishedTasks()}>
                {say("tasks.clear")}
              </Button>
            </div>
          )}
        </section>
      )}
    </>
  );
}
