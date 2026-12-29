import { useEffect, useState } from "react";
import { commands, type Instance, type InstanceChange } from "../core/bindings";
import { makeKept } from "../parts/useKept";
import { say } from "../text/say";

/** A change that the player makes to an instance. To add Fabric is one as well, but the core chooses the loader. */
export type Change = InstanceChange | { type: "addFabric" };
/** Saves a change, and says why it was refused, or nothing. `isThere` says whether whoever asks can still say that. */
export type Ask = (change: Change, isThere: () => boolean) => Promise<string>;

const { useKept, whenSaved } = makeKept<string, Instance, Change>({
  read: async (id) => {
    const answer = await commands.instances();
    if (answer.status === "error") return { problem: answer.error.message };
    const state = answer.data.all.find((one) => one.id === id);
    // Its file may be there and of no use.
    const unusable = answer.data.unusable.find((one) => one.id === id);
    return { state, problem: state ? "" : (unusable?.problem.message ?? say("instance.gone")) };
  },
  save: async (id, change) => {
    const answer = await (change.type === "addFabric" ? commands.addFabric(id) : commands.changeInstance(id, change));
    return answer.status === "ok" ? "" : answer.error.message;
  },
  changed: (instance, change) => {
    // Nobody knows the loader before the core has answered.
    if (change.type === "addFabric") return instance;
    if (change.type === "memory") return { ...instance, java: { ...instance.java, memoryMb: change.data } };
    return { ...instance, [change.type]: change.data };
  },
});

/** Done when no change of an instance waits any more. */
export const instancesAreSaved = whenSaved;

/**
 * One instance, once the core has given it, and a way to change a setting of it. It is looked at again
 * when the player comes back to the window, and when `ending` changes.
 */
export function useInstance(id: string, ending: string) {
  const [visits, setVisits] = useState(0);
  useEffect(() => {
    const onFocus = () => setVisits((before) => before + 1);
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  const { state: instance, ...rest } = useKept(id, `${visits} ${ending}`);
  return { instance, ...rest };
}
