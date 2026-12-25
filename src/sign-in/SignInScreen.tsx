import { type ReactNode, type Ref, useRef, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Mark } from "../shell/Mark";
import { openHere } from "../shell/openHere";
import { addressOf } from "../shell/route";
import { say } from "../text/say";
import "./signIn.css";

interface Props {
  signIn: SignIn | undefined;
  /** The title of the screen. */
  heading: Ref<HTMLHeadingElement>;
}

/** The sign-in, which has the whole window. The password is typed in the browser and never here. */
export function SignInScreen({ signIn, heading }: Props) {
  const start = useRef<HTMLButtonElement>(null);
  // Why a press did not work. What ends a sign-in comes with its state.
  const [refusal, setRefusal] = useState("");
  const underWay = signIn?.type === "inBrowser" || signIn?.type === "finishing";
  const problem = refusal || (signIn?.type === "signedOut" ? signIn.problem?.message : "");

  const press = async (command: typeof commands.startSignIn) => {
    setRefusal("");
    const answer = await command();
    if (answer.status === "error") setRefusal(answer.error.message);
  };
  const cancel = async () => {
    // The button goes away with the wait, and the keyboard would be nowhere.
    start.current?.focus();
    setRefusal("");
    await commands.cancelSignIn();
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
            {say("sign-in.title")}
          </h1>
          <p>{say("sign-in.line")}</p>
          <div className="sign-in-actions">
            {signIn?.type === "signedIn" ? (
              <a href={addressOf("instances")} onClick={openHere}>
                {say("sign-in.to-instances")}
              </a>
            ) : (
              <>
                <Button
                  ref={start}
                  primary
                  aria-disabled={underWay}
                  onClick={() => !underWay && void press(commands.startSignIn)}
                >
                  {say("sign-in.start")}
                  <Icon size={16} strokeWidth={2.5}>
                    <path d="M5 12h14M13 6l6 6-6 6" />
                  </Icon>
                </Button>
                <a href={addressOf("instances")} onClick={openHere}>
                  {say("sign-in.not-now")}
                </a>
              </>
            )}
          </div>
        </div>
        <p className="sign-in-notice">{say("app.not-official")}</p>
      </section>
      <div className="sign-in-state">
        <div className="sign-in-said">
          <div role="alert">{problem && <Panel kind="problem">{problem}</Panel>}</div>
          <div role="status">
            {signIn?.type === "inBrowser" && (
              <Panel title={say("sign-in.in-browser.title")}>{say("sign-in.in-browser")}</Panel>
            )}
            {signIn?.type === "finishing" && (
              <Panel title={say("sign-in.finishing.title")}>{say("sign-in.finishing")}</Panel>
            )}
            {signIn?.type === "signedIn" && (
              <Panel title={say("sign-in.signed-in.title")}>{say("sign-in.signed-in")}</Panel>
            )}
          </div>
        </div>
        {underWay && (
          <div className="sign-in-wait">
            {signIn.type === "inBrowser" && (
              <Button onClick={() => void press(commands.openSignInPage)}>{say("sign-in.open-again")}</Button>
            )}
            <Button onClick={() => void cancel()}>{say("sign-in.cancel")}</Button>
          </div>
        )}
        <p className="sign-in-safe">
          <Icon size={18}>
            <path d="M12 3 5 6v6c0 4 3 7 7 9 4-2 7-5 7-9V6l-7-3Z" />
          </Icon>
          {say("sign-in.password")}
        </p>
      </div>
    </main>
  );
}

function Panel({ kind = "progress", title, children }: { kind?: string; title?: string; children: ReactNode }) {
  return (
    <div className={`sign-in-panel sign-in-panel-${kind}`}>
      {title && <strong>{title}</strong>}
      <span>{children}</span>
    </div>
  );
}
