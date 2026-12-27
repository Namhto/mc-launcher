import { useEffect, useRef } from "react";
import { InstanceScreen } from "./instances/InstanceScreen";
import { useFailedLaunch } from "./launch/useLaunch";
import { InstancesScreen } from "./instances/InstancesScreen";
import { NewInstance } from "./new-instance/NewInstance";
import { Icon } from "./parts/Icon";
import { Settings } from "./settings/Settings";
import { INSTANCE, NEW_INSTANCE, sidebarOf, SIGN_IN, useInstanceId, useScreen } from "./shell/route";
import { ScreenHead } from "./shell/ScreenHead";
import { ABOUT } from "./shell/screens";
import "./shell/shell.css";
import { Sidebar } from "./shell/Sidebar";
import { SignInScreen } from "./sign-in/SignInScreen";
import { useSignIn } from "./sign-in/useSignIn";
import { ClosingQuestion } from "./tasks/ClosingQuestion";
import { say } from "./text/say";

/** The whole window, and the question before it closes. */
export function App() {
  return (
    <>
      <Screens />
      <ClosingQuestion />
    </>
  );
}

/** The sidebar, and beside it the screen that is open. The sign-in has the window alone. */
function Screens() {
  const open = useScreen();
  const instance = useInstanceId();
  const signIn = useSignIn();
  // Where the Play of that instance is. A player who has gone elsewhere is not taken away from there: the tray
  // has it as well.
  useFailedLaunch((failed) => open === "instances" || (open === INSTANCE && instance === failed));
  const current = useRef<HTMLAnchorElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  // A new screen begins at its top, and the keyboard and a screen reader go on from its title. The
  // first screen leaves both where the window puts them.
  const place = `${open}/${instance}`;
  const shown = useRef(place);
  useEffect(() => {
    if (shown.current === place) return;
    shown.current = place;
    document.documentElement.scrollTop = 0;
    heading.current?.focus();
  }, [place]);

  if (open === SIGN_IN) return <SignInScreen signIn={signIn} heading={heading} />;

  const screen = sidebarOf(open);
  const { name, title = name, line, drawing } = ABOUT[screen];
  return (
    <>
      <Sidebar open={screen} signIn={signIn} current={current} onTrayGone={() => current.current?.focus()} />
      <main aria-label={say("app.name")}>
        {open === NEW_INSTANCE ? (
          <NewInstance heading={heading} />
        ) : open === INSTANCE ? (
          <InstanceScreen key={instance} id={instance} signIn={signIn} heading={heading} />
        ) : open === "instances" ? (
          <InstancesScreen signIn={signIn} heading={heading} />
        ) : (
          <>
            <ScreenHead name={say(title)} line={line && say(line)} heading={heading} />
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
