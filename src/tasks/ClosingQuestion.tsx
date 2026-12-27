import { useEffect, useState } from "react";
import { commands, type Task } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { Dialog } from "../parts/Dialog";
import { say } from "../text/say";
import { isGoing } from "./going";
import { useTasks } from "./useTasks";

/** Asks whether the launcher may close while something runs. The core says when the player wants to. */
export function ClosingQuestion() {
  const [isAsked, setAsked] = useState(false);
  // Known before anybody asks, so that the question never opens with an empty list.
  const going = useTasks().filter(isGoing);
  useEffect(() => onCoreEvent("closeAsked", () => setAsked(true)).stop, []);
  return isAsked && <Question going={going} onStay={() => setAsked(false)} />;
}

function Question({ going, onStay }: { going: Task[]; onStay: () => void }) {
  const [isClosing, setClosing] = useState(false);
  return (
    <Dialog
      title={say("closing.title")}
      cancel={say("closing.stay")}
      action={say("closing.close")}
      problem=""
      busy={isClosing ? say("closing.tidying") : ""}
      onAction={() => {
        setClosing(true);
        // The window goes when all has come to rest.
        void commands.closeLauncher();
      }}
      onClose={onStay}
    >
      <p role="status">
        {going.length > 0 ? say("closing.line", { count: going.length }) : say("closing.nothing")}
      </p>
      {going.length > 0 && (
        <ul className="dialog-list">
          {going.map((task) => (
            <li key={task.id}>{task.title}</li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}
