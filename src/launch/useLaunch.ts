import { useEffect, useEffectEvent } from "react";
import { commands, type Launch } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { useFromCore } from "../core/useFromCore";
import { goToLogs } from "../shell/route";

/** How the last launch of an instance got on. Nothing while the core has not answered, and `null` without a launch. */
export const useLaunch = (instance: string): Launch | null | undefined =>
  useFromCore("launch", {
    ask: () => commands.launchOf(instance),
    isMine: (told) => told.instance === instance,
    of: instance,
  });

/** Whether the game of the last launch ran and ended with an error. */
export const hasBroken = (launch: Launch | null | undefined) =>
  launch?.steps.some(({ state }) => state.type === "failed" && state.error.code === "gameFailed") ?? false;

const hasFailed = (launch: Launch) => launch.steps.some((step) => step.state.type === "failed");

/** Whether the player is in the middle of something: what they typed is lost, or saved half done, when they are taken away. */
const isBusy = () => Boolean(document.activeElement?.matches("input, textarea, [role=combobox]") || document.querySelector("dialog[open]"));

/** Opens the logs of an instance when its launch fails, where `isWanted` says so for its ID. The card
 * says it as well. */
export function useFailedLaunch(isWanted: (instance: string) => boolean) {
  const onChange = useEffectEvent((launch: Launch) => {
    if (hasFailed(launch) && isWanted(launch.instance) && !isBusy()) goToLogs(launch.instance);
  });
  useEffect(() => onCoreEvent("launch", (launch) => onChange(launch)).stop, []);
}
