import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type CoreError, type InstancePack, type PackUpdates } from "../core/bindings";

interface State {
  packs?: InstancePack[];
  /** The ending after which the packs were looked at last. */
  of?: number;
  /** Which packs have a newer build. Nothing while nobody knows. */
  updates?: Omit<PackUpdates, "joined">;
  /** Modrinth was asked because the player wanted that, and has answered. */
  isChecked: boolean;
  /** Why the folder cannot be read, and why nobody knows about newer builds. */
  problem: string;
  notChecked: string;
}

/** What is known after a look at the packs. */
function seen(now: State, answer: { status: "ok"; data: InstancePack[] } | { status: "error"; error: CoreError }, of: number): State {
  if (answer.status === "error") return { ...now, problem: answer.error.message };
  const isSame = (project: string) => {
    const [before, after] = [now.packs, answer.data].map((packs) => packs?.find((pack) => pack.project === project));
    return !before || (before.file === after?.file && before.stamp === after.stamp);
  };
  // A pack that has another file now is not the one that had a newer build.
  const updates = now.updates && { ...now.updates, newer: now.updates.newer.filter(isSame) };
  return { ...now, packs: answer.data, of, updates, problem: "" };
}

/**
 * The resource packs of an instance and which have a newer build, and why nobody can say so. Both are looked at again
 * when the player comes back to the window, when `ending` changes, and when the player asks for it.
 */
export function useInstancePacks(id: string, ending: number) {
  const [state, setState] = useState<State>({ problem: "", notChecked: "", isChecked: false });
  const [looks, setLooks] = useState(0);
  /** The next look asks Modrinth also when its last answer is only minutes old. */
  const isAnew = useRef(false);

  const lookAgain = useCallback(() => setLooks((before) => before + 1), []);
  const checkNow = () => {
    isAnew.current = true;
    setState((now) => ({ ...now, updates: undefined, notChecked: "", isChecked: false }));
    lookAgain();
  };
  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, [lookAgain]);

  useEffect(() => {
    let active = true;
    let last = 0;
    const anew = isAnew.current;
    isAnew.current = false;
    const look = async () => {
      const mine = ++last;
      const answer = await commands.instancePacks(id);
      if (active && mine === last) setState((now) => seen(now, answer, ending));
    };
    void look();
    void commands.packUpdates(id, anew).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setState((now) => ({ ...now, updates: undefined, notChecked: answer.error.message }));
      const { joined, ...updates } = answer.data;
      setState((now) => ({ ...now, updates, notChecked: "", isChecked: anew }));
      // Modrinth knows files that nobody knew before. They have a name now.
      if (joined) void look();
    });
    return () => {
      active = false;
    };
  }, [id, ending, looks]);

  return { ...state, lookAgain, checkNow };
}
