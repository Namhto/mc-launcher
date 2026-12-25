import { useEffect, useRef } from "react";
import { Icon } from "./parts/Icon";
import { Diagnostics } from "./settings/Diagnostics";
import { useScreen } from "./shell/route";
import { ABOUT } from "./shell/screens";
import "./shell/shell.css";
import { Sidebar } from "./shell/Sidebar";

/** The whole window: the sidebar, and beside it the screen that is open. */
export function App() {
  const open = useScreen();
  const { name, title = name, line, drawing } = ABOUT[open];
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

  return (
    <>
      <Sidebar open={open} current={current} onTrayGone={() => current.current?.focus()} />
      <main aria-label="MC Launcher">
        <div className="screen-head">
          <h1 ref={heading} tabIndex={-1}>
            {title}
          </h1>
          {line && <p>{line}</p>}
        </div>
        {/* Stands in for what the stories of each screen build. */}
        <p className="not-here-yet">
          <Icon size={26}>{drawing}</Icon>
          {open === "settings" ? "The rest of this screen" : "This screen"} comes with a later
          version of MC Launcher.
        </p>
        {open === "settings" && <Diagnostics />}
      </main>
    </>
  );
}
