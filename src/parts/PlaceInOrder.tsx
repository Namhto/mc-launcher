import type { KeyboardEvent } from "react";
import { say } from "../text/say";
import { Button } from "./Button";
import { Icon } from "./Icon";
import "./placeInOrder.css";

interface Props {
  name: string;
  /** Its place in the list, beginning with 1, and how many there are. */
  place: number;
  of: number;
  /** Why it cannot be moved now. */
  whyNot?: string;
  onMove: (isUp: boolean) => void;
}

/** The place of a pack in a list whose order counts, and the two buttons that move it. */
export function PlaceInOrder({ name, place, of, whyNot, onMove }: Props) {
  const isAtTheEnd = (isUp: boolean) => place === (isUp ? 1 : of);
  const move = (isUp: boolean) => {
    if (!whyNot && !isAtTheEnd(isUp)) onMove(isUp);
  };
  const moveByKey = (event: KeyboardEvent) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    // Else the page moves as well.
    event.preventDefault();
    move(event.key === "ArrowUp");
  };
  const arrow = (isUp: boolean) => (
    <Button
      square
      aria-label={say(isUp ? "instance-packs.up" : "instance-packs.down", { name })}
      title={whyNot ?? say(isUp ? "instance-packs.up.short" : "instance-packs.down.short")}
      // It keeps the keyboard at the end of the list.
      aria-disabled={!!whyNot || isAtTheEnd(isUp) || undefined}
      onKeyDown={moveByKey}
      onClick={() => move(isUp)}
    >
      <Icon size={16} strokeWidth={2.5}>
        <path d={isUp ? "m6 15 6-6 6 6" : "m6 9 6 6 6-6"} />
      </Icon>
    </Button>
  );
  return (
    <span className="place-in-order">
      <span>{place}</span>
      {arrow(true)}
      {arrow(false)}
    </span>
  );
}
