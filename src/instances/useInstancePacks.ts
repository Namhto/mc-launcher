import { useCallback, useEffect, useState } from "react";
import { commands, type InstancePack } from "../core/bindings";

/**
 * The resource packs of an instance, and why nobody can say which there are. They are looked at again when the player
 * comes back to the window and when `ending` changes. `of` is the ending after which they were looked at last.
 */
export function useInstancePacks(id: string, ending: number) {
  const [state, setState] = useState<{ packs?: InstancePack[]; of?: number; problem: string }>({ problem: "" });
  const [looks, setLooks] = useState(0);

  const lookAgain = useCallback(() => setLooks((before) => before + 1), []);
  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, [lookAgain]);

  useEffect(() => {
    let active = true;
    void commands.instancePacks(id).then((answer) => {
      if (!active) return;
      setState((before) => (answer.status === "ok" ? { packs: answer.data, of: ending, problem: "" } : { ...before, problem: answer.error.message }));
    });
    return () => {
      active = false;
    };
  }, [id, ending, looks]);

  return { ...state, lookAgain };
}
