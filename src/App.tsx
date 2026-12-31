import { useEffect, useRef, useState } from "react";
import { AccountScreen } from "./account/AccountScreen";
import { AddMods } from "./browse/AddMods";
import { AddPacks } from "./browse/AddPacks";
import { onCoreEvent } from "./core/events";
import { InstanceScreen } from "./instances/InstanceScreen";
import { useFailedLaunch } from "./launch/useLaunch";
import { InstancesScreen } from "./instances/InstancesScreen";
import { NewInstance } from "./new-instance/NewInstance";
import { Icon } from "./parts/Icon";
import { AddToPreset } from "./presets/AddToPreset";
import { ApplyPreset } from "./presets/ApplyPreset";
import { PresetScreen } from "./presets/PresetScreen";
import { PresetsScreen } from "./presets/PresetsScreen";
import { EasterEgg } from "./settings/egg/EasterEgg";
import { Settings } from "./settings/Settings";
import { ADD_MODS, ADD_PACKS, ADD_SHADERS, ADD_TO_PRESET, APPLY_PRESET, APPLY_TO_INSTANCE, goBackToInstance, goTo, INSTANCE, NEW_IN_PLACE, NEW_INSTANCE, NEW_WITH_PRESET, PRESET, sidebarOf, SIGN_IN, useGivenPreset, useInstancePart, useIsChoice, useIsFromList, useShownId, usePresetPart, useScreen } from "./shell/route";
import { ScreenHead } from "./shell/ScreenHead";
import { ABOUT } from "./shell/screens";
import "./shell/shell.css";
import { Sidebar } from "./shell/Sidebar";
import { useCollapsed } from "./shell/useCollapsed";
import { SignInFromInstance, SignInScreen } from "./sign-in/SignInScreen";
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

/** The sidebar, and beside it the screen that is open and the notice. */
function Screens() {
  const open = useScreen();
  const shownId = useShownId();
  const signIn = useSignIn();
  const { isCollapsed, refused, change } = useCollapsed();
  // Where the Play of that instance is. A player who has gone elsewhere is not taken away from there: the tray
  // has it as well.
  useFailedLaunch((failed) => open === "instances" || (open === INSTANCE && shownId === failed));
  // The one press after the first sign-in is Play. A message about the sign-in stays to be read.
  const isDone = open === SIGN_IN && signIn?.type === "signedIn" && !signIn.problem;
  const [isReady, setIsReady] = useState(false);
  // Whoever signs in once more later stays where they are.
  if (isReady && open !== SIGN_IN) setIsReady(false);
  useEffect(() => onCoreEvent("firstInstance", () => setIsReady(true)).stop, []);
  const part = useInstancePart();
  // Whoever came from an instance is back at it.
  useEffect(() => {
    if (isDone && shownId) goBackToInstance(shownId, part);
    else if (isDone && isReady) goTo("instances");
  }, [isDone, isReady, shownId, part]);
  const current = useRef<HTMLAnchorElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  const givenPreset = useGivenPreset();
  const isChoice = useIsChoice();
  const isFromList = useIsFromList();
  const presetPart = usePresetPart();

  // A new screen begins at its top, and the keyboard and a screen reader go on from its title. The
  // first screen leaves both where the window puts them.
  const place = `${open}/${shownId}`;
  const shown = useRef(place);
  useEffect(() => {
    if (shown.current === place) return;
    shown.current = place;
    document.documentElement.scrollTop = 0;
    heading.current?.focus();
  }, [place]);

  // Otherwise a collapsed sidebar would be open for a moment at each start.
  if (isCollapsed === undefined) return null;
  const screen = sidebarOf(open);
  const { name, line, width, drawing } = ABOUT[screen];
  return (
    <>
      <Sidebar open={screen} signIn={signIn} isCollapsed={isCollapsed} onCollapse={change} refused={refused} current={current} onTrayGone={() => current.current?.focus()} />
      <main aria-label={say("app.name")} className={[NEW_INSTANCE, NEW_WITH_PRESET, NEW_IN_PLACE, APPLY_PRESET, APPLY_TO_INSTANCE].includes(open) ? "as-form" : [INSTANCE, ADD_MODS, ADD_PACKS, ADD_SHADERS].includes(open) ? undefined : width}>
        {open === NEW_INSTANCE ? (
          <NewInstance heading={heading} />
        ) : open === NEW_WITH_PRESET ? (
          <NewInstance key={shownId} preset={shownId} heading={heading} />
        ) : open === NEW_IN_PLACE ? (
          <NewInstance key={place} preset={givenPreset} from={shownId} heading={heading} />
        ) : open === INSTANCE ? (
          <InstanceScreen key={shownId} id={shownId} signIn={signIn} heading={heading} />
        ) : open === ADD_MODS ? (
          <AddMods key={shownId} id={shownId} heading={heading} />
        ) : open === ADD_PACKS ? (
          <AddPacks key={place} id={shownId} kind="resource" heading={heading} />
        ) : open === ADD_SHADERS ? (
          <AddPacks key={place} id={shownId} kind="shader" heading={heading} />
        ) : open === PRESET ? (
          <PresetScreen key={shownId} id={shownId} heading={heading} />
        ) : open === ADD_TO_PRESET ? (
          <AddToPreset key={`${place}/${presetPart}`} id={shownId} shelf={presetPart === "resource-packs" || presetPart === "shader-packs" ? presetPart : "mods"} heading={heading} />
        ) : open === APPLY_PRESET ? (
          <ApplyPreset key={place} preset={shownId} isFromList={isFromList} heading={heading} />
        ) : open === APPLY_TO_INSTANCE ? (
          <ApplyPreset key={place} instance={shownId} preset={isChoice ? undefined : givenPreset} chosen={givenPreset} heading={heading} />
        ) : open === "presets" ? (
          <PresetsScreen heading={heading} />
        ) : open === "instances" ? (
          <InstancesScreen signIn={signIn} heading={heading} />
        ) : open === SIGN_IN && shownId ? (
          <SignInFromInstance id={shownId} signIn={signIn} heading={heading} />
        ) : open === SIGN_IN ? (
          <SignInScreen signIn={signIn} heading={heading} />
        ) : (
          <>
            <ScreenHead name={say(name)} line={line && say(line)} heading={heading} />
            {open === "settings" ? (
              <Settings />
            ) : open === "account" ? (
              <AccountScreen signIn={signIn} />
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
      {open === "settings" && <EasterEgg />}
      <p className="notice">{say("app.not-official")}</p>
    </>
  );
}
