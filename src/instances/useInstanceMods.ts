import { useEffect, useState } from "react";
import { commands, type InstanceMods, type ModUpdates } from "../core/bindings";

interface State {
  mods?: InstanceMods;
  /** Which mods have a newer build. Nothing while nobody knows. */
  updates?: ModUpdates;
  /** Why the folder cannot be read, and why nobody knows about newer builds. */
  problem: string;
  notChecked: string;
}

/** The file of each mod by its project. */
const filesOf = (mods?: InstanceMods) => new Map(mods?.mods.flatMap(({ project, file }) => (project ? [[project, file]] : [])));

/**
 * The mods of an instance and which have a newer build. Both are looked at again when the player comes back to the
 * window, when `ending` is another number, and when the player asks for it.
 */
export function useInstanceMods(id: string, ending: number) {
  const [state, setState] = useState<State>({ problem: "", notChecked: "" });
  const [looks, setLooks] = useState(0);
  const lookAgain = () => setLooks((before) => before + 1);

  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, []);

  useEffect(() => {
    let active = true;
    void commands.instanceMods(id).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setState((now) => ({ ...now, problem: answer.error.message }));
      const files = filesOf(answer.data);
      setState((now) => {
        const before = filesOf(now.mods);
        // A mod that has another file now is not the one that had a newer build.
        const isSame = (project: string) => !before.has(project) || files.get(project) === before.get(project);
        const { newer = [], unknown = [] } = now.updates ?? {};
        const updates = now.updates && { newer: newer.filter(isSame), unknown: unknown.filter(isSame) };
        return { ...now, mods: answer.data, updates, problem: "" };
      });
    });
    void commands.modUpdates(id).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setState((now) => ({ ...now, updates: undefined, notChecked: answer.error.message }));
      setState((now) => ({ ...now, updates: answer.data, notChecked: "" }));
    });
    return () => {
      active = false;
    };
  }, [id, ending, looks]);

  return { ...state, lookAgain };
}
