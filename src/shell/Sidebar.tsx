import type { Ref } from "react";
import type { SignIn } from "../core/bindings";
import { RunningGames } from "../launch/Running";
import { Icon } from "../parts/Icon";
import { TaskTray } from "../tasks/TaskTray";
import { say } from "../text/say";
import { Face } from "./Face";
import { Mark } from "./Mark";
import { openHere } from "./openHere";
import { addressOf, type Place, SCREENS, SIGN_IN } from "./route";
import { ABOUT } from "./screens";

interface Props {
  /** The screen that is open. */
  open: Place;
  signIn: SignIn | undefined;
  /** The link of that screen. */
  current: Ref<HTMLAnchorElement>;
  /** Called when the task tray went away while the keyboard was in it. */
  onTrayGone: () => void;
}

/** How it stands with the account, below the name of the player or the word Account. */
function accountLine(signIn: SignIn | undefined) {
  switch (signIn?.type) {
    case "inBrowser":
    case "gettingCode":
    case "withCode":
    case "finishing":
    case "askingXbox":
    case "askingMinecraft":
    case "loadingProfile":
      return say("sidebar.signing-in");
    case "signedIn":
      return say("sidebar.signed-in");
    case "signedOut":
      // Nobody signed out, so the player has to learn of it without being asked.
      return say(signIn.problem?.code === "signInOver" ? "sidebar.sign-in-again" : "sidebar.not-signed-in");
    default:
      // The core has not said it yet. The space keeps the line.
      return "\u00a0";
  }
}

/** The left side of the window, the same on every screen. */
export function Sidebar({ open, signIn, current, onTrayGone }: Props) {
  const link = (screen: Place) => ({
    href: addressOf(screen),
    "aria-current": screen === open ? ("page" as const) : undefined,
    ref: screen === open ? current : undefined,
    onClick: openHere,
  });
  const player = signIn?.type === "signedIn" ? signIn.player : undefined;
  return (
    <nav aria-label={say("sidebar.name")} className="sidebar">
      <div className="brand">
        <Mark size={24} />
        {say("app.name")}
      </div>
      <div className="sidebar-screens">
        {SCREENS.filter((screen) => screen !== "account").map((screen) => (
          <a key={screen} className="sidebar-screen" {...link(screen)}>
            <Icon size={18}>{ABOUT[screen].drawing}</Icon>
            {say(ABOUT[screen].name)}
          </a>
        ))}
      </div>
      <RunningGames />
      <TaskTray onGone={onTrayGone} />
      <a className="sidebar-account" {...link(player ? "account" : SIGN_IN)}>
        <span className="sidebar-face">
          {player?.face ? <Face colours={player.face} /> : <Icon size={20}>{ABOUT.account.drawing}</Icon>}
        </span>
        <span className="sidebar-account-words">
          <span className="sidebar-account-name">{player?.name ?? say(ABOUT.account.name)}</span>{" "}
          <span className="sidebar-account-line">{accountLine(signIn)}</span>
        </span>
      </a>
    </nav>
  );
}
