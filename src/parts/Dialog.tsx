import { type ReactNode, type SubmitEvent, useId, useLayoutEffect, useRef } from "react";
import { say } from "../text/say";
import "./button.css";
import { Button } from "./Button";
import "./dialog.css";
import { Problem } from "./Problem";

interface Props {
  /** Says what is asked. */
  title: string;
  /** The button that does it, and whether it takes something away. */
  action: string;
  danger?: boolean;
  /** Why it could not be done. */
  problem: string;
  onAction: () => void;
  onClose: () => void;
  children: ReactNode;
}

/** A question before something is done, over the whole window. Escape and Cancel close it. */
export function Dialog({ title, action, danger = false, problem, onAction, onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const id = useId();

  useLayoutEffect(() => {
    const shown = dialog.current!;
    // Nothing behind it can be reached, and when it closes the keyboard is where it was.
    shown.showModal();
    return () => shown.close();
  }, []);

  return (
    <dialog
      ref={dialog}
      className="dialog"
      aria-labelledby={id}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <form
        onSubmit={(event: SubmitEvent) => {
          event.preventDefault();
          onAction();
        }}
      >
        <h2 id={id}>{title}</h2>
        {children}
        <Problem>{problem}</Problem>
        <div className="dialog-actions">
          <Button onClick={onClose}>{say("dialog.cancel")}</Button>
          {danger ? (
            <button type="submit" className="button button-danger">
              {action}
            </button>
          ) : (
            <Button primary type="submit">
              {action}
            </Button>
          )}
        </div>
      </form>
    </dialog>
  );
}
