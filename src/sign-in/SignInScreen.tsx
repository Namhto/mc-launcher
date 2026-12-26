import { type FocusEvent, type Ref, useEffect, useRef, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Mark } from "../shell/Mark";
import { openHere } from "../shell/openHere";
import { addressOf } from "../shell/route";
import { say } from "../text/say";
import { CopyCode } from "./CopyCode";
import { Steps } from "./Steps";
import "./signIn.css";

interface Props {
  signIn: SignIn | undefined;
  /** The title of the screen. */
  heading: Ref<HTMLHeadingElement>;
}

/** What the card says about how far the sign-in is. It is empty when there is nothing to say. */
function progress(signIn: SignIn | undefined): { title?: string; line?: string; address?: string; code?: string } {
  switch (signIn?.type) {
    case "inBrowser":
      return { title: say("sign-in.in-browser.title"), line: say("sign-in.in-browser") };
    case "gettingCode":
      return { title: say("sign-in.getting-code.title"), line: say("sign-in.getting-code") };
    case "withCode":
      return {
        title: say("sign-in.with-code.title"),
        line: say("sign-in.with-code"),
        address: signIn.address,
        code: signIn.code,
      };
    case "finishing":
      return { title: say("sign-in.finishing.title"), line: say("sign-in.finishing") };
    case "askingXbox":
      return { title: say("sign-in.finishing.title"), line: say("sign-in.asking-xbox") };
    case "askingMinecraft":
      return { title: say("sign-in.finishing.title"), line: say("sign-in.asking-minecraft") };
    case "loadingProfile":
      return { title: say("sign-in.finishing.title"), line: say("sign-in.loading-profile") };
    case "signedIn":
      return { title: say("sign-in.signed-in.title", { name: signIn.player.name }), line: say("sign-in.signed-in") };
    case "signedOut":
      // The player stopped it, so nothing is wrong.
      return signIn.problem?.code === "cancelled" ? { line: signIn.problem.message } : {};
    default:
      return {};
  }
}

/** The sign-in, which has the whole window. The password is typed in the browser and never here. */
export function SignInScreen({ signIn, heading }: Props) {
  const main = useRef<HTMLButtonElement>(null);
  // Why a press did not work, and how far the sign-in was then: it is no news once that has changed.
  const [refusal, setRefusal] = useState<{ message: string; at: SignIn | undefined }>();
  // Whether the keyboard is on a button that goes away when the sign-in goes on.
  const onPassing = useRef(false);

  const type = signIn?.type;
  const signedIn = type === "signedIn";
  const underWay = type !== undefined && type !== "signedOut" && !signedIn;
  // Why nobody is signed in, or what is not as it should be although somebody is.
  const ended =
    (signIn?.type === "signedOut" || signIn?.type === "signedIn") && signIn.problem?.code !== "cancelled"
      ? signIn.problem?.message
      : undefined;
  const problem = refusal && refusal.at === signIn ? refusal.message : ended;
  const { title, line, address, code } = progress(signIn);
  const passing = {
    onFocus: () => (onPassing.current = true),
    onBlur: ({ target }: FocusEvent) => {
      // When the browser comes to the front the window loses the keyboard, and the button that had
      // it gets it back later.
      if (document.activeElement !== target) onPassing.current = false;
    },
  };

  useEffect(() => {
    if (!onPassing.current || document.activeElement !== document.body) return;
    onPassing.current = false;
    main.current?.focus();
  }, [type]);

  const press = async (command: typeof commands.startSignIn) => {
    setRefusal(undefined);
    const answer = await command();
    if (answer.status === "error") setRefusal({ message: answer.error.message, at: signIn });
  };

  return (
    <main className="sign-in" aria-label={say("app.name")}>
      <section className="sign-in-side" aria-labelledby="sign-in-title">
        <div>
          <div className="brand">
            <Mark size={28} />
            {say("app.name")}
          </div>
          <p className="sign-in-tagline">{say("app.tagline")}</p>
        </div>
        <div className="sign-in-start">
          <h1 id="sign-in-title" ref={heading} tabIndex={-1}>
            {signedIn ? say("sign-in.done") : say("sign-in.title")}
          </h1>
          {/* With a problem the sign-in may not last, so this is not promised beside it. */}
          {!(signedIn && ended) && <p>{signedIn ? say("sign-in.done.line") : say("sign-in.line")}</p>}
          <div className="sign-in-actions">
            {/* One button for both, so that the keyboard stays on it when the sign-in is done. */}
            <Button
              ref={main}
              primary
              aria-disabled={underWay}
              onClick={() => {
                if (signedIn) window.location.hash = addressOf("instances");
                else if (!underWay) void press(commands.startSignIn);
              }}
            >
              {signedIn ? say("sign-in.to-instances") : say("sign-in.start")}
              <Icon size={16} strokeWidth={2.5}>
                <path d="M5 12h14M13 6l6 6-6 6" />
              </Icon>
            </Button>
            {!signedIn && (
              <div className="sign-in-links">
                {/* Also while the browser is open: it is the way on for whom it does not come back. */}
                {(type === "signedOut" || type === "inBrowser") && (
                  <button
                    type="button"
                    className="sign-in-link"
                    {...passing}
                    onClick={() => void press(commands.startSignInWithCode)}
                  >
                    {say("sign-in.use-code")}
                  </button>
                )}
                <a href={addressOf("instances")} onClick={openHere}>
                  {say("sign-in.not-now")}
                </a>
              </div>
            )}
          </div>
        </div>
        <p className="sign-in-notice">{say("app.not-official")}</p>
      </section>
      <div className="sign-in-state">
        <Problem>{problem}</Problem>
        <div className={title ? "sign-in-card sign-in-card-progress" : line ? "sign-in-card" : "sign-in-no-card"}>
          {/* It stays, so that a screen reader hears each change in it. */}
          <div role="status">
            {title && <strong>{title}</strong>}
            {line && <span>{line}</span>}
            {address && <span className="sign-in-address">{address}</span>}
            {code && <span className="sign-in-code">{code}</span>}
          </div>
          {underWay && (
            <div className="sign-in-wait" {...passing}>
              {type === "inBrowser" && (
                <Button onClick={() => void press(commands.openSignInPage)}>{say("sign-in.open-again")}</Button>
              )}
              <Button key="cancel" onClick={() => void commands.cancelSignIn()}>
                {say("sign-in.cancel")}
              </Button>
              {code && <CopyCode code={code} />}
            </div>
          )}
        </div>
        <Steps signIn={signIn} passing={passing} />
        {!signedIn && (
          <p className="sign-in-safe">
            <Icon size={18}>
              <path d="M12 3 5 6v6c0 4 3 7 7 9 4-2 7-5 7-9V6l-7-3Z" />
            </Icon>
            {say("sign-in.password")}
          </p>
        )}
      </div>
    </main>
  );
}
