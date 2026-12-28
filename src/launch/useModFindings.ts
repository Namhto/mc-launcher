import { useEffect, useRef, useState } from "react";
import { commands, type CoreError, type ModFinding } from "../core/bindings";
import { onCoreEvent } from "../core/events";

/**
 * What about the mods of an instance would keep its game from starting. It is looked at again when work for the
 * instance ends, when the player comes back to the window, and with `look`.
 */
export function useModFindings(instance: string) {
  /** Nothing until the core has answered. */
  const [findings, setFindings] = useState<ModFinding[]>();
  const [problem, setProblem] = useState("");
  /** The number of the last look. An answer to one before it says nothing any more. */
  const last = useRef(0);

  const look = async () => {
    const mine = ++last.current;
    const answer = await commands.modFindings(instance);
    if (mine !== last.current) return;
    if (answer.status === "ok") setFindings(answer.data);
    setProblem(answer.status === "ok" ? "" : answer.error.message);
  };

  const again = useRef(look);
  useEffect(() => {
    again.current = look;
  });
  useEffect(() => {
    const onFocus = () => void again.current();
    onFocus();
    window.addEventListener("focus", onFocus);
    const { stop } = onCoreEvent("task", (task) => {
      if (task.instance?.id === instance && task.state.type === "finished") onFocus();
    });
    return () => {
      last.current = -1;
      window.removeEventListener("focus", onFocus);
      stop();
    };
  }, [instance]);

  /** Does something about it, and looks what is left. */
  const fix = async (change: () => Promise<{ status: "ok" } | { status: "error"; error: CoreError }>) => {
    const answer = await change();
    await look();
    if (answer.status === "error") setProblem(answer.error.message);
  };

  return { findings, problem, look, fix };
}
