import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type CoreError, type World, type WorldBackup } from "../core/bindings";

type Answer<What> = { status: "ok"; data: What } | { status: "error"; error: CoreError };

/** The worlds of an instance and their backups, and why nobody can say which there are. */
export function useWorlds(id: string, ending: string) {
  const [looks, setLooks] = useState(0);
  const lookAgain = useCallback(() => setLooks((before) => before + 1), []);
  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, [lookAgain]);
  const when = `${ending} ${looks}`;
  const worlds = useLook<World[]>(commands.worlds, id, when);
  const backups = useLook<WorldBackup[]>(commands.worldBackups, id, when);
  return {
    worlds: worlds.found,
    backups: backups.found,
    problem: [worlds.problem, backups.problem].filter(Boolean).join("\n"),
    /** Whether that is about the worlds. */
    areUnknown: worlds.problem !== "",
    lookAgain,
  };
}

/**
 * What the core finds in the folder of an instance. It looks again when `when` changes: when the player comes back to
 * the window, and when a game or a task has ended. One look ends before the next begins, because the size of large
 * worlds can take longer than the player is away.
 */
function useLook<What>(ask: (id: string) => Promise<Answer<What>>, id: string, when: string) {
  const [state, setState] = useState<{ found?: What; problem: string }>({ problem: "" });
  const [again, setAgain] = useState(0);
  /** A look goes on, and another one was asked for meanwhile. */
  const isLooking = useRef(false);
  const isAskedAgain = useRef(false);

  useEffect(() => {
    if (isLooking.current) {
      isAskedAgain.current = true;
      return;
    }
    isLooking.current = true;
    void ask(id).then((answer) => {
      isLooking.current = false;
      setState((before) => (answer.status === "ok" ? { found: answer.data, problem: "" } : { ...before, problem: answer.error.message }));
      if (!isAskedAgain.current) return;
      isAskedAgain.current = false;
      setAgain((before) => before + 1);
    });
  }, [ask, id, when, again]);

  return state;
}
