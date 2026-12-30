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

/** An instance that is there, or a new one of this version of the game. */
type To = { instance: string } | { game: string };

/**
 * What a preset gives in an instance. The player does without the `skipped` projects. It is asked again with every
 * other `look`. While a new answer for the same two is on its way, the one before it stays.
 */
export function usePlan(to: To | undefined, preset: string | undefined, skipped: string[], look: string) {
  const [answer, setAnswer] = useState<Answer>();
  const of = JSON.stringify([to, preset]);
  const question = JSON.stringify([to, preset, skipped, look]);
  const canAsk = to !== undefined && preset !== undefined;
  useEffect(() => {
    if (!canAsk) return;
    let isWanted = true;
    const [to, preset, skipped] = JSON.parse(question) as [To, string, string[]];
    const ask = () => ("game" in to ? commands.planNewInstance(to.game, preset) : commands.planPreset(to.instance, preset, skipped));
    // A change to the preset may still be on its way into its file.
    void afterChanges(ask).then((told) => {
      if (!isWanted) return;
      const found = told.status === "ok" ? { plan: told.data, problem: "" } : { problem: told.error.message };
      setAnswer({ of: JSON.stringify([to, preset]), question, ...found });
    });
    return () => {
      isWanted = false;
    };
  }, [canAsk, question]);
  const known = answer?.of === of ? answer : undefined;
  return { plan: known?.plan, problem: known?.problem ?? "", isAsking: canAsk && known?.question !== question };
}
