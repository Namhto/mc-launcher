import { type Ref, useEffect, useRef } from "react";
import type { SignIn } from "../core/bindings";
import { RunningGames } from "../launch/Running";
import { Icon } from "../parts/Icon";
import { TaskTray } from "../tasks/TaskTray";
import { say } from "../text/say";
import { Face } from "./Face";
import { Mark } from "./Mark";
import { NeedsMark } from "./NeedsMark";
import { openHere } from "./openHere";
import { addressOf, type Place, type Screen, SCREENS, SIGN_IN, sidebarOf } from "./route";
import { ABOUT } from "./screens";

interface Props {
  /** The screen that is open. */
  open: Screen;
  signIn: SignIn | undefined;
  /** Whether it shows signs alone. The name of each stands beside it when the pointer or the keyboard is on it. */
  isCollapsed: boolean;
  onCollapse: (collapsed: boolean) => void;
  /** Why the last change of its width was not saved, or nothing. */
  refused: string;
  /** The link of that screen. */
  current: Ref<HTMLAnchorElement>;
  /** Called when the task tray went away while the keyboard was in it. */
  onTrayGone: () => void;
}

/** Whether only the player can put right what is wrong. A session that the launcher will renew is no such thing. */
function needsPlayer(signIn: SignIn | undefined) {
  if (signIn?.type === "signedIn") return signIn.problem?.code === "account";
  return signIn?.type === "signedOut" && signIn.problem?.code === "signInOver";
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
      return say(needsPlayer(signIn) ? "sidebar.account-problem" : "sidebar.signed-in");
    case "signedOut":
      // Nobody signed out, so the player has to learn of it without being asked.
      return say(needsPlayer(signIn) ? "sidebar.sign-in-again" : "sidebar.not-signed-in");
    default:
      // The core has not said it yet. The space keeps the line.
      return "\u00a0";
  }
}

/** The left side of the window, the same on every screen. */
export function Sidebar({ open, signIn, isCollapsed, onCollapse, refused, current, onTrayGone }: Props) {
  const middle = useRef<HTMLDivElement>(null);
  // An item that becomes the current one is in view, and so it is when a task or a lower window leaves less
  // room. More room moves nothing: the player may have scrolled to a game. The first call is the beginning.
  useEffect(() => {
    const part = middle.current!;
    let height = Infinity;
    const watch = new ResizeObserver(() => {
      const before = height;
      height = part.clientHeight;
      if (height < before) part.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest" });
    });
    watch.observe(part);
    return () => watch.disconnect();
  }, [open]);
  const link = (screen: Place) => {
    const isOpen = sidebarOf(screen) === open;
    return {
      href: addressOf(screen),
      "aria-current": isOpen ? ("page" as const) : undefined,
      ref: isOpen ? current : undefined,
      onClick: openHere,
    };
  };
  const player = signIn?.type === "signedIn" ? signIn.player : undefined;
  return (
    <nav aria-label={say("sidebar.name")} className={isCollapsed ? "sidebar sidebar-collapsed" : "sidebar"}>
      <div className="brand">
        <Mark size={24} />
        <span className="brand-name">{say("app.name")}</span>
      </div>
      <button type="button" className="sidebar-arrow" aria-expanded={!isCollapsed} onClick={() => onCollapse(!isCollapsed)}>
        <span className="sidebar-arrow-sign">
          <Icon size={14} strokeWidth={2.5}>
            <path d={isCollapsed ? "m9 6 6 6-6 6" : "m15 6-6 6 6 6"} />
          </Icon>
        </span>
        <span className="sidebar-label">
          {say(isCollapsed ? "sidebar.expand" : "sidebar.collapse")}
          {refused && (
            <span role="alert" className="sidebar-refused">
              {refused}
            </span>
          )}
        </span>
      </button>
      <div ref={middle} className="sidebar-middle">
        <div className="sidebar-screens">
          {SCREENS.filter((screen) => screen !== "account").map((screen) => (
            <a key={screen} className="sidebar-screen" {...link(screen)}>
              <Icon size={18}>{ABOUT[screen].drawing}</Icon>
              <span className="sidebar-label">{say(ABOUT[screen].name)}</span>
            </a>
          ))}
        </div>
        <RunningGames />
      </div>
      <div className="sidebar-low">
        <TaskTray onGone={onTrayGone} />
        <a className="sidebar-account" {...link(player ? "account" : SIGN_IN)}>
          <span className="sidebar-face">
            {player?.face ? <Face colours={player.face} /> : <Icon size={20}>{ABOUT.account.drawing}</Icon>}
          </span>
          <span className="sidebar-label">
            <span className="sidebar-account-words">
              <span className="sidebar-account-name">{player?.name ?? say(ABOUT.account.name)}</span>{" "}
              <span className={needsPlayer(signIn) ? "sidebar-account-line sidebar-account-needs" : "sidebar-account-line"}>
                {accountLine(signIn)}
              </span>
            </span>
          </span>
          {needsPlayer(signIn) && <NeedsMark />}
        </a>
      </div>
    </nav>
  );
}
