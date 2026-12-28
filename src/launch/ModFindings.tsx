import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import { InstallButton } from "../browse/InstallButton";
import { InstallQuestion } from "../browse/InstallQuestion";
import { useInstalls } from "../browse/useInstalls";
import { commands, type FaultyMod, type ModFinding } from "../core/bindings";
import { RemoveMod } from "../instances/RemoveMod";
import { Button } from "../parts/Button";
import { Problem } from "../parts/Problem";
import { say } from "../text/say";
import { useModFindings } from "./useModFindings";

interface Props {
  /** The instance. */
  id: string;
  /** Whether the launch has stopped because of them. Else the game starts all the same, and this is a note. */
  hasStopped: boolean;
  /** Its game runs. What is done about the mods waits until that has ended. */
  isRunning: boolean;
  /** There are fewer mods now. */
  onRemoved: () => void;
  /** What the player can do when they are done here. It gets whether anything is left that stops the game. */
  children: (isLeft: boolean) => ReactNode;
}

/** How many mods a button names. The sentence above it names all of them. */
const NAMED = 2;

/** The game takes one of them, and starts. */
const isDouble = ({ problem }: ModFinding) => problem === "twice" || problem === "sameId";

/** What does not fit about the mods of an instance, and for each finding what helps. */
export function ModFindings({ id, hasStopped, isRunning, onRemoved, children }: Props) {
  const { findings, problem, notAsked, answers, look, fix } = useModFindings(id, String(isRunning));
  const installs = useInstalls(id);
  /** The mod that the question is about, how it is called there, and whether another copy of it stays. */
  const [asked, setAsked] = useState<{ mod: FaultyMod; name: string; isDouble: boolean }>();
  const part = useRef<HTMLDivElement>(null);
  const wasPressed = useRef(false);

  // The button that was pressed goes away with what it helped against.
  useLayoutEffect(() => {
    if (!wasPressed.current) return;
    if (document.activeElement === document.body) part.current?.focus();
    wasPressed.current = false;
  }, [answers]);

  const change = (files: string[], how: "turnOn" | "turnOff") => {
    wasPressed.current = true;
    fix(() => commands.changeMods(id, files, how));
  };
  const turnOff = (mods: FaultyMod[]) => {
    const files = mods.map(({ file }) => file);
    const names = namesOf(mods);
    const words = mods.length > NAMED ? say("findings.turn-off-all", { count: mods.length }) : say("findings.turn-off", { names });
    return (
      <Button key={files[0]} aria-label={mods.length > NAMED ? `${words}: ${names}` : undefined} onClick={() => change(files, "turnOff")}>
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
  const fixes = ({ problem, other, mods, isEither, off, project }: ModFinding) => {
    const [first] = mods;
    switch (problem) {
      case "missing":
        return (
          <>
            {off && <Button onClick={() => change([off], "turnOn")}>{say("findings.turn-on", { name: other })}</Button>}
            {project && (
              <InstallButton
                name={other}
                install={installs.of(project)}
                onInstall={() => {
                  wasPressed.current = true;
                  installs.install(project);
                }}
              />
            )}
            {turnOff(mods)}
          </>
        );
      case "together":
        return mods.map((mod) => turnOff([mod]));
      case "twice": {
        const isCopy = first!.version === mods[1]?.version;
        const nameOf = ({ name, version }: FaultyMod) => (isCopy ? say("findings.one-copy", { name }) : say("findings.copy", { name, version }));
        return (isEither ? mods : [first!]).map((mod) => remove(mod, nameOf(mod), true));
      }
      case "sameId":
        return (isEither ? mods : [first!]).map((mod) => remove(mod));
      case "otherBuild":
      case "otherGame":
      case "otherLoader":
        return (
          <>
            {turnOff(mods)}
            {remove(first!)}
          </>
        );
    }
  };

  const isLeft = !findings || findings.some((finding) => !isDouble(finding));
  // After a launch that went on, what is dealt with needs no word.
  if (!hasStopped && findings?.length === 0 && !problem) return null;
  return (
    <div ref={part} tabIndex={-1} role="group" aria-label={say("findings.title")} className="findings">
      {hasStopped && isLeft && (
        <p className="launch-why" role="alert">
          {say("findings.line")}
        </p>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status">{!findings && !problem ? say("findings.looking") : hasStopped && !isLeft ? say("findings.none") : ""}</p>
      <Problem toView>{problem}</Problem>
      {findings && findings.length > 0 && (
        <ul>
          {findings.map((finding) => (
            <li key={JSON.stringify([finding.problem, finding.other, finding.mods])}>
              <p>{inWords(finding)}</p>
              {finding.project && installs.of(finding.project).problem && <p className="launch-why">{installs.of(finding.project).problem}</p>}
              <div className="findings-fixes">{fixes(finding)}</div>
            </li>
          ))}
        </ul>
      )}
      {notAsked && (
        <div className="findings-not-asked">
          <p className="launch-why">
            {say("findings.not-asked")} {notAsked}
          </p>
          <Button onClick={look}>{say("findings.ask-again")}</Button>
        </div>
      )}
      {hasStopped && <div className="findings-fixes">{children(isLeft)}</div>}
      {installs.asked && <InstallQuestion key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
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
            wasPressed.current = true;
            setAsked(undefined);
            onRemoved();
            look();
          }}
        />
      )}
    </div>
  );
}

const namesOf = (mods: FaultyMod[]) => mods.map(({ name }) => name).join(", ");

function inWords({ problem, other, mods, off }: ModFinding): string {
  const [first, second] = mods;
  const name = first?.name ?? "";
  switch (problem) {
    case "missing":
      return say(off ? "findings.off" : "findings.missing", { name: other, names: namesOf(mods) });
    case "otherBuild":
      return say("findings.other-build", { name, other });
    case "together":
      return say("findings.together", { name, other });
    case "otherGame":
      return say("findings.other-game", { name, version: other });
    case "otherLoader":
      return say("findings.other-loader", { name, version: other });
    case "sameId":
      return say("findings.same", { name, other });
    case "twice":
      if (!first?.version || !second?.version || first.version === second.version) return say("findings.twice", { name });
      return say("findings.twice-versions", { name, version: first.version, other: second.version });
  }
}
