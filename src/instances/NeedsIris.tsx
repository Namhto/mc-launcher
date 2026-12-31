import type { IrisPlan, ModProblem, Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { problemInWords } from "../parts/InstallQuestion";
import { UpdateButton } from "../parts/UpdateButton";
import { openHere } from "../shell/openHere";
import { MODDED } from "../shell/route";
import { size } from "../tasks/format";
import { say } from "../text/say";

interface Props {
  /** The version of the game. */
  version: string;
  /** Whether the instance has Fabric already. */
  hasLoader: boolean;
  /** What it lacks, once that is known, or why nobody knows. */
  plan: IrisPlan | undefined;
  problem: string;
  /** The task that adds it, while it goes on. */
  task: Task | undefined;
  /** It was added, and the instance is being looked at. */
  isDone: boolean;
  onAdd: (despite: boolean) => void;
  onHide: () => void;
  onAskAgain: () => void;
}

/** "Fabric, Iris and Sodium" */
const all = (names: string[]) =>
  names.length < 2 ? names.join() : say("needs-iris.and", { names: names.slice(0, -1).join(", "), last: names.at(-1)! });

const inWords = (problem: ModProblem) =>
  problem.type === "unfinished"
    ? say(problem.data.stage === "beta" ? "needs-iris.beta" : "needs-iris.alpha", { name: problem.data.needed.name })
    : problemInWords(problem);

/** Why the shader packs of an instance do nothing yet, and one press that changes it, as on the mockup "ShaderPacks". */
export function NeedsIris({ version, hasLoader, plan, problem, task, isDone, onAdd, onHide, onAskAgain }: Props) {
  const comes = plan?.type === "ready" ? plan.data : undefined;
  const names = comes ? [...(comes.addsFabric ? [say("needs-iris.fabric")] : []), ...comes.mods] : [];
  // What is in the instance already is only turned off.
  const isOff = comes !== undefined && !comes.addsFabric && comes.bytes === 0;
  const lines = (): string[] => {
    if (problem) return [say("needs-iris.ignored"), problem];
    if (plan?.type === "noFabric") return [say("needs-iris.no-fabric", { version })];
    if (plan?.type === "noBuild") return [say("needs-iris.no-build", { names: all(plan.data), version, count: plan.data.length })];
    return [
      say("needs-iris.ignored"),
      ...(hasLoader ? [] : [say("needs-iris.stays")]),
      ...(comes && comes.wakes > 0 ? [say("needs-iris.wakes", { count: comes.wakes })] : []),
      ...(comes?.problems.map(inWords) ?? []),
      ...(comes && comes.bytes > 0 ? [say("needs-iris.size", { size: size(comes.bytes) })] : []),
    ];
  };
  // Nothing that the player does here helps.
  const isHopeless = !problem && (plan?.type === "noFabric" || plan?.type === "noBuild");
  const words = !comes ? say("needs-iris.asking") : say(isOff ? "needs-iris.turn-on" : "needs-iris.add", { names: all(names) });
  return (
    <section aria-label={say("needs-iris.name")} className="instance-mods-notice needs-iris">
      <p>
        <strong>{say(hasLoader ? "needs-iris.title" : "needs-iris.title.vanilla")}</strong>
        <span>{lines().join(" ")}</span>
      </p>
      <div>
        {!task && !isDone && !isHopeless && (
          <Button onClick={onHide}>{say(hasLoader ? "needs-iris.hide" : "needs-iris.hide.vanilla")}</Button>
        )}
        {problem && !task ? (
          <Button onClick={onAskAgain}>{say("browse.try-again")}</Button>
        ) : plan?.type === "noFabric" ? (
          <ButtonLink href={MODDED} onClick={openHere}>
            {say("no-fabric.new-instance")}
          </ButtonLink>
        ) : (
          !isHopeless && (
            <UpdateButton
              words={words}
              label={words}
              name={say("needs-iris.name")}
              task={task}
              isWaiting={!comes || isDone}
              onUpdate={() => onAdd(comes!.problems.length > 0)}
            />
          )
        )}
      </div>
    </section>
  );
}
