import type { ReactNode } from "react";
import { say } from "../text/say";
import "./filterCard.css";

interface Props {
  /** The filters, each a `Ticks`. */
  filters: ReactNode;
  /** The list, and what stands below it. */
  children: ReactNode;
}

/** A list with the card of its filters on the left. All of them are open, and in view from 1280 by 800 pixels on. */
export function Filtered({ filters, children }: Props) {
  return (
    <div className="filtered">
      <aside className="filter-card" aria-label={say("filters.name")}>
        {filters}
      </aside>
      {children}
    </div>
  );
}

interface OfTicks<T extends string> {
  name: string;
  /** Each box, with its name. */
  choices: readonly (readonly [T, string])[];
  ticked: readonly T[];
  onChange: (ticked: T[]) => void;
}

/** Boxes to tick that belong together, below their name. */
export function Ticks<T extends string>({ name, choices, ticked, onChange }: OfTicks<T>) {
  return (
    <fieldset className="ticks">
      <legend>{name}</legend>
      {choices.map(([choice, words]) => (
        <label key={choice}>
          <input
            type="checkbox"
            checked={ticked.includes(choice)}
            onChange={(event) =>
              onChange(event.target.checked ? [...ticked, choice] : ticked.filter((other) => other !== choice))
            }
          />
          {words}
        </label>
      ))}
    </fieldset>
  );
}
