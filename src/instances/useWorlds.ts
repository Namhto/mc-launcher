import { useEffect, useRef, useState } from "react";
import { commands, type World } from "../core/bindings";

/**
 * The worlds of an instance, and why nobody can say which there are. They are looked at again when the player comes back
 * to the window, and when `ending` changes: only the game changes them. One look ends before the next begins, because
 * the size of large worlds can take longer than the player is away.
 */
export function useWorlds(id: string, ending: string) {
  const [state, setState] = useState<{ worlds?: World[]; problem: string }>({ problem: "" });
  const [looks, setLooks] = useState(0);
  /** A look goes on, and another one was asked for meanwhile. */
  const isLooking = useRef(false);
  const isAskedAgain = useRef(false);
  const lookAgain = () => setLooks((before) => before + 1);

  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, []);

  useEffect(() => {
    if (isLooking.current) {
      isAskedAgain.current = true;
      return;
    }
    isLooking.current = true;
    void commands.worlds(id).then((answer) => {
      isLooking.current = false;
      setState((before) => (answer.status === "ok" ? { worlds: answer.data, problem: "" } : { ...before, problem: answer.error.message }));
      if (!isAskedAgain.current) return;
      isAskedAgain.current = false;
      lookAgain();
    });
  }, [id, ending, looks]);

  return { ...state, lookAgain };
}
