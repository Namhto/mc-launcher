import { useEffect, useState } from "react";
import { commands, type Instances } from "../core/bindings";

/**
 * The names of the worlds, by the ID of their instance. The core opens a file of each world for them, so it
 * is asked only while they are wanted. Nothing until it has answered. When it cannot say them there are
 * none, and the reason is in the log.
 */
export function useWorldNames(isWanted: boolean, instances: Instances | undefined) {
  const [names, setNames] = useState<ReadonlyMap<string, string[]>>();

  useEffect(() => {
    if (!isWanted) return;
    let isActive = true;
    void commands.worldNames().then((answer) => {
      if (isActive) setNames(new Map(answer.status === "ok" ? answer.data.map((one) => [one.instance, one.names]) : []));
    });
    return () => {
      isActive = false;
    };
  }, [isWanted, instances]);

  return names;
}
