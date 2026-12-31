import { type ReactNode, type RefObject, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type Instance, type PresetPlanSeen, type PresetSeen } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { Button, ButtonLink } from "../parts/Button";
import { Dropdown } from "../parts/Dropdown";
import { FormFoot } from "../parts/FormFoot";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { useWithoutFabric } from "../parts/useFabric";
import { Row, Rows } from "../parts/Rows";
import { useIsThere } from "../parts/useIsThere";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfAddToPreset, addressOfInstance, addressOfNewWith, addressOfPreset } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { size } from "../tasks/format";
import { inShort, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import "./applyPreset.css";
import { lastApplied, setLastApplied } from "./lastApplied";
import { packsToFetch, PlanInFull, PlanInShort } from "./PlanInWords";
import { hasJava } from "./PresetJava";
import { usePlan } from "./usePlan";
import { usePresets } from "./usePresets";
import { hasMods, partFor } from "./whatIsIn";

interface Props {
  /** The preset, when the player came from it. */
  preset?: string;
  /** They came from its row in the list. */
  isFromList?: boolean;
  /** The instance, when the player came from that one. With both, that is a new one, made to have this preset. */
  instance?: string;
  /** The preset that is chosen at first, when the player comes back to the choice. */
  chosen?: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** What a preset will do to an instance, and the button that does it, as the mockup "ApplyPreset". */
export function ApplyPreset({ preset: from, isFromList = false, instance: to, chosen, heading }: Props) {
  const { presets, problem: noPresets } = usePresets();
  const { instances, problem: noInstances } = useInstances();
  const [chosenPreset, setChosenPreset] = useState(from ?? chosen);
  const [chosenInstance, setChosenInstance] = useState(to);

  const all = presets?.all ?? [];
  const there = instances?.all ?? [];
  // One that the player came from and that is gone is not replaced by another one.
  const preset = chosenPreset === undefined ? all[0] : all.find(({ id }) => id === chosenPreset);
  // The first one is one that can get something from it, and that has Fabric already when it needs that. Shader packs come
  // without Fabric too, but Iris cannot come with them then.
  const isWithout = ({ presets }: Instance) => preset !== undefined && !presets.includes(preset.id);
  const needsFabric = preset !== undefined && hasMods(preset);
  const wantsFabric = needsFabric || preset?.entries.some(({ kind }) => kind === "shaderpack") === true;
  const isReady = ({ loader }: Instance) => !!loader || !wantsFabric;
  const without = useWithoutFabric(there.filter((one) => !isReady(one)).map(({ game }) => game.version));
  const hasNoFabric = (one: Instance) => !isReady(one) && without?.includes(one.game.version) === true;
  const isOut = (one: Instance) => needsFabric && hasNoFabric(one);
  const others = without && there.filter((one) => !hasNoFabric(one));
  const first = there.find((one) => isWithout(one) && isReady(one)) ?? (others && (others.find(isWithout) ?? others[0] ?? there[0]));
  if (chosenInstance === undefined && first && preset) setChosenInstance(first.id);
  const instance = there.find(({ id }) => id === chosenInstance);
  const notFor = ({ game }: Instance) => say("new-instance.modded.not-for", { version: game.version });
  /** What there is to know about an instance before it is chosen. */
  const about = (one: Instance) => (isOut(one) ? notFor(one) : hasNoFabric(one) ? say("apply.iris.no-fabric", { version: one.game.version }) : !isReady(one) ? say("apply.adds-fabric") : preset && !isWithout(one) ? say("apply.has-it") : undefined);
  const isKnown = presets !== undefined && instances !== undefined;
  const back =
    to === undefined
      ? from === undefined || isFromList
        ? { name: say("screen.presets"), address: addressOf("presets") }
        : { name: preset?.name ?? say("screen.presets"), address: addressOfPreset(from) }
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
          {(from === undefined || there.length > 0) && (
            <Rows>
              {from === undefined && all.length > 0 && (
                <Choice name={say("apply.preset")} all={all} value={preset?.id} onChange={setChosenPreset} />
              )}
              {there.length > 0 && (
                <Choice
                  name={say("apply.to")}
                  all={there}
                  lines={Object.fromEntries(there.map((one) => [one.id, about(one)]))}
                  greyed={there.filter(isOut).map(({ id }) => id)}
                  value={instance?.id}
                  onChange={setChosenInstance}
                >
                  {/* One that was just made for this preset needs no other one. */}
                  {preset && !(from !== undefined && to !== undefined) && (
                    <ButtonLink href={addressOfNewWith(preset.id, to)} onClick={openHere}>
                      <Icon size={16} strokeWidth={2.5}>
                        <path d="M12 5v14M5 12h14" />
                      </Icon>
                      {say("new-instance.title")}
                    </ButtonLink>
                  )}
                </Choice>
              )}
            </Rows>
          )}
          {all.length === 0 && from === undefined ? (
            <NotYet text={say("apply.no-preset")} button={say("apply.to-presets")} address={addressOf("presets")} />
          ) : !preset ? (
            <Problem>{say("presets.gone")}</Problem>
          ) : there.length === 0 ? (
            <NotYet text={say("apply.no-instance")} button={say("new-instance.title")} address={addressOfNewWith(preset.id)} />
          ) : chosenInstance === undefined ? (
            // Which instances can have it is being asked.
            <p role="status">{say("apply.looking")}</p>
          ) : !instance ? (
            <Problem>{say("apply.instance-gone")}</Problem>
          ) : isOut(instance) ? (
            <div className="not-here-yet">
              <p>{`${notFor(instance)} ${say("new-instance.preset.without")}`}</p>
            </div>
          ) : preset.entries.length === 0 && !hasJava(preset.java) ? (
            <NotYet text={say("presets.empty")} button={say("mods.title")} address={addressOfAddToPreset(preset.id, "mods")} />
          ) : (
            <Review key={JSON.stringify([preset.id, instance.id])} preset={preset} instance={instance} back={back.address} heading={heading} />
          )}
        </>
      )}
    </>
  );
}

