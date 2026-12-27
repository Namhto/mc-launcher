import { useEffect, useRef, useState } from "react";

/** How the core gives a set of settings, and how one of them is changed. */
interface Kept<Of, State, Change> {
  /** What holds, when there is something, and what is wrong with it. */
  read: (of: Of) => Promise<{ state?: State; problem?: string }>;
  /** Saves one change. The answer says why it was refused, or nothing. */
  save: (of: Of, change: Change) => Promise<string>;
  /** The state as it will be. */
  changed: (state: State, change: Change) => State;
}

/**
 * Makes the hook of a screen whose changes apply at once. A change is seen at once. When it cannot be
 * saved, the old value is back and `problem` says why.
 */
export function makeKept<Of, State, Change>({ read, save, changed }: Kept<Of, State, Change>) {
  /** The change that is being saved, and those before it. They are saved one after the other. */
  let saving: Promise<unknown> = Promise.resolve();
  let changes = 0;
  /** Why the last change that was refused was. The changes that wait after it do not hide it. */
  let refusal = "";

  /** `again` is a number that is another one when what holds may have changed from outside. */
  return function useKept(of: Of, again = 0) {
    const [state, setState] = useState<State>();
    const [problem, setProblem] = useState("");
    /** Shows what holds. */
    const show = useRef(async () => {});

    useEffect(() => {
      let active = true;
      show.current = async () => {
        const number = changes;
        const now = await read(of);
        // While a later change waits, the screen is ahead of the core.
        if (!active || number !== changes) return;
        setState(now.state);
        setProblem(refusal || (now.problem ?? ""));
        refusal = "";
      };
      // The screen may have been left and opened again while a change is still being saved.
      void saving.catch(() => undefined).then(() => show.current());
      return () => {
        active = false;
      };
    }, [of, again]);

    const change = (change: Change) => {
      setState((now) => now && changed(now, change));
      const number = ++changes;
      const next = async () => {
        refusal = (await save(of, change)) || refusal;
        if (number === changes) await show.current();
      };
      // After one that broke, the next one is still saved.
      saving = saving.catch(() => undefined).then(next);
    };

    return { state, problem, change };
  };
}
