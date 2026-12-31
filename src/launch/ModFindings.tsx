import { type ReactNode, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { InstallButton } from "../parts/InstallButton";
import { InstallQuestion, replacedInWords } from "../parts/InstallQuestion";
import { useInstalls } from "../parts/useInstalls";
import { commands, type FaultyMod, type ModFinding, type Task } from "../core/bindings";
import { ChooseVersion } from "../parts/ChooseVersion";
import { RemoveMod } from "../parts/RemoveMod";
import { Button } from "../parts/Button";
import { Problem } from "../parts/Problem";
import { inShort, isGoing, openTray } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import { findingInWords, namesOf } from "../parts/findingInWords";
import { canBeAsked, useModFindings } from "./useModFindings";

interface Props {
  /** The instance. */
  id: string;
  /** Whether the launch has stopped because of them. Else the game starts all the same, and this is a note. */
  hasStopped: boolean;
  /** Its game runs. What is done about the mods waits until that has ended. */
  isRunning: boolean;
  /** There are fewer mods now. */
  onRemoved: () => void;
  /** A question to the player opens or closes. While it is open, this part has to stay where it is. */
  onAsking: (isOpen: boolean) => void;
  /** What the player can do when they are done here. It gets whether anything is left that stops the game. */
  children: (isLeft: boolean) => ReactNode;
}

/** How many mods a button names. The sentence above it names all of them. */
const NAMED = 2;

/** What does not fit about the mods of an instance, and for each finding what helps. */
export function ModFindings({ id, hasStopped, isRunning, onRemoved, onAsking, children }: Props) {
  const { findings, problem: whyNot, asking, notAsked, look, fix } = useModFindings(id, String(isRunning));
  const installs = useInstalls(id);
  const tasks = useTasks();
  /** The mod that the question is about, how it is called there, and whether another copy of it stays. */
  const [asked, setAsked] = useState<{ mod: FaultyMod; name: string; isDouble: boolean }>();
  const part = useRef<HTMLDivElement>(null);
  /** The library whose version the player chooses. */
  const [choosing, setChoosing] = useState<{ project: string; name: string }>();
  const isOpen = asked !== undefined || choosing !== undefined || installs.isAsking;
  const tell = useEffectEvent(onAsking);
  useEffect(() => {
    if (!isOpen) return;
    tell(true);
    return () => tell(false);
  }, [isOpen]);
  /** What has the keyboard. */
  const focused = useRef<Element>(undefined);

  // A button goes away with what it helped against, and the keyboard stays here.
  useLayoutEffect(() => {
    if (focused.current && !focused.current.isConnected && document.activeElement === document.body) part.current?.focus();
  });

  const change = (files: string[], how: "turnOn" | "turnOff") => fix(() => commands.changeMods(id, files, how));
  const turnOff = (mods: FaultyMod[]) => {
    const files = mods.map(({ file }) => file);
    const names = namesOf(mods);
    const words = mods.length > NAMED ? say("findings.turn-off-all", { count: mods.length }) : say("findings.turn-off", { names });
    return (
      <Button key={`off ${files[0]}`} aria-label={mods.length > NAMED ? `${words}: ${names}` : undefined} onClick={() => change(files, "turnOff")}>
        {words}
      </Button>
    );
  };
  const remove = (mod: FaultyMod, name = mod.name, isDouble = false) => (
    <Button key={mod.file} danger onClick={() => setAsked({ mod, name, isDouble })}>
      {say("findings.remove", { name })}
    </Button>
  );

  /** What helps, the best first. */
  const fixes = (finding: ModFinding) => {
    const { problem, other, needs, mods, isEither, off, project } = finding;
    const isLooking = needs.some((id) => asking.includes(id));
    const [first] = mods;
    switch (problem) {
      case "missing":
        return (
          <>
            {off && <Button onClick={() => change([off], "turnOn")}>{say("findings.turn-on", { name: other })}</Button>}
            {/* Its place is there from the start, so that the other buttons stay where they are. */}
            {(project || canBeAsked(finding)) && (
              <span className="findings-install">
                <InstallButton
                  name={other}
                  install={project ? installs.of(project) : { state: isLooking ? "looking" : "none", problem: "" }}
                  isOff={!project}
                  note={project || isLooking || notAsked || whyNot ? undefined : say("findings.not-found")}
                  onInstall={() => project && installs.install(project)}
                />
              </span>
            )}
            {turnOff(mods)}
          </>
        );
      case "together":
        return mods.map((mod) => turnOff([mod]));
      case "twice": {
        const isCopy = first!.version === mods[1]?.version;
        // Two buttons have to be told apart, and the version does not do that for a copy.
        const nameOf = ({ name, version, file }: FaultyMod) =>
          isCopy && !isEither ? say("findings.one-copy", { name }) : say("findings.copy", { name, version: (!isCopy && version) || file });
        return (isEither ? mods : [first!]).map((mod) => remove(mod, nameOf(mod), true));
      }
      case "sameId":
        return (isEither ? mods : [first!]).map((mod) => remove(mod));
      case "otherBuild":
      case "otherGame":
      case "otherLoader":
        return (
          <>
            {problem === "otherBuild" && project && (
              <ChooseButton name={other} task={tasks.find((task) => isGoing(task) && isUpdateOf(task, id, project))} onChoose={() => setChoosing({ project, name: other })} />
            )}
            {turnOff(mods)}
            {remove(first!)}
          </>
        );
    }
  };

  const isLeft = !findings || findings.some((finding) => finding.stopsTheGame);
  const isAsking = asking.length > 0;
  const done = hasStopped ? !isLeft && say("findings.none") : findings?.length === 0 && say("findings.none-left");
  return (
    <div
      ref={part}
      tabIndex={-1}
      role="group"
      aria-label={say("findings.title")}
      className="findings"
      onFocus={(event) => (focused.current = event.target)}
      // What goes away does not say so, and only the player leaves something that is there.
      onBlur={() => (focused.current = undefined)}
    >
      {hasStopped && isLeft && (
        <p className="launch-why" role="alert">
          {say("findings.line")}
        </p>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status">{!findings && !whyNot ? say("findings.looking") : done || ""}</p>
      <Problem toView>{whyNot}</Problem>
      {findings && findings.length > 0 && (
        <ul>
          {findings.map((finding) => {
            const { problem, plan } = finding.project ? installs.of(finding.project) : { problem: "" };
            return (
              <li key={keyOf(finding)}>
                <p>{findingInWords(finding)}</p>
                {problem && <p className="launch-why">{problem}</p>}
                <div className="launch-fixes">{fixes(finding)}</div>
                {/* Below the button that was pressed, which stays where it is. */}
                {plan && plan.replaces.length > 0 && <p>{replacedInWords(plan)}</p>}
              </li>
            );
          })}
        </ul>
      )}
      {notAsked && (
        <div className="findings-not-asked">
          <p className="launch-why">
            {say("findings.not-asked")} {notAsked}
          </p>
          <Button progress={isAsking ? null : undefined} onClick={() => !isAsking && look()}>
            {say(isAsking ? "mods.looking" : "findings.ask-again")}
          </Button>
        </div>
      )}
      {hasStopped && <div className="launch-fixes">{children(isLeft)}</div>}
      {installs.asked && <InstallQuestion key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
      {choosing && (
        <ChooseVersion
          id={id}
          {...choosing}
          isPinned={false}
          onClose={() => setChoosing(undefined)}
          onBegun={() => setChoosing(undefined)}
        />
      )}
      {asked && (
        <RemoveMod
          id={id}
          mod={{ file: asked.mod.file, name: asked.name }}
          line={asked.isDouble ? say("findings.other-stays") : undefined}
          isRunning={isRunning}
          onClose={() => setAsked(undefined)}
          onFailed={() => {
            // Some of them can be gone.
            onRemoved();
            look();
          }}
          onDone={() => {
            setAsked(undefined);
            onRemoved();
            look();
          }}
        />
      )}
    </div>
  );
}

const isUpdateOf = ({ instance }: Task, id: string, project: string) => instance?.id === id && instance.work === "update" && instance.project === project;

/** Leads to the versions of a library. While the chosen one is on its way it says how far that is. */
function ChooseButton({ name, task, onChoose }: { name: string; task: Task | undefined; onChoose: () => void }) {
  const progress = task && inShort(task);
  const words = say("findings.choose-version", { name });
  return (
    <Button
      progress={task ? (task.percent ?? null) : undefined}
      aria-label={progress && say("task.open-tray", { task: progress, name })}
      onClick={progress ? openTray : onChoose}
    >
      {/* It keeps the size of its own words, so that the buttons around it stay where they are. */}
      <span className="findings-held" data-held={words}>
        <span>{progress ?? words}</span>
      </span>
    </Button>
  );
}

/** The name of what is missing can change when Modrinth answers, and the row stays the same one. */
const keyOf = ({ problem, other, needs, mods }: ModFinding) => JSON.stringify(needs.length > 0 ? [problem, needs[0]] : [problem, other, mods.map(({ file }) => file)]);
