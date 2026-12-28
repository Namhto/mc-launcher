import { useLayoutEffect, useRef, useState } from "react";
import { InstallButton } from "../browse/InstallButton";
import { InstallQuestion } from "../browse/InstallQuestion";
import { useInstalls } from "../browse/useInstalls";
import { commands, type FaultyMod, type ModFinding } from "../core/bindings";
import { RemoveMod } from "../instances/RemoveMod";
import { someOf } from "../instances/someOf";
import { Button } from "../parts/Button";
import { Problem } from "../parts/Problem";
import { say } from "../text/say";
import { useModFindings } from "./useModFindings";

interface Props {
  /** The instance. */
  id: string;
  /** Launches it again, with `true` also when its mods do not fit. */
  tryAgain: (despite?: boolean) => void;
  /** There are fewer mods now. */
  onRemoved: () => void;
}

/** Why the mods of an instance keep its game from starting, and for each reason what helps. */
export function ModFindings({ id, tryAgain, onRemoved }: Props) {
  const { findings, problem, look, fix } = useModFindings(id);
  const installs = useInstalls(id);
  /** The mod that the question is about. */
  const [asked, setAsked] = useState<FaultyMod>();
  const part = useRef<HTMLDivElement>(null);
  const wasPressed = useRef(false);

  // The button that was pressed goes away with what it helped against.
  useLayoutEffect(() => {
    if (!wasPressed.current || document.activeElement !== document.body) return;
    wasPressed.current = false;
    part.current?.focus();
  });

  const change = (mods: string[], how: "turnOn" | "turnOff") => {
    wasPressed.current = true;
    void fix(() => commands.changeMods(id, mods, how));
  };
  const turnOff = (mods: FaultyMod[]) => (
    <Button
      onClick={() =>
        change(
          mods.map(({ file }) => file),
          "turnOff",
        )
      }
    >
      {say("findings.turn-off", { names: someOf(mods.map(({ name }) => name)) })}
    </Button>
  );
  const remove = (mod: FaultyMod, words = say("findings.remove", { name: mod.name })) => <Button onClick={() => setAsked(mod)}>{words}</Button>;

  /** What helps, the best first. */
  const fixes = ({ problem, other, mods, off, project }: ModFinding) => {
    const [first, second] = mods;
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
        return mods.map((mod) => <span key={mod.file}>{turnOff([mod])}</span>);
      case "twice":
        return remove(first!, isTwice(first!, second!) && first!.version !== second!.version ? say("findings.remove-version", { version: first!.version }) : undefined);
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

  return (
    <div ref={part} tabIndex={-1} role="group" aria-label={say("findings.title")} className="findings">
      {findings?.length !== 0 && (
        <p className="launch-why" role="alert">
          {say("findings.line")}
        </p>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status">{!findings && !problem ? say("findings.looking") : findings?.length === 0 ? say("findings.none") : ""}</p>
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
      <div className="findings-fixes">
        <Button onClick={() => tryAgain()}>{say("launch.try-again")}</Button>
        {findings?.length !== 0 && (
          <Button link onClick={() => tryAgain(true)}>
            {say("findings.start-anyway")}
          </Button>
        )}
      </div>
      {installs.asked && <InstallQuestion key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
      {asked && (
        <RemoveMod
          id={id}
          mod={asked}
          isRunning={false}
          onClose={() => setAsked(undefined)}
          onFailed={() => {
            // Some of them can be gone.
            onRemoved();
            void look();
          }}
          onDone={() => {
            wasPressed.current = true;
            setAsked(undefined);
            onRemoved();
            void look();
          }}
        />
      )}
    </div>
  );
}

/** Whether both are one mod in two files, and not two mods that call themselves the same. */
const isTwice = (one: FaultyMod, other: FaultyMod) => one.name === other.name;

function inWords({ problem, other, mods, off }: ModFinding): string {
  const [first, second] = mods;
  const name = first?.name ?? "";
  switch (problem) {
    case "missing":
      return say(off ? "findings.off" : "findings.missing", { name: other, names: someOf(mods.map((mod) => mod.name)) });
    case "otherBuild":
      return say("findings.other-build", { name, other });
    case "together":
      return say("findings.together", { name, other });
    case "otherGame":
      return say("findings.other-game", { name, version: other });
    case "otherLoader":
      return say("findings.other-loader", { name, version: other });
    case "twice":
      if (!first || !second || !isTwice(first, second)) return say("findings.same", { name, other });
      if (first.version === second.version || !first.version) return say("findings.twice", { name });
      return say("findings.twice-versions", { name, version: first.version, other: second.version });
  }
}
