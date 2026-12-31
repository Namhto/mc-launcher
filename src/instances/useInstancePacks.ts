import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type CoreError, type InstancePack, type PackUpdates } from "../core/bindings";

interface State {
  packs?: InstancePack[];
  /** The ending after which the packs were looked at last. */
  of?: string;
  /** Which packs have a newer build. Nothing while nobody knows. */
  updates?: Omit<PackUpdates, "joined">;
  /** Modrinth was asked because the player wanted that, and has answered. */
  isChecked: boolean;
  /** Why the folder cannot be read, and why nobody knows about newer builds. */
  problem: string;
  notChecked: string;
  /** What the switches say that were pressed, by the names of the files, until the packs were looked at again. */
  switched: Record<string, { isOn: boolean; isDone: boolean }>;
}

/** What is known after a look at the packs. */
function seen(now: State, answer: { status: "ok"; data: InstancePack[] } | { status: "error"; error: CoreError }, of: string): State {
  const switched = Object.fromEntries(Object.entries(now.switched).filter(([, { isDone }]) => !isDone));
  if (answer.status === "error") return { ...now, switched, problem: answer.error.message };
  const isSame = (project: string) => {
    const [before, after] = [now.packs, answer.data].map((packs) => packs?.find((pack) => pack.project === project));
    return !before || (before.file === after?.file && before.stamp === after.stamp);
  };
  // A pack that has another file now is not the one that had a newer build.
  const updates = now.updates && { ...now.updates, newer: now.updates.newer.filter(isSame) };
  return { ...now, packs: answer.data, of, updates, switched, problem: "" };
}

/**
 * The resource packs of an instance and which have a newer build, and why nobody can say so. Both are looked at again
 * when the player comes back to the window, when `ending` changes, and when the player asks for it. The game can have
 * changed which are on each time.
 */
export function useInstancePacks(id: string, ending: string) {
  const [state, setState] = useState<State>({ problem: "", notChecked: "", switched: {}, isChecked: false });
  const [looks, setLooks] = useState(0);
  /** The next look asks Modrinth also when its last answer is only minutes old. */
  const isAnew = useRef(false);
  /** The number of the last look. An answer to one before it says nothing any more. */
  const last = useRef(0);

  const lookAgain = useCallback(() => setLooks((before) => before + 1), []);
  const checkNow = () => {
    isAnew.current = true;
    setState((now) => ({ ...now, updates: undefined, notChecked: "", isChecked: false }));
    lookAgain();
  };
  const lookAtThePacks = async () => {
    const mine = ++last.current;
    const answer = await commands.instancePacks(id);
    if (mine === last.current) setState((now) => seen(now, answer, ending));
  };
  useEffect(() => {
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, [lookAgain]);

  useEffect(() => {
    let active = true;
    const anew = isAnew.current;
    isAnew.current = false;
    const look = async () => {
      const mine = ++last.current;
      const answer = await commands.instancePacks(id);
      if (active && mine === last.current) setState((now) => seen(now, answer, ending));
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

  /** Turns a pack on or off. The switch shows it at once. The answer is why it could not be done. */
  const turn = async ({ file }: InstancePack, isOn: boolean) => {
    const say = (isDone: boolean) => setState((now) => ({ ...now, switched: { ...now.switched, [file]: { isOn, isDone } } }));
    say(false);
    const answer = await commands.changePack(id, file, isOn ? "turnOn" : "turnOff");
    say(true);
    await lookAtThePacks();
    return answer.status === "ok" ? "" : answer.error.message;
  };

  /** Lets a pack that is on change places with the one above it or below it. The answer is as above. */
  const move = async ({ file }: InstancePack, isUp: boolean) => {
    const answer = await commands.movePack(id, file, isUp);
    await lookAtThePacks();
    return answer.status === "ok" ? "" : answer.error.message;
  };

  return { ...state, lookAgain, checkNow, lookAtThePacks, turn, move };
}
