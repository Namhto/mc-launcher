import { type ReactNode, useId } from "react";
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

/** What a row is about, and beside it what the player can do. */
export function Row({ picture, name, line, children, isTall = false }: Props) {
  return (
    <div className={isTall ? "row row-tall" : "row"}>
      {picture}
      <div className={picture ? "row-words row-words-large" : "row-words"}>
        <span className="row-name">{name}</span>
        {line && <span className="row-line">{line}</span>}
      </div>
      <div className="row-control">{children}</div>
    </div>
  );
}
