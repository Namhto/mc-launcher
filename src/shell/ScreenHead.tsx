import type { ReactNode, Ref } from "react";
import { openHere } from "./openHere";

interface Props {
  /** Its title. The name of an instance is one too. */
  name: string;
  /** What the screen is for, in one line. */
  line?: string;
  /** The screen that this one opened from, and its address. */
  from?: { name: string; address: string };
  /** Stands before the title. */
  picture?: ReactNode;
  /** Stands below the title. */
  tags?: ReactNode;
  /** The title, which takes the keyboard when the screen opens. */
  heading: Ref<HTMLHeadingElement>;
  /** What the player can do on the screen as a whole, on the other side of the title. */
  children?: ReactNode;
}

/** The top of every screen beside the sidebar. */
export function ScreenHead({ name, line, from, picture, tags, heading, children }: Props) {
  return (
    <>
      {from && (
        <p className="screen-from">
          <a className="screen-back" href={from.address} onClick={openHere}>
            {from.name}
          </a>{" "}
          <span>/ {name}</span>
        </p>
      )}
      <div className="screen-head">
        {picture}
        <div>
          <h1 ref={heading} tabIndex={-1}>
            {name}
          </h1>
          {line && <p>{line}</p>}
          {tags}
        </div>
        {children}
      </div>
    </>
  );
}
