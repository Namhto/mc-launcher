import type { ReactNode, Ref } from "react";
import { say, type TextKey } from "../text/say";
import { openHere } from "./openHere";

interface Props {
  /** Its title. */
  name: TextKey;
  /** What the screen is for, in one line. */
  line?: TextKey;
  /** The screen that this one opened from, and its address. */
  from?: { name: TextKey; address: string };
  /** The title, which takes the keyboard when the screen opens. */
  heading: Ref<HTMLHeadingElement>;
  /** What the player can do on the screen as a whole, on the other side of the title. */
  children?: ReactNode;
}

/** The top of every screen beside the sidebar. */
export function ScreenHead({ name, line, from, heading, children }: Props) {
  return (
    <div className="screen-head">
      <div>
        {from && (
          <p>
            <a className="screen-back" href={from.address} onClick={openHere}>
              {say(from.name)}
            </a>{" "}
            / {say(name)}
          </p>
        )}
        <h1 ref={heading} tabIndex={-1}>
          {say(name)}
        </h1>
        {line && <p>{say(line)}</p>}
      </div>
      {children}
    </div>
  );
}
