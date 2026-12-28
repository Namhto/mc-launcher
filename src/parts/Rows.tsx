import type { ReactNode } from "react";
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
