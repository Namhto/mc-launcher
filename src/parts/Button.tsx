import type { ComponentProps } from "react";
import "./button.css";

interface Props extends Omit<ComponentProps<"button">, "className"> {
  /** The filled button for the main action. No other action on the screen has one. */
  primary?: boolean;
  /** Takes something away. It is outlined in the colour of danger. */
  danger?: boolean;
  /** How far the work is that the button shows, in percent. Nothing when no number is known yet. */
  progress?: number | null;
}

/** Looks like a button, and leads to another screen. */
export function ButtonLink({ primary = false, ...rest }: Omit<ComponentProps<"a">, "className"> & Pick<Props, "primary">) {
  return <a className={primary ? "button button-primary" : "button"} {...rest} />;
}

/** The button of every screen: outlined, or filled for the main action. */
export function Button({ primary = false, danger = false, type = "button", progress, children, ...rest }: Props) {
  const isWorking = progress !== undefined;
  const look = isWorking ? " button-working" : primary ? " button-primary" : danger ? " button-danger" : "";
  return (
    <button type={type} className={`button${look}`} {...rest}>
      {isWorking && <span aria-hidden="true" className="button-progress" style={{ width: `${progress ?? 0}%` }} />}
      {children}
    </button>
  );
}
