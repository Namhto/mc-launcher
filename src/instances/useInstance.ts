import { useEffect, useState } from "react";
import { commands, type Instance, type InstanceChange } from "../core/bindings";
import { makeKept } from "../parts/useKept";
import { say } from "../text/say";

const { useKept, whenSaved } = makeKept<string, Instance, InstanceChange>({
  read: async (id) => {
    const answer = await commands.instances();
    if (answer.status === "error") return { problem: answer.error.message };
    const state = answer.data.all.find((one) => one.id === id);
    // Its file may be there and of no use.
    const unusable = answer.data.unusable.find((one) => one.id === id);
    return { state, problem: state ? "" : (unusable?.problem.message ?? say("instance.gone")) };
  },
  save: async (id, change) => {
    const answer = await commands.changeInstance(id, change);
    return answer.status === "ok" ? "" : answer.error.message;
  },
  changed: (instance, change) =>
    change.type === "memory"
      ? { ...instance, java: { ...instance.java, memoryMb: change.data } }
      : { ...instance, [change.type]: change.data },
});

/** Done when no change of an instance waits any more. */
export const instancesAreSaved = whenSaved;

/**
 * One instance, once the core has given it, and a way to change a setting of it. It is looked at again
 * when the player comes back to the window, and when `ending` is another number.
 */
export function useInstance(id: string, ending: number) {
  const [visits, setVisits] = useState(0);
  useEffect(() => {
    const onFocus = () => setVisits((before) => before + 1);
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  const { state: instance, ...rest } = useKept(id, `${visits} ${ending}`);
  return { instance, ...rest };
}
