import { type ReactNode, type SubmitEvent, useId, useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { say } from "../text/say";
import { Button } from "./Button";
import "./dialog.css";
import { Problem } from "./Problem";

interface Props {
  /** Says what is asked. */
  title: string;
  /** The button that does it, and whether it takes something away. Without one there is only something to read. */
  action?: string;
  /** The button that leaves all as it is, when it is not "Cancel". */
  cancel?: string;
  danger?: boolean;
  /** Why it could not be done. */
  problem: string;
  /** It keeps its height whatever is in it, so that a field stays where it is when it changes what stands below it. */
  isSteady?: boolean;
  /** What is being done, from the press of the button until the answer. The question cannot be left then,
      because Cancel would not stop it. */
  busy?: string;
  onAction?: () => void;
  onClose: () => void;
  children: ReactNode;
}

/** A question before something is done, over the whole window. Escape and Cancel close it. It looks the same
    wherever it was asked, so it stands outside of the part that asks. */
export function Dialog({
  title,
  action,
  cancel = say("dialog.cancel"),
  danger = false,
  problem,
  isSteady = false,
  busy = "",
  onAction,
  onClose,
  children,
}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const status = useRef<HTMLParagraphElement>(null);
  const id = useId();

  useLayoutEffect(() => {
    const shown = dialog.current!;
    // Nothing behind it can be reached, and when it closes the keyboard is where it was.
    shown.showModal();
    // The browser would begin at the content when that scrolls.
    shown.querySelector<HTMLElement>("input, button")!.focus();
    return () => shown.close();
  }, []);

  useLayoutEffect(() => {
    if (busy) status.current!.scrollIntoView({ block: "nearest" });
  }, [busy]);

  const leave = () => {
    if (!busy) onClose();
  };

  return createPortal(
    <dialog
      ref={dialog}
      className={isSteady ? "dialog dialog-steady" : "dialog"}
      aria-labelledby={id}
      onCancel={(event) => {
        event.preventDefault();
        leave();
      }}
      onKeyDown={(event) => {
        // At a second Escape a browser closes it without asking.
        if (busy && event.key === "Escape") event.preventDefault();
      }}
    >
      <form
        onSubmit={(event: SubmitEvent) => {
          event.preventDefault();
          if (!busy) (onAction ?? onClose)();
        }}
      >
        <h2 id={id}>{title}</h2>
        {/* The keyboard can be on it when it scrolls, so that the arrow keys move it. */}
        <div className="dialog-content" role="group" aria-labelledby={id}>
          {children}
          {/* The content above them can be longer than the window. */}
          <Problem toView>{problem}</Problem>
          <p ref={status} role="status">
            {busy}
          </p>
        </div>
        <div className="dialog-actions">
          <Button aria-disabled={busy !== ""} onClick={leave}>
            {cancel}
          </Button>
          {action && (
            <Button primary={!danger} danger={danger} type="submit" aria-disabled={busy !== ""}>
              {action}
            </Button>
          )}
        </div>
      </form>
    </dialog>,
    document.body,
  );
}
