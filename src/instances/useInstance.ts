import { useEffect, useState } from "react";
import { commands, type Instance, type InstanceChange } from "../core/bindings";
import { makeKept } from "../parts/useKept";

/** A change that the player makes to an instance. To add Fabric is one as well, but the core chooses the loader. */
export type Change = InstanceChange | { type: "addFabric" };
/** Saves a change, and says why it was refused, or nothing. `isThere` says whether whoever asks can still say that. */
export type Ask = (change: Change, isThere: () => boolean) => Promise<string>;

/** The changes to the garbage collector and the Java options. Only the core knows what comes of them. */
const SEEN_WHEN_SAVED: Change["type"][] = ["collector", "addJavaOptions", "removeJavaOption", "dropJavaOption", "useJavaOption"];

const { useKept, whenSaved } = makeKept<string, Instance, Change>({
  read: async (id) => {
    const answer = await commands.instance(id);
    return answer.status === "ok" ? { state: answer.data, problem: "" } : { problem: answer.error.message };
  },
  save: async (id, change) => {
    const answer = await (change.type === "addFabric" ? commands.addFabric(id) : commands.changeInstance(id, change));
    return answer.status === "ok" ? "" : answer.error.message;
  },
  changed: (instance, change) => {
    if (change.type === "addFabric" || SEEN_WHEN_SAVED.includes(change.type)) return instance;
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
