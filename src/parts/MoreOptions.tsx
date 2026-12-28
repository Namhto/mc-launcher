import type { ReactNode } from "react";
import { say } from "../text/say";
import { Fold } from "./Fold";

interface Props {
  /** What the section holds, in one line. It is read while the section is closed. */
  hint: string;
  /** Whether a value inside differs from its default. */
  changed?: boolean;
  /** Whether it holds rows, which go from edge to edge. */
  rows?: boolean;
  /** The controls that most players leave as they are. */
  children: ReactNode;
}

/**
 * The closed section of a screen that holds its less common controls. Its name is the same on every
 * screen, so it cannot be given another one.
 */
export function MoreOptions({ hint, changed = false, rows, children }: Props) {
  return (
    <Fold
      title={say("more-options.title")}
      hint={hint}
      rows={rows}
      tag={changed && <span className="fold-changed">{say("more-options.changed")}</span>}
    >
      {children}
    </Fold>
  );
}
