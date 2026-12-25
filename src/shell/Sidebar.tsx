import type { MouseEvent, Ref } from "react";
import { Icon } from "../parts/Icon";
import { TaskTray } from "../tasks/TaskTray";
import { addressOf, type Screen, SCREENS } from "./route";
import { ABOUT } from "./screens";

/** The play mark of the app icon, src-tauri/icons/icon.svg. */
function Mark() {
  return (
    <svg aria-hidden="true" className="mark" width="24" height="24" viewBox="64 64 896 896">
      <rect x="64" y="64" width="896" height="896" rx="160" />
      <path d="M400 304 L736 512 L400 720 Z" />
    </svg>
  );
}

/**
 * With Ctrl or Shift held, the web view would open the link in a new window, which the launcher
 * refuses. The screen opens here as with any other click.
 */
function openHere(event: MouseEvent<HTMLAnchorElement>) {
  if (!event.ctrlKey && !event.shiftKey) return;
  event.preventDefault();
  window.location.hash = event.currentTarget.hash;
}

interface Props {
  /** The screen that is open. */
  open: Screen;
  /** The link of that screen. */
  current: Ref<HTMLAnchorElement>;
  /** Called when the task tray went away while the keyboard was in it. */
  onTrayGone: () => void;
}

/** The left side of the window, the same on every screen. */
export function Sidebar({ open, current, onTrayGone }: Props) {
  const link = (screen: Screen) => ({
    href: addressOf(screen),
    "aria-current": screen === open ? ("page" as const) : undefined,
    ref: screen === open ? current : undefined,
    onClick: openHere,
  });
  return (
    <nav aria-label="Main" className="sidebar">
      <div className="brand">
        <Mark />
        MC Launcher
      </div>
      <div className="sidebar-screens">
        {SCREENS.filter((screen) => screen !== "account").map((screen) => (
          <a key={screen} className="sidebar-screen" {...link(screen)}>
            <Icon size={18}>{ABOUT[screen].drawing}</Icon>
            {ABOUT[screen].name}
          </a>
        ))}
      </div>
      <TaskTray onGone={onTrayGone} />
      <a className="sidebar-account" {...link("account")}>
        <span className="sidebar-face">
          <Icon size={20}>{ABOUT.account.drawing}</Icon>
        </span>
        <span className="sidebar-account-words">
          <span className="sidebar-account-name">{ABOUT.account.name}</span>{" "}
          <span className="sidebar-account-line">Not signed in</span>
        </span>
      </a>
    </nav>
  );
}
