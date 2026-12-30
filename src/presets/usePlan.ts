import { useEffect, useState } from "react";
import { commands, type PresetPlanSeen } from "../core/bindings";
import { afterChanges } from "./usePresets";

/** What was found out, and the question that it answers. */
interface Answer {
  of: string;
  question: string;
  plan?: PresetPlanSeen;
  problem: string;
}

/**
 * What a preset gives in an instance. The player does without the `skipped` projects. It is asked again with every
 * other `look`. While a new answer for the same two is on its way, the one before it stays.
 */
export function usePlan(instance: string | undefined, preset: string | undefined, skipped: string[], look: string) {
  const [answer, setAnswer] = useState<Answer>();
  const of = JSON.stringify([instance, preset]);
  const question = JSON.stringify([instance, preset, skipped, look]);
  const canAsk = instance !== undefined && preset !== undefined;
  useEffect(() => {
    if (!canAsk) return;
    let isWanted = true;
    const [instance, preset, skipped] = JSON.parse(question) as [string, string, string[]];
    // A change to the preset may still be on its way into its file.
    void afterChanges(() => commands.planPreset(instance, preset, skipped)).then((told) => {
      if (!isWanted) return;
      const found = told.status === "ok" ? { plan: told.data, problem: "" } : { problem: told.error.message };
      setAnswer({ of: JSON.stringify([instance, preset]), question, ...found });
    });
    return () => {
      isWanted = false;
    };
  }, [canAsk, question]);
  const known = answer?.of === of ? answer : undefined;
  return { plan: known?.plan, problem: known?.problem ?? "", isAsking: canAsk && known?.question !== question };
}
