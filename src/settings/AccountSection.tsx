import { useRef } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { say } from "../text/say";

interface Props {
  signIn: SignIn | undefined;
  /** Told why the player is still signed in, or nothing when a new try begins. */
  onRefusal: (message: string) => void;
}

/** Who is signed in. Nothing before the core has said it. */
function standing(signIn: SignIn | undefined) {
  switch (signIn?.type) {
    case undefined:
      return "";
    case "signedIn":
      if (signIn.problem) {
        return `${say("settings.account.signed-in-as", { name: signIn.player.name })} ${signIn.problem.message}`;
      }
      return say("settings.account.signed-in", { name: signIn.player.name });
    case "signedOut":
      return say("settings.account.nobody");
    default:
      return say("settings.account.signing-in");
  }
}

/** Who is signed in, and the way out. It stands here until the Account screen comes (E15-1). */
export function AccountSection({ signIn, onRefusal }: Props) {
  const line = useRef<HTMLParagraphElement>(null);

  const signOut = async () => {
    onRefusal("");
    const answer = await commands.signOut();
    if (answer.status === "error") onRefusal(answer.error.message);
    // The button goes away, and nothing takes its place that a second press would hit.
    else line.current?.focus();
  };

  return (
    <section className="settings-section settings-account" aria-labelledby="account">
      <h2 id="account">{say("settings.account")}</h2>
      {/* It stays, so that a screen reader hears that the player is signed out. */}
      <p role="status" ref={line} tabIndex={-1}>
        {standing(signIn)}
      </p>
      {signIn?.type === "signedIn" && <Button onClick={() => void signOut()}>{say("settings.sign-out")}</Button>}
    </section>
  );
}
