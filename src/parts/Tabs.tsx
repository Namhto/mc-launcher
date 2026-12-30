import type { MouseEventHandler, ReactNode } from "react";
import { number } from "../text/number";
import "./tabs.css";

/** The parts of a thing: links in a row, and at its end the More menu. */
export const Tabs = ({ label, children }: { label: string; children: ReactNode }) => (
  <nav className="tabs" aria-label={label}>
    {children}
  </nav>
);

interface OfATab {
  name: string;
  href: string;
  onClick: MouseEventHandler<HTMLAnchorElement>;
  isOpen: boolean;
  /** How many things are in it. */
  count?: number;
}

/** One part. */
export const Tab = ({ name, isOpen, count = 0, ...link }: OfATab) => (
  <a aria-current={isOpen ? "page" : undefined} {...link}>
    {name}
    {count > 0 && (
      <>
        {" "}
        <span className="tab-count">{number(count)}</span>
      </>
    )}
  </a>
);
