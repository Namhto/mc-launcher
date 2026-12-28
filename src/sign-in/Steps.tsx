import { type FocusEventHandler, useState } from "react";
import type { SignIn, Step } from "../core/bindings";
import { Fold } from "../parts/Fold";
import { Row } from "../parts/Rows";
import { say } from "../text/say";
import "./steps.css";

/** What the launcher does from the first press to the player's profile. */
const steps = () => [
  { name: say("sign-in.step.microsoft"), line: say("sign-in.step.microsoft.line") },
  { name: say("sign-in.step.xbox"), line: say("sign-in.step.xbox.line") },
  { name: say("sign-in.step.licence"), line: say("sign-in.step.licence.line") },
  { name: say("sign-in.step.profile"), line: say("sign-in.step.profile.line") },
];

const place: Record<Step, number> = { microsoft: 0, xbox: 1, licence: 2, profile: 3 };

/** Which step the sign-in is at, and whether it failed there. */
function standing(signIn: SignIn | undefined): { at: number; failed: boolean } | undefined {
  switch (signIn?.type) {
    case "inBrowser":
    case "gettingCode":
    case "withCode":
    case "finishing":
      return { at: place.microsoft, failed: false };
    case "askingXbox":
      return { at: place.xbox, failed: false };
    case "askingMinecraft":
      return { at: place.licence, failed: false };
    case "loadingProfile":
      return { at: place.profile, failed: false };
    case "signedOut":
      return signIn.failed ? { at: place[signIn.failed], failed: true } : undefined;
    default:
      return undefined;
  }
}

interface Props {
  signIn: SignIn | undefined;
  /** What a control that goes away with the sign-in tells the screen, for the keyboard. */
  passing: { onFocus: FocusEventHandler; onBlur: FocusEventHandler };
}

/** The steps of the sign-in. They are listed when the player asks, and by themselves when one failed. */
export function Steps({ signIn, passing }: Props) {
  const now = standing(signIn);
  const failed = now?.failed ?? false;
  // What the player wants to see, and whether they have closed the list of the failure on the screen.
  const [asked, setAsked] = useState(false);
  const [closed, setClosed] = useState(false);
  const [before, setBefore] = useState(failed);
  if (failed !== before) {
    setBefore(failed);
    setClosed(false);
  }
  if (!now) return null;

  const all = steps();
  const open = failed ? !closed : asked;
  const toggled = (to: boolean) => {
    // The browser also tells when it was not the player.
    if (to === open) return;
    setAsked(to);
    setClosed(!to);
  };
  const words = { done: say("sign-in.step.done"), now: say("sign-in.step.now"), failed: say("sign-in.step.failed") };
  const values = { count: now.at + 1, total: all.length, name: all[now.at]!.name };
  return (
    <Fold
      rows
      title={say("sign-in.steps")}
      hint={failed ? say("sign-in.steps.failed", values) : say("sign-in.steps.now", values)}
      open={open}
      onToggle={toggled}
      {...passing}
    >
      <ol className="steps">
        {all.map(({ name, line }, at) => {
          const kind = at < now.at ? "done" : at > now.at ? "to-come" : failed ? "failed" : "now";
          return (
            <li key={name} className={`step-${kind}`} aria-current={at === now.at ? "step" : undefined}>
              <Row name={name} line={line}>
                {kind !== "to-come" && <span className="step-word">{words[kind]}</span>}
              </Row>
            </li>
          );
        })}
      </ol>
      <Row name={say("sign-in.kept")} line={say("sign-in.kept.line")} />
    </Fold>
  );
}