interface OfAChoice {
  name: string;
  all: { id: string; name: string }[];
  /** What there is to know about some of them. */
  lines?: Record<string, string | undefined>;
  /** Those that cannot be chosen. Their line says why. */
  greyed?: string[];
  value: string | undefined;
  onChange: (id: string) => void;
  /** What stands beside the choice. */
  children?: ReactNode;
}

/** A preset or an instance, by its name. */
function Choice({ name, all, lines, greyed, value, onChange, children }: OfAChoice) {
  const id = useId();
  return (
    <Row name={<span id={id}>{name}</span>}>
      <Dropdown labelledBy={id} options={new Map(all.map((one) => [one.id, one.name]))} lines={lines} greyed={greyed} value={value ?? ""} onChange={onChange} />
      {children}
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

/** What came of the task that the player began here. */
interface Ending {
  id: number;
  /** The number of the ending. A task that is tried again has another one. */
  number: number;
  isDone: boolean;
  /** Why it failed. */
  failed: string;
  /** That the player stopped it. */
  stopped: string;
}

interface OfAReview {
  preset: PresetSeen;
  instance: Instance;
  /** Where the player came from. */
  back: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** The plan for one preset and one instance. */
function Review({ preset, instance, back, heading }: OfAReview) {
  /** The projects that the player does without. */
  const [skipped, setSkipped] = useState<string[]>([]);
  const [looks, setLooks] = useState(0);
  const tasks = useTasks().filter((task) => task.instance?.id === instance.id);
  // Whatever ended there can have changed the mods, so the plan is another one.
  const { plan, problem, isAsking } = usePlan({ instance: instance.id }, preset.id, skipped, `${looks} ${lastEnding(tasks)}`);
  const [refused, setRefused] = useState("");
  /** The number of the task that the player began here, and what came of it. It can leave the tray at any time. */
  const [started, setStarted] = useState<number>();
  const [ending, setEnding] = useState<Ending>();
  const isBeginning = useRef(false);
  const isThere = useIsThere();

  const going = tasks.findLast((task) => task.instance?.work === "apply" && isGoing(task));
  const last = lastApplied();
  // The player has left the screen and is back.
  if (going && going.id !== started && last?.task === going.id && last.preset === preset.id) setStarted(going.id);
  const task = tasks.find(({ id }) => id === started);
  if (task && !isGoing(task) && (ending?.id !== task.id || ending.number !== (task.ending ?? 0))) {
    const state = task.state.type;
    setEnding({ id: task.id, number: task.ending ?? 0, isDone: state === "finished", failed: state === "failed" ? lineOf(task) : "", stopped: state === "cancelled" ? lineOf(task) : "" });
  }
  const end = started !== undefined && ending?.id === started && !(task && isGoing(task)) ? ending : undefined;
  const isWorking = going !== undefined || (started !== undefined && !end) || end?.isDone === true;

  // What changed is seen there.
  const part = partFor(preset);
  useEffect(() => {
    if (end?.isDone) {
      setLastApplied({ task: end.id, instance: instance.id, preset: preset.id });
      window.location.hash = addressOfInstance(instance.id, part);
    }
    // It is said here, and not once more in the mods.
    else if (end) setLastApplied(undefined);
  }, [end, instance.id, preset.id, part]);

  /** The player has pressed something here, which can go away with what comes of it. */
  const wasPressed = useRef(false);
  useLayoutEffect(() => {
    if (!wasPressed.current || document.activeElement !== document.body) return;
    wasPressed.current = false;
    heading.current?.focus({ preventScroll: true });
  });

  /** What was said before is not the answer to what comes now. */
  const forget = () => {
    setRefused("");
    setStarted(undefined);
    wasPressed.current = true;
  };
  const decide = (project: string, isWanted: boolean) => {
    if (isWorking) return;
    forget();
    setSkipped((before) => [...before.filter((one) => one !== project), ...(isWanted ? [] : [project])]);
  };
  const apply = async () => {
    if (!plan || isAsking || isBeginning.current) return;
    isBeginning.current = true;
    forget();
    const answer = await commands.applyPreset(instance.id, preset.id, skipped, plan.token);
    isBeginning.current = false;
    if (answer.status === "ok" && answer.data.type === "task") setLastApplied({ task: answer.data.data, instance: instance.id, preset: preset.id });
    if (!isThere()) return;
    const why = whyNotBegun(answer);
    setRefused(why);
    // Something about the mods can be another one than what the player has seen.
    if (why) setLooks((before) => before + 1);
    if (answer.status === "ok" && answer.data.type === "task") setStarted(answer.data.data);
  };
  const shown = going ?? task;
  const words = shown && isGoing(shown) ? inShort(shown) : say("task.applying");

  return (
    <>
      <Problem toView>{refused || end?.failed}</Problem>
      <div className="apply-news">
        <Problem>{problem}</Problem>
        {problem && (
          <Button
            onClick={() => {
              wasPressed.current = true;
              setLooks((before) => before + 1);
            }}
          >
            {say("browse.try-again")}
          </Button>
        )}
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status">{end?.stopped || (isAsking && !plan && say("apply.looking"))}</p>
      </div>
      {plan && (
        <>
          <PlanInShort plan={plan} skipped={skipped} onDecide={decide} />
          <PlanInFull plan={plan} onPage={(project) => void commands.openModPage(project).then((answer) => setRefused(answer.status === "ok" ? "" : answer.error.message))} />
          <FormFoot line={isAsking ? say("apply.looking") : whatComes(plan)}>
            <ButtonLink href={back} onClick={openHere}>
              {say("dialog.cancel")}
            </ButtonLink>
            {isWorking ? (
              <Button progress={shown?.percent ?? null} aria-label={say("task.open-tray", { task: words, name: instance.name })} onClick={openTray}>
                <span>{words}</span>
              </Button>
            ) : (
              plan.changes && (
                <Button primary aria-disabled={isAsking || undefined} onClick={() => void apply()}>
                  {install(plan)}
                </Button>
              )
            )}
          </FormFoot>
        </>
      )}
    </>
  );
}

/** What the button does, for what is fetched. */
function install(plan: PresetPlanSeen): string {
  const { files: count } = plan;
  const packs = packsToFetch(plan);
  if (count === 0) return say("apply.do");
  if (packs === 0) return say("apply.install", { count });
  return packs === count ? say("apply.install-packs", { count }) : say("apply.install-files", { count });
}

/** What has to be fetched. */
const whatComes = ({ files, bytes }: PresetPlanSeen) => (files > 0 ? say("apply.files", { count: files, size: size(bytes) }) : say("apply.no-files"));
