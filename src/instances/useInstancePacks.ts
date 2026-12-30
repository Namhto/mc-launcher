import { useEffect, useState } from "react";
import { commands, type InstancePack } from "../core/bindings";

/**
 * The resource packs of an instance, and why nobody can say which there are. They are looked at again when the player
 * comes back to the window and when `ending` changes.
 */
export function useInstancePacks(id: string, ending: number) {
  const [state, setState] = useState<{ packs?: InstancePack[]; problem: string }>({ problem: "" });
  const [looks, setLooks] = useState(0);

  useEffect(() => {
    const lookAgain = () => setLooks((before) => before + 1);
    window.addEventListener("focus", lookAgain);
    return () => window.removeEventListener("focus", lookAgain);
  }, []);

  useEffect(() => {
    let active = true;
    void commands.instancePacks(id).then((answer) => {
      if (!active) return;
      setState(({ packs }) => (answer.status === "ok" ? { packs: answer.data, problem: "" } : { packs, problem: answer.error.message }));
    });
    return () => {
      active = false;
    };
  }, [id, ending, looks]);

  return state;
}
