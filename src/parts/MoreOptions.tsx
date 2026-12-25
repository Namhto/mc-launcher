import type { ReactNode } from "react";
import { say } from "../text/say";
import { Icon } from "./Icon";
import "./moreOptions.css";

interface Props {
  /** What the section holds, in one line. It is read while the section is closed. */
  hint: string;
  /** Whether a value inside differs from its default. */
  changed?: boolean;
  /** The controls that most players leave as they are. */
  children: ReactNode;
}

/**
 * The closed section of a screen that holds its less common controls. Its name is the same on every
 * screen, so it cannot be given another one.
 */
export function MoreOptions({ hint, changed = false, children }: Props) {
  return (
    // The browser opens and closes it, by mouse and keyboard, and tells a screen reader which it is.
    <details className="more-options">
      <summary>
        <Icon size={14} strokeWidth={2.5}>
          <path d="m9 6 6 6-6 6" />
        </Icon>
        {say("more-options.title")} <span className="more-options-hint">{hint}</span>{" "}
        {changed && <span className="more-options-changed">{say("more-options.changed")}</span>}
      </summary>
      <div className="more-options-inside">{children}</div>
    </details>
  );
}
