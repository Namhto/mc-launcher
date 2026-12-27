import { useEffect, useRef } from "react";
import { InstancesScreen } from "./instances/InstancesScreen";
import { NewInstance } from "./new-instance/NewInstance";
import { Icon } from "./parts/Icon";
import { Settings } from "./settings/Settings";
import { addressOf, NEW_INSTANCE, SIGN_IN, useScreen } from "./shell/route";
import { ScreenHead } from "./shell/ScreenHead";
import { ABOUT } from "./shell/screens";
import "./shell/shell.css";
import { Sidebar } from "./shell/Sidebar";
import { SignInScreen } from "./sign-in/SignInScreen";
import { useSignIn } from "./sign-in/useSignIn";
import { say } from "./text/say";

/** The whole window: the sidebar, and beside it the screen that is open. The sign-in has it alone. */
export function App() {
  const open = useScreen();
  const signIn = useSignIn();
  const current = useRef<HTMLAnchorElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  // A new screen begins at its top, and the keyboard and a screen reader go on from its title. The
  // first screen leaves both where the window puts them.
  const shown = useRef(open);
  useEffect(() => {
    if (shown.current === open) return;
    shown.current = open;
    document.documentElement.scrollTop = 0;
    heading.current?.focus();
  }, [open]);

  if (open === SIGN_IN) return <SignInScreen signIn={signIn} heading={heading} />;

  // What opens from a screen of the sidebar has a title of its own.
  const screen = open === NEW_INSTANCE ? "instances" : open;
  const { name, title = name, line, drawing } = ABOUT[screen];
  return (
    <>
      <Sidebar open={screen} signIn={signIn} current={current} onTrayGone={() => current.current?.focus()} />
      <main aria-label={say("app.name")}>
        {open === NEW_INSTANCE ? (
          <>
            <ScreenHead
              name="new-instance.title"
              line="new-instance.line"
              from={{ name, address: addressOf(screen) }}
              heading={heading}
            />
            <NewInstance />
          </>
        ) : open === "instances" ? (
          <InstancesScreen heading={heading} />
        ) : (
          <>
            <ScreenHead name={title} line={line} heading={heading} />
            {open === "settings" ? (
              <Settings signIn={signIn} />
            ) : (
              // Stands in for what the stories of each screen build.
              <div className="not-here-yet">
                <Icon size={26}>{drawing}</Icon>
                <p>{say("screen.later")}</p>
              </div>
            )}
          </>
        )}
      </main>
    </>
  );
}
