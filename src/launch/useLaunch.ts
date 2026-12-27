import { useEffect, useEffectEvent, useState } from "react";
import { commands, type Launch } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { goToLogs } from "../shell/route";

/** How the last launch of an instance got on. Nothing while the core has not answered, and `null` without a launch. */
export function useLaunch(instance: string): Launch | null | undefined {
  const [launch, setLaunch] = useState<Launch | null>();
  useEffect(() => {
    let active = true;
    // What an event tells is newer than the answer.
    let isTold = false;
    const changed = onCoreEvent("launch", (told) => {
      if (told.instance !== instance) return;
      isTold = true;
      setLaunch(told);
    });
    void changed.ready
      .then(() => commands.launchOf(instance))
      .then((answer) => {
        if (active && !isTold) setLaunch(answer);
      });
    return () => {
      active = false;
      changed.stop();
    };
  }, [instance]);
  return launch;
}

const hasFailed = (launch: Launch) => launch.steps.some((step) => step.state.type === "failed");

/** Opens the logs of an instance when its launch fails, while `isWanted`. */
export function useFailedLaunch(isWanted: boolean) {
  const onChange = useEffectEvent((launch: Launch) => {
    if (isWanted && hasFailed(launch)) goToLogs(launch.instance);
  });
  useEffect(() => onCoreEvent("launch", (launch) => onChange(launch)).stop, []);
}
