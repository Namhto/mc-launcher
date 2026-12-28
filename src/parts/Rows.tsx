import { type MouseEventHandler, type ReactNode, useId } from "react";
import { Icon } from "./Icon";
import "./rows.css";

interface Props {
  /** What stands in front of the name. */
  picture?: ReactNode;
  name: ReactNode;
  /** What there is to know about it, below the name. */
  line?: ReactNode;
  /** What the player can do, at the right. */
  children?: ReactNode;
  /** For a line that can become longer: the row has room for two from the beginning, so that nothing moves. */
  isTall?: boolean;
  /** For a line that can become longer still: the row grows below what the player can do, which stays. */
  isSteady?: boolean;
  /** What went wrong with it, in its own words below the line. Empty while nothing has. Such a row is steady. */
  problem?: string;
  /** How what the player did there went. It stands below the button and has its room from the beginning. */
  said?: string;
  /** For a row that can get the keyboard, as when the one before it is gone: what it is called, and the mark by
      which it is found, `data-row`. */
  place?: { label: string; mark: string };
}

/** A card of rows with a line between each and the next. */
export const Rows = ({ children }: { children: ReactNode }) => <div className="rows">{children}</div>;

interface OfAGroup {
  title: string;
  /** One line beside the title that holds for all of its rows. */
  hint?: string;
  children: ReactNode;
}

/** Rows that belong together, below their title. */
export function Group({ title, hint, children }: OfAGroup) {
  const id = useId();
  return (
    <section className="group" aria-labelledby={id}>
      <div className="group-head">
        <h2 id={id}>{title}</h2>
        {hint && <span>{hint}</span>}
      </div>
      <Rows>{children}</Rows>
    </section>
  );
}

interface OfALink {
  href: string;
  onClick: MouseEventHandler<HTMLAnchorElement>;
  name: string;
  line: string;
}

/** A row that leads elsewhere, all of it. */
export const LinkRow = ({ name, line, ...link }: OfALink) => (
  <a className="row row-link" {...link}>
    <span className="row-words">
      <span className="row-name">{name}</span> <span className="row-line">{line}</span>
    </span>
    <Icon size={14} strokeWidth={2.5}>
      <path d="m9 6 6 6-6 6" />
    </Icon>
  </a>
);

/** What a row is about, and beside it what the player can do. */
export function Row({ picture, name, line, children, isTall = false, isSteady = false, problem, said, place }: Props) {
  const kind = ["row", isTall && "row-tall", (isSteady || problem !== undefined) && "row-steady"];
  return (
    <div className={kind.filter(Boolean).join(" ")} {...(place && { role: "group", "aria-label": place.label, "data-row": place.mark, tabIndex: -1 })}>
      {picture}
      <div className={picture ? "row-words row-words-large" : "row-words"}>
        <span className="row-name">{name}</span>
        {line && <span className="row-line">{line}</span>}
        {problem !== undefined && (
          <span role="alert" className="row-problem">
            {problem}
          </span>
        )}
      </div>
      {said === undefined ? (
        <div className="row-control">{children}</div>
      ) : (
        <div className="row-control row-control-said">
          {children}
          <span role="status">{said}</span>
        </div>
      )}
    </div>
  );
}
