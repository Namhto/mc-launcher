import type { LaunchStep } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { openHere } from "../shell/openHere";
import { addressOf, SIGN_IN } from "../shell/route";
import { say } from "../text/say";
import "./launch.css";
import { useLaunch } from "./useLaunch";

/** What the last launch of an instance did. The log of the game comes beside it with its story. */
export function InstanceLogs({ id, play }: { id: string; play: () => Promise<void> }) {
  const launch = useLaunch(id);
  // Before the core has answered, nothing is claimed.
  if (launch === undefined) return null;
  return (
    <div className="logs">
      <section className="logs-card" aria-labelledby="launch-steps">
        <h2 id="launch-steps">{say("launch.steps")}</h2>
        {launch ? (
          <ol className="launch-steps">
            {launch.steps.map((step) => (
              <Step key={step.part} step={step} play={play} />
            ))}
          </ol>
        ) : (
          <p>{say("launch.none")}</p>
        )}
      </section>
      {launch?.command && (
        <section className="logs-card" aria-labelledby="launch-command">
          <h2 id="launch-command">{say("launch.command")}</h2>
          <code className="launch-command">{launch.command}</code>
          <p>{say("launch.command.line")}</p>
        </section>
      )}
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

function Step({ step: { part, state, text }, play }: { step: LaunchStep; play: () => Promise<void> }) {
  const word = WORDS[state.type];
  const failed = state.type === "failed" ? state.error : undefined;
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
        {failed && (
          <>
            <p className="launch-why">{failed.message}</p>
            {part === "session" ? (
              <ButtonLink href={addressOf(SIGN_IN)} onClick={openHere}>
                {say("launch.sign-in")}
              </ButtonLink>
            ) : (
              <Button onClick={() => void play()}>{say("launch.try-again")}</Button>
            )}
          </>
        )}
      </div>
    </li>
  );
}
