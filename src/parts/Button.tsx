import type { ComponentProps } from "react";
import "./button.css";

interface Props extends Omit<ComponentProps<"button">, "className"> {
  /** The filled button for the main action. No other action on the screen has one. */
  primary?: boolean;
  /** Takes something away. It is outlined in the colour of danger. */
  danger?: boolean;
  /** Has a violet border: it belongs to what goes on now. */
  accent?: boolean;
  /** Looks like a link, for the smaller of two ways on. */
  link?: boolean;
  /** As large as the filled one, for a button that takes its place. */
  large?: boolean;
  /** Has a sign alone, so it needs an `aria-label` and a `title`. */
  square?: boolean;
  /** How far the work is that the button shows, in percent. Nothing when no number is known yet. */
  progress?: number | null;
}

/** Looks like a button, and leads to another screen. */
export function ButtonLink({ primary = false, ...rest }: Omit<ComponentProps<"a">, "className"> & Pick<Props, "primary">) {
  return <a className={primary ? "button button-primary" : "button"} {...rest} />;
}

/** The button that was pressed last with a first click. */
const pressed: { last?: EventTarget } = {};

/** The button of every screen: outlined, or filled for the main action. */
export function Button({ primary = false, danger = false, accent = false, link = false, large = false, square = false, type = "button", progress, children, onKeyDown, onClick, ...rest }: Props) {
  const isWorking = progress !== undefined;
  const looks = { "button-working": isWorking, "button-primary": primary, "button-danger": danger, "button-accent": accent };
  const [look] = Object.entries(looks).find(([, is]) => is) ?? [];
  return (
    <button
      type={type}
      className={link ? "button-link" : ["button", look, large && "button-large", square && "button-square"].filter(Boolean).join(" ")}
      onKeyDown={(event) => {
        // A key that is held down does not press what has just appeared under it, as Play after "Stop game".
        if (event.repeat && event.key === "Enter") event.preventDefault();
        onKeyDown?.(event);
      }}
      onClick={(event) => {
        if (event.detail <= 1) pressed.last = event.currentTarget;
        // Nor does the second click of a double click.
        else if (pressed.last !== event.currentTarget) return event.preventDefault();
        onClick?.(event);
      }}
      {...rest}
    >
      {isWorking && <span aria-hidden="true" className="button-progress" style={{ width: `${progress ?? 0}%` }} />}
      {children}
    </button>
  );
}
