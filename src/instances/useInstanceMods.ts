import { useEffect, useRef, useState } from "react";
import { commands, type CoreError, type InstanceMod, type InstanceMods, type ModUpdates } from "../core/bindings";

import { tellModUpdates } from "./useModUpdates";

interface State {
  mods?: InstanceMods;
  /** Which mods have a newer build. Nothing while nobody knows. */
  updates?: Pick<ModUpdates, "newer" | "left" | "known" | "unknown">;
  /** Modrinth was asked because the player wanted that, and has answered. */
  isChecked: boolean;
  /** Why the folder cannot be read, and why nobody knows about newer builds. */
  problem: string;
  notChecked: string;
  /** What the switches say that were pressed, by the names of the files, until the mods were looked at again. */
  switched: Record<string, { isOn: boolean; isDone: boolean }>;
}

/** What is in the files of each mod, by its project. It is the same for one that is turned off, and there can be two. */
function filesOf(mods?: InstanceMods) {
  const files = new Map<string, string>();
  for (const { project, sha512 } of mods?.mods ?? []) {
    if (project) files.set(project, `${files.get(project) ?? ""} ${sha512}`);
  }
  return files;
}

/** What is known after a look at the mods. `isAfter` says that the updates are of these files already. */
function seen(now: State, answer: { status: "ok"; data: InstanceMods } | { status: "error"; error: CoreError }, isAfter = false): State {
  const switched = Object.fromEntries(Object.entries(now.switched).filter(([, { isDone }]) => !isDone));
  if (answer.status === "error") return { ...now, switched, problem: answer.error.message };
  const [before, files] = [filesOf(now.mods), filesOf(answer.data)];
  // A mod that has another file now is not the one that had a newer build.
  const isSame = (project: string) => isAfter || !before.has(project) || files.get(project) === before.get(project);
  const updates = now.updates && { ...now.updates, newer: now.updates.newer.filter(isSame), left: now.updates.left.filter(isSame) };
  return { ...now, mods: answer.data, updates, switched, problem: "" };
}

/** Whether the game reads a mod at its next start. */
export const willBeOn = ({ isOn, waiting }: InstanceMod) => (waiting ? waiting === "turnOn" : isOn);

/**
 * The mods of an instance and which have a newer build. Both are looked at again when the player comes back to the
 * window, when `ending` changes, and when the player asks for it.
 */
export function useInstanceMods(id: string, ending: string) {
  const [state, setState] = useState<State>({ problem: "", notChecked: "", switched: {}, isChecked: false });
  const [looks, setLooks] = useState(0);
  const lookAgain = () => setLooks((before) => before + 1);
  /** The next look asks Modrinth also when its last answer is only minutes old. */
  const isAnew = useRef(false);
  const checkNow = () => {
    isAnew.current = true;
    setState((now) => ({ ...now, updates: undefined, notChecked: "", isChecked: false }));
    lookAgain();
  };
  /** The number of the last look. An answer to one before it says nothing any more. */
  const last = useRef(0);

  const lookAtTheMods = async () => {
    const mine = ++last.current;
    const answer = await commands.instanceMods(id);
    if (mine === last.current) setState((now) => seen(now, answer));
  };

  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, []);

  useEffect(() => {
    let active = true;
    let isKnown = false;
    const anew = isAnew.current;
    isAnew.current = false;
    const look = async () => {
      const mine = ++last.current;
      const answer = await commands.instanceMods(id);
      if (active && mine === last.current) setState((now) => seen(now, answer, isKnown));
    };
    void look();
    void commands.modUpdates(id, anew).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setState((now) => ({ ...now, updates: undefined, notChecked: answer.error.message }));
      isKnown = true;
      tellModUpdates(id, answer.data);
      setState((now) => ({ ...now, updates: answer.data, notChecked: "", isChecked: anew }));
      // Modrinth knows files that nobody knew before. They have a name now, and updates.
      if (answer.data.joined) void look();
    });
    return () => {
      active = false;
    };
  }, [id, ending, looks]);

  /** Turns a mod on or off. The switch shows it at once. The answer is why it could not be done. */
  const turn = async ({ file }: InstanceMod, isOn: boolean) => {
    const say = (isDone: boolean) => setState((now) => ({ ...now, switched: { ...now.switched, [file]: { isOn, isDone } } }));
    say(false);
    const answer = await commands.changeMods(id, [file], isOn ? "turnOn" : "turnOff");
    say(true);
    await lookAtTheMods();
    return answer.status === "ok" ? "" : answer.error.message;
  };

  return { ...state, lookAgain, checkNow, lookAtTheMods, turn };
}
