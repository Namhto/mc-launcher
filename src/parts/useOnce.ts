import { useEffect, useRef, useState } from "react";
import type { CoreError } from "../core/bindings";

type Answer = { status: "ok" } | { status: "error"; error: CoreError };

/** Asks the core once, however often the button is pressed, and keeps why it refused. An answer that comes
    when the question is gone changes nothing. */
export function useOnce(ask: () => Promise<Answer>, onDone: () => void) {
  const [problem, setProblem] = useState("");
  /** Not a state, because a second press can come before the next drawing. */
  const isAsking = useRef(false);
  const [isBusy, setBusy] = useState(false);
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  const run = async () => {
    if (isAsking.current) return;
    isAsking.current = true;
    setBusy(true);
    setProblem("");
    const answer = await ask().catch((error: unknown) => {
      // A mistake of the launcher itself. It is reported, and the question can be left.
      isAsking.current = false;
      setBusy(false);
      throw error;
    });
    if (!isHere.current) return;
    // When it is done, the question goes, and until then it cannot be done again.
    if (answer.status === "ok") return onDone();
    isAsking.current = false;
    setBusy(false);
    setProblem(answer.error.message);
  };
  return { problem, isBusy, run };
}
