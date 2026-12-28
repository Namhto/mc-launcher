import { type ComponentProps, useId } from "react";
import "./choice.css";
import { Dropdown } from "./Dropdown";

interface Props<Value extends string> extends Omit<ComponentProps<typeof Dropdown<Value>>, "labelledBy"> {
  /** What is chosen, in plain words: "When a game starts". */
  name: string;
}

/** The filter of a list, with a few values to choose from. A setting is a Row with the Dropdown in it. */
export function Choice<Value extends string>({ name, ...dropdown }: Props<Value>) {
  const id = useId();
  return (
    <div className="choice">
      <span id={id}>{name}</span>
      <Dropdown labelledBy={id} {...dropdown} />
    </div>
  );
}
