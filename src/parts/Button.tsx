import type { ComponentProps } from "react";
import "./button.css";

interface Props extends Omit<ComponentProps<"button">, "className" | "type"> {
  /** The filled button for the main action. No other action on the screen has one. */
  primary?: boolean;
}

/** The button of every screen: outlined, or filled for the main action. */
export function Button({ primary = false, ...rest }: Props) {
  return (
    <button type="button" className={primary ? "button button-primary" : "button"} {...rest} />
  );
}
