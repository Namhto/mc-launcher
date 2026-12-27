import { useState } from "react";
import { commands, type Instance, type SignIn } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { openHere } from "../shell/openHere";
import { addressOf, SIGN_IN } from "../shell/route";
import { say } from "../text/say";

/** The sentence that says why nobody can play now. Every Play button names it. */
const WHY_NOT = "why-no-play";

/** Whoever is signed in has a licence and a profile, and nobody else has. */
export const canPlay = (signIn: SignIn | undefined) => signIn?.type === "signedIn";

/** Says that nobody can play before they sign in, and leads there. */
export function SignInNotice({ signIn }: { signIn: SignIn | undefined }) {
  // Before the core has said who is signed in, nothing is claimed.
  if (!signIn || canPlay(signIn)) return null;
  return (
    <div className="instances-notice">
      <p id={WHY_NOT}>{say("instances.sign-in-to-play")}</p>
      <ButtonLink primary href={addressOf(SIGN_IN)} onClick={openHere}>
        {say("instances.sign-in")}
      </ButtonLink>
    </div>
  );
}

/** Plays an instance. `refused` says why the last press on Play did nothing. */
export function usePlay(id: string, isAllowed: boolean) {
  const [refused, setRefused] = useState("");
  const play = async () => {
    if (!isAllowed) return;
    const answer = await commands.play(id);
    setRefused(answer.status === "ok" ? "" : answer.error.message);
  };
  return { refused, play };
}

export function PlayButton({ name, isAllowed, play }: { name: string; isAllowed: boolean; play: () => Promise<void> }) {
  return (
    <Button
      primary
      aria-label={say("instances.play-which", { name })}
      aria-disabled={!isAllowed}
      aria-describedby={isAllowed ? undefined : WHY_NOT}
      onClick={() => void play()}
    >
      <svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M6 3v18l15-9L6 3Z" fill="currentColor" />
      </svg>
      {say("instances.play")}
    </Button>
  );
}

/** The version of an instance, and whether it is Vanilla. */
export function Tags({ game, loader }: Pick<Instance, "game" | "loader">) {
  return (
    <div className="instance-tags">
      <span className="instance-version">{game.version}</span>{" "}
      <span className={loader ? "instance-loader instance-fabric" : "instance-loader"}>
        {say(loader ? "instances.fabric" : "instances.vanilla")}
      </span>
    </div>
  );
}
