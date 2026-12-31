import { useCallback, useEffect, useState } from "react";
import { commands, type IrisPlan } from "../core/bindings";

interface State {
  /** Whether the game loads Iris at its next start. Nothing while nobody knows. */
  isThere?: boolean;
  /** What an instance without it lacks, once that is known. */
  plan?: IrisPlan;
  /** Why nobody knows it. */
  problem: string;
  /** The ending after which all this was asked last. */
  of?: string;
}

/**
 * Whether an instance has Iris, which its shader packs need, and what it lacks when it has not. Both are looked at again
 * when the player comes back to the window, and when `ending` changes. Without an instance nothing is asked. With
 * `isPlanned` off Modrinth is not asked either.
 */
export function useIris(id: string | undefined, isPlanned: boolean, ending: string) {
  const [state, setState] = useState<State>({ problem: "" });
  const [looks, setLooks] = useState(0);
  const lookAgain = useCallback(() => setLooks((before) => before + 1), []);

  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, [lookAgain]);

  useEffect(() => {
    if (id === undefined) return;
    let active = true;
    const look = async () => {
      const has = await commands.hasIris(id);
      // The tab itself says when the folder cannot be read.
      if (!active || has.status === "error") return;
      if (has.data) return setState({ isThere: true, problem: "", of: ending });
      setState((before) => ({ ...before, isThere: false, of: isPlanned ? before.of : ending }));
      if (!isPlanned) return;
      const answer = await commands.planIris(id);
      if (!active) return;
      // What was known before is no reason to offer it now.
      if (answer.status === "error") return setState({ isThere: false, problem: answer.error.message, of: ending });
      setState({ isThere: answer.data.type === "there", plan: answer.data, problem: "", of: ending });
    };
    void look();
    return () => {
      active = false;
    };
  }, [id, isPlanned, ending, looks]);

  return { ...state, lookAgain };
}
