import { type FocusEvent, type KeyboardEvent, type Ref, useEffect, useRef, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { useInstance } from "../instances/useInstance";
import { addressOfInstance, goBackToInstance, goTo, partAt } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { say } from "../text/say";
import { CopyCode } from "./CopyCode";
import { Steps } from "./Steps";
import "./signIn.css";

interface Props {
  signIn: SignIn | undefined;
  /** The instance that the player came from. */
  from?: { id: string; name: string };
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
    case "signedOut":
      // The player stopped it, so nothing is wrong.
      return signIn.problem?.code === "cancelled" ? { line: signIn.problem.message } : {};
    default:
      return {};
  }
}

/** Within this time a second press of a key is taken for a part of the first one. */
const SECOND_PRESS_MS = 500;

/** The sign-in that a player opened from an instance, with the way back to it. */
export function SignInFromInstance({ id, ...rest }: Omit<Props, "from"> & { id: string }) {
  const { instance } = useInstance(id, "");
  return <SignInScreen from={{ id, name: instance?.name ?? id }} {...rest} />;
}

/** The sign-in, beside the sidebar like every screen. The password is typed in the browser and never here. */
export function SignInScreen({ signIn, from, heading }: Props) {
  /** The buttons that are there now: they change with how far the sign-in is. */
  const buttons = useRef<HTMLDivElement>(null);
  // Why a press did not work, and how far the sign-in was then: it is no news once that has changed.
  const [refusal, setRefusal] = useState<{ message: string; at: SignIn | undefined }>();
  // Whether the keyboard is on a button that goes away when the sign-in goes on.
  const onPassing = useRef(false);
  // The button to which the keyboard went by itself, and when.
  const moved = useRef<{ to?: Element | null; at: number }>({ at: 0 });

  const type = signIn?.type;
  const player = signIn?.type === "signedIn" ? signIn.player : undefined;
  const signedIn = player !== undefined;
  const underWay = type !== undefined && type !== "signedOut" && !signedIn;
  // Why nobody is signed in, or what is not as it should be although somebody is.
  const ended =
    (signIn?.type === "signedOut" || signIn?.type === "signedIn") && signIn.problem?.code !== "cancelled"
      ? signIn.problem?.message
      : undefined;
  const problem = refusal && refusal.at === signIn ? refusal.message : ended;
  const { title, line, address, code } = progress(signIn);
  const promise = signIn?.type === "signedIn" && !ended ? ` ${say("sign-in.done.line")}` : "";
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
    const to = buttons.current?.querySelector("button");
    moved.current = { to, at: performance.now() };
    to?.focus();
  }, [type]);

  /** A second press that was meant for the button before does not press the one that came instead. */
  const onKeyDownCapture = (event: KeyboardEvent) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    const { to, at } = moved.current;
    if (event.target === to && performance.now() - at < SECOND_PRESS_MS) event.preventDefault();
  };

  const press = async (command: typeof commands.startSignIn) => {
    setRefusal(undefined);
    const answer = await command();
    if (answer.status === "error") setRefusal({ message: answer.error.message, at: signIn });
  };

  return (
    <>
      {/* The title says at the end that it is done, so a screen reader hears what changes in it. */}
      <div role="status" className="sign-in-head">
        <ScreenHead
          name={player ? say("sign-in.signed-in.title", { name: player.name }) : say("sign-in.title")}
          // With a problem the sign-in may not last, so this is not promised beside it.
          line={player ? `${say("sign-in.signed-in")}${promise}` : say("sign-in.line")}
          from={from && { name: from.name, address: addressOfInstance(from.id, partAt(window.location.hash)) }}
          heading={heading}
        />
      </div>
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
          <div ref={buttons} className="sign-in-wait" onKeyDownCapture={onKeyDownCapture} {...passing}>
            {type === "inBrowser" && (
              <>
                <Button onClick={() => void press(commands.openSignInPage)}>{say("sign-in.open-again")}</Button>
                {/* The way on for whom the browser does not come back. */}
                <Button onClick={() => void press(commands.startSignInWithCode)}>{say("sign-in.use-code")}</Button>
              </>
            )}
            {code && <CopyCode code={code} />}
            <Button key="cancel" onClick={() => void commands.cancelSignIn()}>
              {say("sign-in.cancel")}
            </Button>
          </div>
        )}
      </div>
      {!underWay && (
        <div ref={buttons} className="sign-in-actions" onKeyDownCapture={onKeyDownCapture} {...passing}>
          <Button
            primary
            onClick={() => {
              if (signedIn && from) goBackToInstance(from.id, partAt(window.location.hash));
              else if (signedIn) goTo("instances");
              else void press(commands.startSignIn);
            }}
          >
            {signedIn ? say(from ? "sign-in.to-instance" : "sign-in.to-instances") : say("sign-in.start")}
            <Icon size={16} strokeWidth={2.5}>
              <path d="M5 12h14M13 6l6 6-6 6" />
            </Icon>
          </Button>
          {type === "signedOut" && (
            <Button link onClick={() => void press(commands.startSignInWithCode)}>
              {say("sign-in.use-code")}
            </Button>
          )}
        </div>
      )}
      <Steps signIn={signIn} passing={passing} />
      {!signedIn && (
        <p className="sign-in-safe">
          <Icon size={16}>
            <path d="M12 3 5 6v6c0 4 3 7 7 9 4-2 7-5 7-9V6l-7-3Z" />
          </Icon>
          {say("sign-in.password")}
        </p>
      )}
    </>
  );
}
