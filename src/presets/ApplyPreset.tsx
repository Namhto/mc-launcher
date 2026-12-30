import { type RefObject, useEffect, useId, useRef, useState } from "react";
import { commands, type Instance, type PlannedMod, type PresetPlanSeen, type PresetSeen } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { Button, ButtonLink } from "../parts/Button";
import { Dropdown } from "../parts/Dropdown";
import { FormFoot } from "../parts/FormFoot";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { useIsThere } from "../parts/useIsThere";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfAddToPreset, addressOfInstance, addressOfPreset, MODDED } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { size } from "../tasks/format";
import { inShort, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import "./applyPreset.css";
import { PlanInFull, PlanInShort } from "./PlanInWords";
import { usePlan } from "./usePlan";
import { usePresets } from "./usePresets";

interface Props {
  /** The preset, when the player came from it. */
  preset?: string;
  /** The instance, when the player came from that one. */
  instance?: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** What a preset will do to an instance, and the button that does it, as the mockup "ApplyPreset". */
export function ApplyPreset({ preset: from, instance: to, heading }: Props) {
  const { presets, problem: noPresets } = usePresets();
  const { instances, problem: noInstances } = useInstances();
  const [chosenPreset, setChosenPreset] = useState(from);
  const [chosenInstance, setChosenInstance] = useState(to);

  const all = presets?.all ?? [];
  // Mods need a loader.
  const modded = (instances?.all ?? []).filter(({ loader }) => loader);
  // One that the player came from and that is gone is not replaced by another one.
  const preset = chosenPreset === undefined ? all[0] : all.find(({ id }) => id === chosenPreset);
  const instance = chosenInstance === undefined ? modded[0] : modded.find(({ id }) => id === chosenInstance);
  const isKnown = presets !== undefined && instances !== undefined;
  const back =
    to === undefined
      ? { name: preset?.name ?? say("screen.presets"), address: from === undefined ? addressOf("presets") : addressOfPreset(from) }
      : { name: instances?.all.find(({ id }) => id === to)?.name ?? to, address: addressOfInstance(to, "mods") };

  return (
    <>
      <ScreenHead
        name={from !== undefined && preset ? say("apply.title", { name: preset.name }) : say("apply.title.any")}
        line={say("apply.line")}
        from={back}
        heading={heading}
      />
      <Problem>{noPresets || noInstances}</Problem>
      {isKnown && (
        <>
          {(from === undefined || modded.length > 0) && (
            <Rows>
              {from === undefined && all.length > 0 && (
                <Choice name={say("apply.preset")} all={all} value={preset?.id} onChange={setChosenPreset} />
              )}
              {modded.length > 0 && <Choice name={say("apply.to")} all={modded} value={instance?.id} onChange={setChosenInstance} />}
            </Rows>
          )}
          {all.length === 0 && from === undefined ? (
            <NotYet text={say("apply.no-preset")} button={say("apply.to-presets")} address={addressOf("presets")} />
          ) : !preset ? (
            <Problem>{say("presets.gone")}</Problem>
          ) : modded.length === 0 ? (
            <NotYet text={say("apply.no-instance")} button={say("no-fabric.new-instance")} address={MODDED} />
          ) : !instance ? (
            <Problem>{say("apply.instance-gone")}</Problem>
          ) : preset.entries.length === 0 ? (
            <NotYet text={say("presets.empty")} button={say("mods.title")} address={addressOfAddToPreset(preset.id)} />
          ) : (
            <Review key={JSON.stringify([preset.id, instance.id])} preset={preset} instance={instance} back={back.address} />
          )}
        </>
      )}
    </>
  );
}

interface OfAChoice {
  name: string;
  all: { id: string; name: string }[];
  value: string | undefined;
  onChange: (id: string) => void;
}

/** A preset or an instance, by its name. */
function Choice({ name, all, value, onChange }: OfAChoice) {
  const id = useId();
  return (
    <Row name={<span id={id}>{name}</span>}>
      <Dropdown labelledBy={id} options={Object.fromEntries(all.map((one) => [one.id, one.name]))} value={value ?? ""} onChange={onChange} />
    </Row>
  );
}

/** What is missing before a preset can be applied, and where the player gets it. */
const NotYet = ({ text, button, address }: { text: string; button: string; address: string }) => (
  <div className="not-here-yet">
    <p>{text}</p>
    <ButtonLink href={address} onClick={openHere}>
      {button}
    </ButtonLink>
  </div>
);

/** The plan for one preset and one instance. */
function Review({ preset, instance, back }: { preset: PresetSeen; instance: Instance; back: string }) {
  /** The projects that the player does without. */
  const [skipped, setSkipped] = useState<string[]>([]);
  const [looks, setLooks] = useState(0);
  const [refused, setRefused] = useState("");
  /** The number of the task that the player began here. */
  const [started, setStarted] = useState<number>();
  const isBeginning = useRef(false);
  const isThere = useIsThere();
  const task = useTasks().find(({ id }) => id === started);
  const state = task?.state.type;
  // When it has ended, the plan is another one.
  const { plan, problem, isAsking } = usePlan(instance.id, preset.id, skipped, `${looks} ${task?.ending ?? 0}`);

  useEffect(() => {
    if (state === "finished") window.location.hash = addressOfInstance(instance.id, "mods");
  }, [state, instance.id]);

  const isWorking = started !== undefined && (!task || isGoing(task) || state === "finished");
  const failed = task?.state.type === "failed" ? task.state.error.message : "";

  const decide = ({ project }: PlannedMod, isWanted: boolean) => {
    if (isWorking) return;
    setRefused("");
    setSkipped((before) => [...before.filter((one) => one !== project), ...(isWanted ? [] : [project])]);
  };
  const apply = async () => {
    if (!plan || isAsking || isBeginning.current) return;
    isBeginning.current = true;
    setRefused("");
    const answer = await commands.applyPreset(instance.id, preset.id, skipped, plan.token);
    isBeginning.current = false;
    if (!isThere()) return;
    const why = whyNotBegun(answer);
    setRefused(why);
    // Something about the mods can be another one than what the player has seen.
    if (why) setLooks((before) => before + 1);
    if (answer.status === "ok" && answer.data.type === "task") setStarted(answer.data.data);
  };

  return (
    <>
      <Problem toView>{refused || failed}</Problem>
      <div className="apply-news">
        <Problem>{problem}</Problem>
        {problem && <Button onClick={() => setLooks((before) => before + 1)}>{say("browse.try-again")}</Button>}
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status">{isAsking && !plan && say("apply.looking")}</p>
      </div>
      {plan && (
        <>
          <PlanInShort plan={plan} skipped={skipped} onDecide={decide} />
          <PlanInFull plan={plan} />
          <FormFoot line={isAsking ? say("apply.looking") : whatComes(plan)}>
            <ButtonLink href={back} onClick={openHere}>
              {say("dialog.cancel")}
            </ButtonLink>
            {isWorking ? (
              <Button
                progress={task?.percent ?? null}
                aria-label={say("task.open-tray", { task: task ? inShort(task) : say("task.applying"), name: preset.name })}
                onClick={openTray}
              >
                <span>{task ? inShort(task) : say("task.applying")}</span>
              </Button>
            ) : (
              plan.changes && (
                <Button primary aria-disabled={isAsking || undefined} onClick={() => void apply()}>
                  {plan.files > 0 ? say("apply.install", { count: plan.files }) : say("apply.do")}
                </Button>
              )
            )}
          </FormFoot>
        </>
      )}
    </>
  );
}

/** What has to be fetched. */
const whatComes = ({ files, bytes }: PresetPlanSeen) => (files > 0 ? say("apply.files", { count: files, size: size(bytes) }) : say("apply.no-files"));
