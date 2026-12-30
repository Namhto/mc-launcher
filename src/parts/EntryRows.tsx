import type { MouseEventHandler, ReactNode } from "react";
import "./entryRows.css";
import { Icon } from "./Icon";
import { Problem } from "./Problem";

interface OfAName {
  name: string;
  href: string;
  onClick: MouseEventHandler<HTMLAnchorElement>;
  /** It lies over the whole row, so it says what the row has no room for. */
  tooltip: string;
}

/** The name of an entry of a list. A press anywhere on its row leads into it. */
export const EntryName = ({ name, tooltip, ...link }: OfAName) => (
  <h2>
    <a title={tooltip} {...link}>
      {name}
    </a>
    <Icon size={14}>
      <path d="m9 6 6 6-6 6" />
    </Icon>
  </h2>
);

interface OfABroken {
  /** All that is known of it. */
  id: string;
  /** Why it cannot be used. */
  problem: string;
  /** What can be done about it. */
  children: ReactNode;
  /** Why that did not work. */
  refused: string;
}

/** What stands in the row of an entry whose file cannot be used. */
export const BrokenEntry = ({ id, problem, children, refused }: OfABroken) => (
  <>
    <span className="entry-row-sign">
      <Icon size={20}>
        <path d="M12 4 2.8 20h18.4ZM12 10.5v4M12 17.2v.1" />
      </Icon>
    </span>
    <div className="entry-row-words">
      <h2>
        <span title={id}>{id}</span>
      </h2>
      <p className="entry-problem">{problem}</p>
    </div>
    {children}
    <Problem>{refused}</Problem>
  </>
);
