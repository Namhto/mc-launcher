import { useLayoutEffect, useRef } from "react";
import type { LaunchStep, SignIn } from "../core/bindings";
import { canPlay } from "../instances/play";
import { Button, ButtonLink } from "../parts/Button";
import { Fold } from "../parts/Fold";
import { Icon } from "../parts/Icon";
import { openHere } from "../shell/openHere";
import { addressOf, SIGN_IN } from "../shell/route";
import { say } from "../text/say";
import "./launch.css";
import { useGames } from "./useGames";
import { GameLog } from "./GameLog";
import { ModFindings } from "./ModFindings";
import { useLaunch } from "./useLaunch";

interface Props {
  id: string;
  signIn: SignIn | undefined;
  play: (despite?: boolean) => Promise<void>;
  /** There are fewer mods now. */
  onRemoved: () => void;
}

/**
 * The log of the game of an instance. While a launch goes on or after one that failed, its steps stand beside it. Once
 * the game runs, the log has all the room, and what a step had to say stands above it in short.
 */
export function InstanceLogs({ id, signIn, play, onRemoved }: Props) {
  const launch = useLaunch(id);
  const isRunning = useGames().some((game) => game.instance === id);
  const heading = useRef<HTMLHeadingElement>(null);
  const log = useRef<HTMLElement>(null);
  /** The steps have the keyboard. What goes away does not say so. */
  const hadKeyboard = useRef(false);
  const steps = launch?.steps ?? [];
  const hasSteps = launch != null && (!launch.hasStarted || steps.some(({ state }) => state.type === "failed"));
  useLayoutEffect(() => {
    if (!hasSteps && hadKeyboard.current && document.activeElement === document.body) log.current?.focus();
    hadKeyboard.current &&= hasSteps;
  }, [hasSteps]);
  const tryAgain = (despite = false) => {
    // The button goes away with the step that failed, and the keyboard waits at the top of the steps.
    heading.current?.focus();
    void play(despite);
  };
  // Before the core has answered, nothing is claimed.
  if (launch === undefined) return null;
  // What helps with the mods needs more room than the log of a game that has not started.
  const isAboutMods = steps.some(({ part, state }) => part === "mods" && state.type === "failed");
  const notes = steps.filter(({ state }) => state.type === "noted");
  const command = launch?.command && (
    <section className="logs-card" aria-labelledby="launch-command">
      <h2 id="launch-command">{say("launch.command")}</h2>
      <code className="launch-command">{launch.command}</code>
      <p>{say("launch.command.line")}</p>
    </section>
  );
  return (
    <div className={!hasSteps ? "logs logs-alone" : isAboutMods ? "logs logs-about-mods" : "logs"}>
      {hasSteps ? (
        <div
          className="logs-about"
          onFocus={() => void (hadKeyboard.current = true)}
          onBlur={({ target }) => void (hadKeyboard.current = document.activeElement === target)}
        >
          <section className="logs-card" aria-labelledby="launch-steps">
            <h2 id="launch-steps" ref={heading} tabIndex={-1}>
              {say("launch.steps")}
            </h2>
            <ol className="launch-steps">
              {steps.map((step) => (
                <Step key={step.part} id={id} isRunning={isRunning} step={step} signIn={signIn} tryAgain={tryAgain} onRemoved={onRemoved} />
              ))}
            </ol>
          </section>
          {command}
        </div>
      ) : (
        notes.length > 0 && (
          <div className="launch-notes">
            {notes.map(({ part, text }) =>
              part === "mods" ? (
                <Fold key={part} title={text} hint={say("launch.note.mods")}>
                  <ModFindings id={id} hasStopped={false} isRunning={isRunning} onRemoved={onRemoved}>
                    {() => null}
                  </ModFindings>
                </Fold>
              ) : (
                <p key={part}>{text}</p>
              ),
            )}
          </div>
        )
      )}
      {/* Always the same one, so that a search in it and its place stay. */}
      <GameLog id={id} ref={log} />
      {!hasSteps && command}
    </div>
  );
}

/** How a step stands, for whoever does not see the sign before it. */
const WORDS = {
  waiting: undefined,
  going: "launch.step.going",
  done: "launch.step.done",
  noted: "launch.step.noted",
  stopped: "launch.step.stopped",
  failed: "launch.step.failed",
} as const;

const SIGNS = {
  done: <path d="m5 12 5 5 9-10" />,
  noted: <path d="M12 5v9M12 19h.01" />,
  stopped: <path d="M7 7h10v10H7z" />,
  failed: <path d="M6 6l12 12M18 6 6 18" />,
};

interface StepProps {
  /** The instance, and whether its game runs. */
  id: string;
  isRunning: boolean;
  step: LaunchStep;
  signIn: SignIn | undefined;
  tryAgain: (despite?: boolean) => void;
  onRemoved: () => void;
}

function Step({ id, isRunning, step: { part, state, text }, signIn, tryAgain, onRemoved }: StepProps) {
  const word = WORDS[state.type];
  const failed = state.type === "failed" ? state.error : undefined;
  const hasFindings = part === "mods" && (failed ? failed.code === "modsDoNotFit" : state.type === "noted");
  const goOn = (isAnywayOffered: boolean) =>
    // Nobody who is signed out can try again, and whoever has signed in since then can.
    signIn && !canPlay(signIn) ? (
      <ButtonLink href={addressOf(SIGN_IN)} onClick={openHere}>
        {say("launch.sign-in")}
      </ButtonLink>
    ) : (
      <>
        <Button onClick={() => tryAgain()}>{say("launch.try-again")}</Button>
        {isAnywayOffered && (
          <Button link onClick={() => tryAgain(true)}>
            {say("findings.start-anyway")}
          </Button>
        )}
      </>
    );
  return (
    <li className={`launch-step launch-step-${state.type}`} aria-current={state.type === "going" ? "step" : undefined}>
      {state.type === "waiting" || state.type === "going" ? (
        <span className="launch-dot" aria-hidden="true" />
      ) : (
        <Icon size={16} strokeWidth={3}>
          {SIGNS[state.type]}
        </Icon>
      )}
      <div>
        <p>
          {text} {word && <span className="launch-word">({say(word)})</span>}
        </p>
        {hasFindings && (
          <ModFindings id={id} hasStopped={failed !== undefined} isRunning={isRunning} onRemoved={onRemoved}>
            {goOn}
          </ModFindings>
        )}
        {failed && !hasFindings && (
          <>
            <p className="launch-why" role="alert">
              {failed.message}
            </p>
            {goOn(false)}
          </>
        )}
      </div>
    </li>
  );
}
