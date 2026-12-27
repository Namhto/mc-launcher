import type { ComponentProps } from "react";
import "./button.css";

interface Props extends Omit<ComponentProps<"button">, "className"> {
  /** The filled button for the main action. No other action on the screen has one. */
  primary?: boolean;
}

/** Looks like a button, and leads to another screen. */
export function ButtonLink({ primary = false, ...rest }: Omit<ComponentProps<"a">, "className"> & Pick<Props, "primary">) {
  return <a className={primary ? "button button-primary" : "button"} {...rest} />;
}

/** The button of every screen: outlined, or filled for the main action. */
export function Button({ primary = false, type = "button", ...rest }: Props) {
  return (
    <button type={type} className={primary ? "button button-primary" : "button"} {...rest} />
  );
}
