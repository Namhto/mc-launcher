import { type FocusEvent, useEffect, useRef } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { say } from "../text/say";

interface Props {
  signIn: SignIn | undefined;
  /** Told why the player is still signed in, or nothing when a new try begins. */
  onRefusal: (message: string) => void;
}

/** What is wrong with the account and needs the player, for the top of the screen. */
export function accountProblem(signIn: SignIn | undefined) {
  if (signIn?.type === "signedIn" && signIn.problem?.code !== "notRenewed") return signIn.problem?.message;
  if (signIn?.type === "signedOut" && signIn.problem?.code === "signInOver") return signIn.problem.message;
  return undefined;
}

/** Who is signed in. Nothing before the core has said it. */
function standing(signIn: SignIn | undefined) {
  switch (signIn?.type) {
    case undefined:
      return "";
    case "signedIn": {
      const who = say("settings.account.signed-in-as", { name: signIn.player.name });
      switch (signIn.problem?.code) {
        // Nobody has to do anything about it, so it is said without a fuss.
        case "notRenewed":
          return `${who} ${signIn.problem.message}`;
        // The launcher tries again by itself. A sign-out would cost the player single-player.
        case "account":
          return `${who} ${say("settings.account.no-sign-out")}`;
        default:
          return `${who} ${say("settings.account.stay")}`;
      }
    }
    case "signedOut":
      return say("settings.account.nobody");
    default:
      return say("settings.account.signing-in");
  }
}

/** Who is signed in, and the way out. It stands here until the Account screen comes (E15-1). */
export function AccountSection({ signIn, onRefusal }: Props) {
  const line = useRef<HTMLParagraphElement>(null);
  // Whether the keyboard is on the button, which goes away with the player.
  const onButton = useRef(false);
  const signedIn = signIn?.type === "signedIn";

  // Nothing takes the place of the button that a second press would hit, so the line gets the keyboard,
  // whether the player signed out or the session came to its end.
  useEffect(() => {
    if (signedIn || !onButton.current || document.activeElement !== document.body) return;
    onButton.current = false;
    line.current?.focus();
  }, [signedIn]);

  const signOut = async () => {
    onRefusal("");
    const answer = await commands.signOut();
    if (answer.status === "error") onRefusal(answer.error.message);
  };

  return (
    <section className="settings-section settings-account" aria-labelledby="account">
      <h2 id="account">{say("settings.account")}</h2>
      {/* It stays, so that a screen reader hears that the player is signed out. */}
      <p role="status" ref={line} tabIndex={-1}>
        {standing(signIn)}
      </p>
      {signedIn && (
        <Button
          onFocus={() => (onButton.current = true)}
          onBlur={({ target }: FocusEvent) => {
            // When the window loses the keyboard, the button gets it back later.
            if (document.activeElement !== target) onButton.current = false;
          }}
          onClick={() => void signOut()}
        >
          {say("settings.sign-out")}
        </Button>
      )}
    </section>
  );
}
