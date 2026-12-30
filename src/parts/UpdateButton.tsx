import type { Task } from "../core/bindings";
import { inShort, openTray } from "../tasks/going";
import { say } from "../text/say";
import { Button } from "./Button";

interface Props {
  /** What the button says, and what a screen reader reads for it. */
  words: string;
  label: string;
  /** What is updated. */
  name: string;
  /** The task that it began. The button shows it and leads to the tray. */
  task: Task | undefined;
  /** Another update goes on. */
  isWaiting: boolean;
  onUpdate: () => void;
}

/** One button for all of an update, so that it keeps the keyboard. That of Go back is one as well. */
export function UpdateButton({ words, label, name, task, isWaiting, onUpdate }: Props) {
  if (!task) {
    return (
      <Button aria-label={label} aria-disabled={isWaiting} onClick={() => !isWaiting && onUpdate()}>
        <span>{words}</span>
      </Button>
    );
  }
  return <Button {...howFar(task, name)} />;
}

/** What a button has that shows how far a task is and leads to the tray. */
function howFar(task: Task, name: string) {
  const progress = inShort(task);
  return { progress: task.percent ?? null, "aria-label": say("task.open-tray", { task: progress, name }), onClick: openTray, children: <span>{progress}</span> };
}

/** The same as a button of its own. */
export const TaskButton = ({ task, name }: { task: Task; name: string }) => <Button {...howFar(task, name)} />;
