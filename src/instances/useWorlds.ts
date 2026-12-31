import { useEffect, useState } from "react";
import { commands, type World } from "../core/bindings";

/**
 * The worlds of an instance, and why nobody can say which there are. They are looked at again when the player comes back
 * to the window, and when `ending` changes: only the game changes them.
 */
export function useWorlds(id: string, ending: string) {
  const [state, setState] = useState<{ worlds?: World[]; problem: string }>({ problem: "" });
  const [looks, setLooks] = useState(0);
  const lookAgain = () => setLooks((before) => before + 1);

  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, []);

  useEffect(() => {
    let isActive = true;
    void commands.worlds(id).then((answer) => {
      if (!isActive) return;
      setState((before) => (answer.status === "ok" ? { worlds: answer.data, problem: "" } : { ...before, problem: answer.error.message }));
    });
    return () => {
      isActive = false;
    };
  }, [id, ending, looks]);

  return { ...state, lookAgain };
}
