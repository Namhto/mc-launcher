import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { addressOf, SIGN_IN } from "../shell/route";
import { say } from "../text/say";

interface Props {
  signIn: SignIn | undefined;
  /** Told why the player is still signed in, or nothing when a new try begins. */
  onRefusal: (message: string) => void;
}

/** Who is signed in, and the way out. It stands here until the Account screen comes (E15-1). */
export function AccountSection({ signIn, onRefusal }: Props) {
  const player = signIn?.type === "signedIn" ? signIn.player : undefined;

  const signOut = async () => {
    onRefusal("");
    const answer = await commands.signOut();
    if (answer.status === "error") onRefusal(answer.error.message);
  };

  return (
    <section className="settings-section settings-account" aria-labelledby="account">
      <h2 id="account">{say("settings.account")}</h2>
      {/* It stays, so that a screen reader hears that the player is signed out. */}
      <p role="status">
        {signIn && (player ? say("settings.account.signed-in", { name: player.name }) : say("settings.account.nobody"))}
      </p>
      {signIn && (
        // One button for both, so that the keyboard stays on it.
        <Button onClick={() => (player ? void signOut() : (window.location.hash = addressOf(SIGN_IN)))}>
          {player ? say("settings.sign-out") : say("settings.sign-in")}
        </Button>
      )}
    </section>
  );
}
