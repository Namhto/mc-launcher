import { useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type PlannedMod, type PresetPlanSeen, type PresetSeen } from "../core/bindings";
import { Button } from "../parts/Button";
import { Dropdown } from "../parts/Dropdown";
import { Problem } from "../parts/Problem";
import { PlanInFull } from "../presets/PlanInWords";
import { hasJava } from "../presets/PresetJava";
import { usePlan } from "../presets/usePlan";
import { whatIsIn } from "../presets/whatIsIn";
import { say } from "../text/say";
import "./presetChoice.css";

/** The entry for a player who wants none. No file of a preset has an empty name. */
const NONE = "";

/** Nobody has decided about a mod yet. */
const ALL_OF_THEM: string[] = [];

/** What a preset gives in a new instance of this version of the game. */
export function useNewPlan(game: string | undefined, preset: PresetSeen | undefined) {
  const [looks, setLooks] = useState(0);
  // Without a mod there is nothing to find out. A preset can be another one when the player comes back to the window.
  const isAsked = preset !== undefined && preset.entries.length > 0 && game !== undefined;
  const about = JSON.stringify([looks, preset?.builds, preset?.entries]);
  const found = usePlan(isAsked ? { game } : undefined, preset?.id, ALL_OF_THEM, about);
  return { ...found, askAgain: () => setLooks((before) => before + 1) };
}

interface Props {
  presets: PresetSeen[];
  /** The chosen one, or nothing. */
  value: PresetSeen | undefined;
  onChange: (preset: string | undefined) => void;
  /** What the chosen one gives. */
  found: ReturnType<typeof useNewPlan>;
}

/** The preset to start from, and what it gives for the chosen version of the game. */
export function PresetChoice({ presets, value, onChange, found }: Props) {
  const { plan, problem, isAsking, askAgain } = found;
  const id = useId();
  const line = useRef<HTMLParagraphElement>(null);
  const [notOpened, setNotOpened] = useState("");
  const options = new Map([[NONE, say("new-instance.preset.none")]]);
  for (const preset of presets) options.set(preset.id, say("new-instance.preset.named", { name: preset.name, parts: whatIsIn(preset) }));
  const hasOnlyJava = value?.entries.length === 0 && hasJava(value.java);
  const said = isAsking ? say("apply.looking") : hasOnlyJava ? say("new-instance.preset.only-java") : problem || (plan && inOneLine(plan, value !== undefined && hasJava(value.java)));

  /** What comes of the choice is brought into view: in the smallest window it is below the edge. */
  const news = useRef<HTMLDivElement>(null);
  const wasChosen = useRef(false);
  useLayoutEffect(() => {
    if (!wasChosen.current) return;
    if (said) news.current?.scrollIntoView({ block: "nearest" });
    if (!isAsking) wasChosen.current = false;
  }, [said, isAsking]);

  const onPage = async (project: string) => {
    const answer = await commands.openModPage(project);
    setNotOpened(answer.status === "ok" ? "" : answer.error.message);
  };
  return (
    <section className="new-instance-part preset-choice" aria-labelledby={id}>
      <h2 id={id}>{say("new-instance.preset")}</h2>
      <Dropdown
        labelledBy={id}
        options={options}
        value={value?.id ?? NONE}
        onChange={(chosen) => {
          wasChosen.current = true;
          setNotOpened("");
          onChange(chosen || undefined);
        }}
      />
      <Problem toView>{notOpened}</Problem>
      <div className="versions-news" ref={news}>
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status" ref={line} tabIndex={-1}>
          {said}
        </p>
        {problem && !isAsking && (
          <Button
            onClick={() => {
              // The button goes away, and the answer comes in the line.
              line.current?.focus();
              askAgain();
            }}
          >
            {say("versions.try-again")}
          </Button>
        )}
      </div>
      {plan && <PlanInFull plan={plan} onPage={(project) => void onPage(project)} />}
    </section>
  );
}

/** "For 26.4.1: 10 are ready, 1 is a beta, 2 are not there yet." */
function inOneLine({ game: version, mods, files }: PresetPlanSeen, isWithJava: boolean): string {
  /** These mods in words, when there are any. */
  const some = (is: (result: PlannedMod["result"]) => boolean, words: (values: { count: number }) => string) => {
    const count = mods.filter(({ result }) => is(result)).length;
    return count > 0 ? [words({ count })] : [];
  };
  const parts = [
    ...some(({ type }) => type === "ready", (values) => say("new-instance.preset.ready", values)),
    ...some((result) => result.type === "unfinished" && result.data.stage !== "alpha", (values) => say("new-instance.preset.beta", values)),
    ...some((result) => result.type === "unfinished" && result.data.stage === "alpha", (values) => say("new-instance.preset.alpha", values)),
    ...some(({ type }) => type === "missing", (values) => say("new-instance.preset.missing", values)),
    ...some(({ type }) => type === "gone", (values) => say("new-instance.preset.gone", values)),
    ...some(({ type }) => type === "notAMod", (values) => say("new-instance.preset.packs", values)),
  ];
  const given = say("new-instance.preset.plan", { version, parts: parts.join(", ") });
  if (isWithJava) return `${given} ${say("new-instance.preset.next-java")}`;
  return files > 0 ? `${given} ${say("new-instance.preset.next")}` : given;
}
