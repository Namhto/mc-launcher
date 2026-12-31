import { commands, type PresetPlanSeen } from "../core/bindings";
import { setLastApplied } from "./lastApplied";

/** Whether a new instance simply gets all of it: there is nothing to decide, and nothing that the player should read before. */
export const isPlain = ({ mods, problems, torn, links }: PresetPlanSeen) =>
  mods.every(({ result, isOptional }) => result.type === "added" || (result.type === "ready" && !result.data.isAnother && !isOptional)) &&
  problems.length === 0 &&
  torn.length === 0 &&
  !links?.off;

/** Applies a preset to an instance that was just made. The answer says whether that has begun: with something to decide the player sees the plan first. */
export async function applyAtOnce(instance: string, preset: string): Promise<boolean> {
  const plan = await commands.planPreset(instance, preset, []);
  if (plan.status === "error" || !isPlain(plan.data)) return false;
  const begun = await commands.applyPreset(instance, preset, [], plan.data.token);
  if (begun.status === "error" || begun.data.type !== "task") return false;
  setLastApplied({ task: begun.data.data, instance, preset });
  return true;
}
