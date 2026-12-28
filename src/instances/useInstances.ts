import { useEffect, useState } from "react";
import { commands, type Instances } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { instancesAreSaved } from "./useInstance";

/**
 * The instances that have a folder now. The folders are looked at when the screen opens and whenever the
 * player comes back to the window, because meanwhile they may have copied or deleted one by hand. They
 * are looked at again when the one for the first start was made, and when `change` is another value.
 */
export function useInstances(change = 0) {
  const [instances, setInstances] = useState<Instances>();
  /** Why the folders could not be read. */
  const [problem, setProblem] = useState("");
  const [again, setAgain] = useState(0);

  useEffect(() => {
    let last = 0;
    const look = async () => {
      const number = ++last;
      // A new name may still be on its way into its file.
      await instancesAreSaved();
      const answer = await commands.instances();
      // The screen was left, or a later look has begun.
      if (number !== last) return;
      if (answer.status === "ok") setInstances(answer.data);
      setProblem(answer.status === "ok" ? "" : answer.error.message);
    };
    let isOpen = true;
    const onFocus = () => void look();
    const made = onCoreEvent("firstInstance", onFocus);
    // Asked before that, one that is made in between would not be seen.
    void made.ready.then(() => isOpen && onFocus());
    window.addEventListener("focus", onFocus);
    return () => {
      isOpen = false;
      last = 0;
      made.stop();
      window.removeEventListener("focus", onFocus);
    };
  }, [change, again]);

  return { instances, problem, lookAgain: () => setAgain((times) => times + 1) };
}
