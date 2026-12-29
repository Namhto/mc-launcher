import type { ModPlan, ModProblem } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { say } from "../text/say";

/** Asks whether a mod is wanted that may not work. */
export function InstallQuestion({ plan, onAnswer }: { plan: ModPlan; onAnswer: (goesOn: boolean) => void }) {
  return (
    <Dialog
      title={say("mods.ask.title", { name: plan.name })}
      action={say("mods.ask.do")}
      problem=""
      onAction={() => onAnswer(true)}
      onClose={() => onAnswer(false)}
    >
      {plan.problems.map((problem) => (
        <p key={JSON.stringify(problem)}>{problemInWords(problem)}</p>
      ))}
    </Dialog>
  );
}

/** What the source says against a build. */
export function problemInWords({ type, data }: ModProblem): string {
  switch (type) {
    case "incompatible":
      return say("mods.ask.incompatible", data);
    case "unfinished":
      return say(data.stage === "beta" ? "mods.ask.beta" : "mods.ask.alpha", { name: data.name });
    case "missing":
      return say("mods.ask.missing", { by: data.neededBy, name: data.name });
    case "gone":
      return say("mods.ask.gone", { by: data.neededBy });
  }
}
