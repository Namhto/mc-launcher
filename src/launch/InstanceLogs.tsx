import { type FocusEvent, useLayoutEffect, useRef, useState } from "react";
import type { LaunchStep, LaunchWish, SignIn } from "../core/bindings";
import { canPlay } from "../instances/play";
import { useFileCheck } from "../instances/useFileCheck";
import { Button, ButtonLink } from "../parts/Button";
import { Fold } from "../parts/Fold";
import { Icon } from "../parts/Icon";
import { WithOptions } from "../parts/WithOptions";
import { openHere } from "../shell/openHere";
import { addressOfInstance, addressOfSignIn } from "../shell/route";
import { inShort } from "../tasks/going";
import { useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import "../parts/codeBox.css";
import "./launch.css";
import { useGames } from "./useGames";
import { GameLog } from "./GameLog";
import { ModFindings } from "./ModFindings";
import { useGameLog } from "./useGameLog";
import { useLaunch } from "./useLaunch";

interface Props {
  id: string;
  /** Whether it has mods that the game loads. */
  hasMods: boolean;
  signIn: SignIn | undefined;
  play: (wish?: Partial<LaunchWish>) => Promise<void>;
  /** There are fewer mods now. */
  onRemoved: () => void;
}

/**
 * The log of the game of an instance. While a launch goes on or after one that failed, its steps stand beside it. Once
 * the game runs, the log has all the room, and what a step had to say stands above it in short.
 */
export function InstanceLogs({ id, hasMods, signIn, play, onRemoved }: Props) {
  const launch = useLaunch(id);
  const written = useGameLog(id);
  const isRunning = useGames().some((game) => game.instance === id);
  const heading = useRef<HTMLHeadingElement>(null);
  const log = useRef<HTMLElement>(null);
  /** The steps, or what stands in their place, have the keyboard. What goes away does not say so. */
  const hadKeyboard = useRef(false);
  const steps = launch?.steps ?? [];
  const isAtSteps = launch != null && (!launch.hasStarted || steps.some(({ state }) => state.type === "failed"));
  /** Whether the steps were there when a question about a mod was opened. Until it is answered that stays so. */
  const [held, setHeld] = useState<boolean>();
  const hasSteps = held ?? isAtSteps;
  const onAsking = (isOpen: boolean) => setHeld(isOpen ? hasSteps : undefined);
  useLayoutEffect(() => {
    const wasHere = hadKeyboard.current && document.activeElement === document.body;
    hadKeyboard.current = false;
    if (wasHere) (hasSteps ? heading : log).current?.focus();
  }, [hasSteps]);
  const keyboard = {
    onFocus: () => void (hadKeyboard.current = true),
    onBlur: ({ target }: FocusEvent) => void (hadKeyboard.current = document.activeElement === target),
  };
  const tryAgain = (wish?: Partial<LaunchWish>) => {
    // The button goes away with the step that failed, and the keyboard waits at the top of the steps.
    heading.current?.focus();
    // What the player has said to an earlier step stays so, or they would be asked about it again.
    // Only that the worlds have no backup holds for one start of the game.
    void play({ ...launch?.wish, ...(launch?.hasStarted && { withoutBackup: false }), ...wish });
  };
  // Before the core has answered, nothing is claimed.
  if (launch === undefined) return null;
  // What helps with the mods needs more room than the log of a game that has not started.
  const isAboutMods = steps.some(({ part, state }) => part === "mods" && state.type === "failed");
  // Until the core has given the log, it is not known to be empty.
  const isWithoutLog = hasSteps && isAboutMods && written.lines?.length === 0 && !written.problem;
  const notes = steps.filter(({ state }) => state.type === "noted");
  const command = launch?.command && (
    <section className="logs-card" aria-labelledby="launch-command">
      <h2 id="launch-command">{say("launch.command")}</h2>
      <code className="launch-command code-box">{launch.command}</code>
      <p>{say("launch.command.line")}</p>
    </section>
  );
  return (
    <div className={!hasSteps ? "logs logs-alone" : isWithoutLog ? "logs logs-without-log" : isAboutMods ? "logs logs-about-mods" : "logs"}>
      {hasSteps ? (
        <div className="logs-about" {...keyboard}>
          <section className="logs-card" aria-labelledby="launch-steps">
            <h2 id="launch-steps" ref={heading} tabIndex={-1}>
              {say("launch.steps")}
            </h2>
            <ol className="launch-steps">
              {steps.map((step) => (
                <Step key={step.part} id={id} hasMods={hasMods} isRunning={isRunning} step={step} signIn={signIn} tryAgain={tryAgain} onRemoved={onRemoved} onAsking={onAsking} />
              ))}
            </ol>
          </section>
          {command}
        </div>
      ) : (
        notes.length > 0 && (
          <div className="launch-notes" {...keyboard}>
            {notes.map(({ part, text }) =>
              part === "mods" ? (
                <Fold key={part} title={text} hint={say("launch.note.mods")}>
                  <ModFindings id={id} hasStopped={false} isRunning={isRunning} onRemoved={onRemoved} onAsking={onAsking}>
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
      {!isWithoutLog && <GameLog id={id} log={written} ref={log} />}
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

/** What can help when the game has ended with an error. What the log says about it comes with E18-4. */
function AfterACrash({ id, hasMods }: { id: string; hasMods: boolean }) {
  const { checking, press, news, isFailed } = useFileCheck(id, useTasks());
  /** The steps scroll on their own beside the log, and the answer comes at their end. */
  const answer = useRef<HTMLParagraphElement>(null);
  useLayoutEffect(() => {
    if (news) answer.current?.scrollIntoView({ block: "nearest" });
  }, [news]);
  return (
    <>
      <Button progress={checking && (checking.percent ?? null)} onClick={press}>
        <span>{checking ? inShort(checking) : say("instance.check")}</span>
      </Button>
      {hasMods && (
        <ButtonLink href={addressOfInstance(id, "mods")} onClick={openHere}>
          {say("launch.to-mods")}
        </ButtonLink>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p ref={answer} role="status" className={isFailed ? "launch-check launch-why" : "launch-check"}>
        {news}
      </p>
    </>
  );
}

interface StepProps {
  /** The instance, and whether its game runs. */
  id: string;
  hasMods: boolean;
  isRunning: boolean;
  step: LaunchStep;
  signIn: SignIn | undefined;
  tryAgain: (wish?: Partial<LaunchWish>) => void;
  onRemoved: () => void;
  onAsking: (isOpen: boolean) => void;
}

function Step({ id, hasMods, isRunning, step: { part, state, text }, signIn, tryAgain, onRemoved, onAsking }: StepProps) {
  const word = WORDS[state.type];
  const failed = state.type === "failed" ? state.error : undefined;
  const hasFindings = part === "mods" && (failed ? failed.code === "modsDoNotFit" : state.type === "noted");
  const goOn = (anyway?: { wish: Partial<LaunchWish>; label: string }) =>
    // Nobody who is signed out can try again, and whoever has signed in since then can.
    signIn && !canPlay(signIn) ? (
      <ButtonLink href={addressOfSignIn(id, "logs")} onClick={openHere}>
        {say("launch.sign-in")}
      </ButtonLink>
    ) : (
      <>
        <Button onClick={() => tryAgain()}>{say("launch.try-again")}</Button>
        {anyway && (
          <Button link onClick={() => tryAgain(anyway.wish)}>
            {anyway.label}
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
          <ModFindings id={id} hasStopped={failed !== undefined} isRunning={isRunning} onRemoved={onRemoved} onAsking={onAsking}>
            {(isAnywayOffered) => goOn(isAnywayOffered ? { wish: { despiteMods: true }, label: say("findings.start-anyway") } : undefined)}
          </ModFindings>
        )}
        {failed && !hasFindings && (
          <>
            <p className="launch-why" role="alert">
              <WithOptions>{failed.message}</WithOptions>
            </p>
            <div className="launch-fixes">
              {failed.code === "javaOptionsRefused" && canPlay(signIn) ? (
                <>
                  <ButtonLink href={addressOfInstance(id, "java")} onClick={openHere}>
                    {say("launch.java-options")}
                  </ButtonLink>
                  <Button link onClick={() => tryAgain({ withoutOptions: true })}>
                    {say("java.test.start-without")}
                  </Button>
                </>
              ) : (
                <>
                  {goOn(part === "worlds" ? { wish: { withoutBackup: true }, label: say("launch.without-backup") } : undefined)}
                  {failed.code === "gameFailed" && <AfterACrash id={id} hasMods={hasMods} />}
                  {failed.code === "javaHasNoMemory" && (
                    <ButtonLink href={addressOfInstance(id, "settings")} onClick={openHere}>
                      {say("java.to-memory")}
                    </ButtonLink>
                  )}
                </>
              )}
            </div>
          </>
        )}
      </div>
    </li>
  );
}
