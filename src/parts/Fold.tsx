import type { FocusEventHandler, ReactNode } from "react";
import { Icon } from "./Icon";
import "./fold.css";

interface Props {
  title: string;
  /** One line that is read while the section is closed. */
  hint: string;
  /** Stands at the end of the line. */
  tag?: ReactNode;
  /** Whether it holds rows, which go from edge to edge. */
  rows?: boolean;
  /** Opens and closes the section from outside. The player can still do the same. */
  open?: boolean;
  onToggle?: (open: boolean) => void;
  onFocus?: FocusEventHandler;
  onBlur?: FocusEventHandler;
  children: ReactNode;
}

/** A section that is closed until the player opens it. For less common controls there is MoreOptions. */
export function Fold({ title, hint, tag, rows = false, open, onToggle, onFocus, onBlur, children }: Props) {
  return (
    // The browser opens and closes it, by mouse and keyboard, and tells a screen reader which it is.
    <details
      className="fold"
      open={open}
      onToggle={({ currentTarget }) => onToggle?.(currentTarget.open)}
      onFocus={onFocus}
      onBlur={onBlur}
    >
      <summary>
        <Icon size={14} strokeWidth={2.5}>
          <path d="m9 6 6 6-6 6" />
        </Icon>
        {title} <span className="fold-hint">{hint}</span> {tag}
      </summary>
      <div className={rows ? "fold-rows" : "fold-inside"}>{children}</div>
    </details>
  );
}
