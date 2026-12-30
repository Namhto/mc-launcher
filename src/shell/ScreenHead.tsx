import type { ReactNode, Ref } from "react";
import { Icon } from "../parts/Icon";
import { openHere } from "./openHere";

interface Props {
  /** Its title. The name of an instance is one too. */
  name: string;
  /** What the screen is for, in one line. */
  line?: string;
  /** What the player wrote themselves, in place of that line. Its place stays while there is nothing, so that nothing below it moves. */
  ownLine?: string;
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
export function ScreenHead({ name, line, ownLine, from, picture, tags, heading, children }: Props) {
  return (
    <>
      {from && (
        <a className="screen-back" href={from.address} onClick={openHere}>
          <Icon size={14}>
            <path d="M19 12H5M11 18l-6-6 6-6" />
          </Icon>
          <span title={from.name}>{from.name}</span>
        </a>
      )}
      <div className="screen-head">
        {picture}
        <div>
          <h1 ref={heading} tabIndex={-1}>
            {name}
          </h1>
          {(line || ownLine !== undefined || tags) && (
            <div className="screen-about">
              {line && <p>{line}</p>}
              {ownLine !== undefined && (
                <p className="screen-own-line" title={ownLine}>
                  {ownLine || "\u00a0"}
                </p>
              )}
              {tags}
            </div>
          )}
        </div>
        {children}
      </div>
    </>
  );
}
