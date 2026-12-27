import type { ReactNode } from "react";
import "./tile.css";

interface Props {
  /** The choice that the tile belongs to. One tile of a group is chosen. */
  group: string;
  name: string;
  checked: boolean;
  onChange: () => void;
  /** What it means, in a line or two. */
  children: ReactNode;
}

/** The tiles of one choice, side by side. */
export function Tiles({ children }: { children: ReactNode }) {
  return <div className="tiles">{children}</div>;
}

/** One of a few ways that the player can go, with a line that says what it means. */
export function Tile({ group, name, checked, onChange, children }: Props) {
  return (
    <label className="tile">
      <span className="tile-name">
        <input type="radio" name={group} checked={checked} onChange={onChange} />
        {name}
      </span>{" "}
      <span className="tile-line">{children}</span>
    </label>
  );
}
