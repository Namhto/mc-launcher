import { useEffect, useState } from "react";
import { commands, type Instances } from "../core/bindings";

/**
 * The instances that have a folder now. The folders are looked at when the screen opens and whenever the
 * player comes back to the window, because meanwhile they may have copied or deleted one by hand. They
 * are looked at again when `change` is another value.
 */
export function useInstances(change = 0) {
  const [instances, setInstances] = useState<Instances>();
  /** Why the folders could not be read. */
  const [problem, setProblem] = useState("");

  useEffect(() => {
    let last = 0;
    const look = async () => {
      const number = ++last;
      const answer = await commands.instances();
      // The screen was left, or a later look has begun.
      if (number !== last) return;
      if (answer.status === "ok") setInstances(answer.data);
      setProblem(answer.status === "ok" ? "" : answer.error.message);
    };
    const onFocus = () => void look();
    onFocus();
    window.addEventListener("focus", onFocus);
    return () => {
      last = 0;
      window.removeEventListener("focus", onFocus);
    };
  }, [change]);

  return { instances, problem };
}
