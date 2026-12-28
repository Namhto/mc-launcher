import type { ReactNode } from "react";
import type { TextKey } from "../text/say";
import type { Screen } from "./route";

interface About {
  /** The word in the sidebar. */
  name: TextKey;
  /** The title of the screen, where it is not that word. */
  title?: TextKey;
  /** What the screen is for, in one line under its title. */
  line?: TextKey;
  /** How wide its content gets. Without it, it is a list. */
  width?: Width;
  drawing: ReactNode;
}

/** The class of what is not as wide as a list, see shell.css. */
export type Width = "as-form" | "as-cards";

export const ABOUT: Record<Screen, About> = {
  instances: {
    name: "screen.instances",
    line: "screen.instances.line",
    width: "as-cards",
    drawing: (
      <g strokeLinecap="butt" strokeLinejoin="miter">
        <rect x="3" y="3" width="7" height="7" />
        <rect x="14" y="3" width="7" height="7" />
        <rect x="3" y="14" width="7" height="7" />
        <rect x="14" y="14" width="7" height="7" />
      </g>
    ),
  },
  presets: {
    name: "screen.presets",
    line: "screen.presets.line",
    drawing: (
      <g strokeLinecap="butt">
        <path d="M12 3 3 8l9 5 9-5-9-5Z" />
        <path d="m3 13 9 5 9-5" />
      </g>
    ),
  },
  modpacks: {
    name: "screen.modpacks",
    line: "screen.modpacks.line",
    drawing: (
      <g strokeLinecap="butt">
        <path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" />
        <path d="m4 7 8 4 8-4M12 11v10" />
      </g>
    ),
  },
  servers: {
    name: "screen.servers",
    line: "screen.servers.line",
    drawing: (
      <>
        <rect x="3" y="4" width="18" height="7" rx="1" />
        <rect x="3" y="13" width="18" height="7" rx="1" />
        <path d="M7 7.5h.01M7 16.5h.01" />
      </>
    ),
  },
  screenshots: {
    name: "screen.screenshots",
    line: "screen.screenshots.line",
    width: "as-cards",
    drawing: (
      <>
        <rect x="3" y="4" width="18" height="16" rx="1" />
        <circle cx="8.5" cy="9.5" r="1.5" />
        <path d="m4 18 5-5 4 4 3-3 4 4" />
      </>
    ),
  },
  settings: {
    name: "screen.settings",
    width: "as-form",
    drawing: (
      <>
        <path d="M4 6h8M18 6h2M4 12h2M12 12h8M4 18h10M20 18h0" />
        <circle cx="15" cy="6" r="2.5" />
        <circle cx="9" cy="12" r="2.5" />
        <circle cx="17" cy="18" r="2.5" />
      </>
    ),
  },
  account: {
    name: "screen.account",
    title: "screen.account.title",
    width: "as-form",
    drawing: (
      <>
        <circle cx="12" cy="8" r="4" />
        <path d="M4 21c0-4.5 3.5-7 8-7s8 2.5 8 7" />
      </>
    ),
  },
};
