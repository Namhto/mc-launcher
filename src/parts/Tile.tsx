import type { ReactNode } from "react";
import "./tile.css";

interface Props {
  /** The choice that the tile belongs to. One tile of a group is chosen. */
  group: string;
  name: string;
  checked: boolean;
  /** It cannot be chosen now, and its line says why. */
  isOut?: boolean;
  onChange: () => void;
  /** What it means, in a line or two. */
  children: ReactNode;
}

/** The tiles of one choice, side by side. */
export function Tiles({ children }: { children: ReactNode }) {
  return <div className="tiles">{children}</div>;
}

/** One of a few ways that the player can go, with a line that says what it means. */
export function Tile({ group, name, checked, isOut = false, onChange, children }: Props) {
  return (
    <label className={isOut ? "tile tile-out" : "tile"}>
      <span className="tile-name">
        <input type="radio" name={group} checked={checked} 
          // Not `disabled`, which would take the keyboard away from it.
          aria-disabled={isOut}
          onChange={isOut ? () => undefined : onChange}
        />
        {name}
      </span>{" "}
      {/* It can change while the player looks elsewhere on the screen. */}
      <span className="tile-line" aria-live="polite">
        {children}
      </span>
    </label>
  );
}
