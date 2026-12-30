import { useEffect, useRef, useState } from "react";
import type { Instance, Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { useFabric } from "../parts/useFabric";
import { useIsThere } from "../parts/useIsThere";
import { ApplyAPreset, PresetComes } from "../presets/ApplyAPreset";
import { isApplying, lastApplied, useSaysTheLastApplied } from "../presets/lastApplied";
import { openHere } from "../shell/openHere";
import { addressOfAddMods, addressOfInstance, MODDED } from "../shell/route";
import { lineOf } from "../tasks/lineOf";
import { say } from "../text/say";
import type { Ask } from "./useInstance";

interface Props {
  instance: Instance;
  tasks: Task[];
  ask: Ask;
  /** The player is asked something about the instance. */
  isInQuestion: boolean;
  /** The player wants Fabric. */
  onAdd: () => void;
}

/** The Mods tab of a Vanilla instance: what mods need, and one press that adds it, as the mockup "EmptyStates". */
export function NoFabric({ instance, tasks, ask, isInQuestion, onAdd }: Props) {
  const { id, game, mods } = instance;
  const { version } = game;
  const { versions, asking, problem } = useFabric(version);
  const isNotFor = !versions && !asking && !problem;
  const [refused, setRefused] = useState("");
  const [isBusy, setBusy] = useState(false);
  const isThere = useIsThere();
  /** A preset brings Fabric along. The player can have left its plan before it was done. */
  const [applied] = useState(lastApplied);
  useSaysTheLastApplied(id, tasks);
  const last = tasks.find((task) => task.id === applied?.task && task.instance?.id === id);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  /** The same when Fabric is there, which can take a while. */
  const isHeld = useRef(isInQuestion);
  useEffect(() => {
    isHeld.current = isInQuestion;
  }, [isInQuestion]);

  const add = async () => {
    if (isBusy) return;
    setBusy(true);
    setRefused("");
    onAdd();
    const why = await ask({ type: "addFabric" }, isThere).finally(() => setBusy(false));
    if (why) return setRefused(why);
    // Mods that were there are in the tab now. Without any the next step is to choose some, unless the player does something else.
    if (mods === 0 && !isHeld.current && window.location.hash === addressOfInstance(id, "mods")) window.location.hash = addressOfAddMods(id);
  };

  return (
    <section aria-label={say("instance-mods.title")} className="instance-mods">
      <Problem toView>{refused || failed}</Problem>
      {isApplying(tasks, id) ? (
        <PresetComes />
      ) : (
        <div className="not-here-yet">
          <Icon size={26}>
            <path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" />
            <path d="m4 7 8 4 8-4M12 11v10" />
          </Icon>
          <h2>{mods > 0 ? say("no-fabric.mods.title", { count: mods }) : say("no-fabric.title")}</h2>
          <p>{isNotFor ? say("no-fabric.not-for", { version }) : say("no-fabric.line")}</p>
          {isNotFor ? (
            <ButtonLink href={MODDED} onClick={openHere}>
              {say("no-fabric.new-instance")}
            </ButtonLink>
          ) : (
            <div className="not-here-yet-ways">
              <Button aria-disabled={isBusy} onClick={() => void add()}>
                {mods === 0 && (
                  <Icon size={16} strokeWidth={2.5}>
                    <path d="M12 5v14M5 12h14" />
                  </Icon>
                )}
                {isBusy ? say("no-fabric.adding") : say(mods > 0 ? "fabric.add" : "no-fabric.add")}
              </Button>
              {/* It brings Fabric along. */}
              {mods === 0 && !isBusy && <ApplyAPreset instance={id} />}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
