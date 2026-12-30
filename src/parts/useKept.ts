import { useEffect, useRef, useState } from "react";

/** How the core gives a set of settings, and how one of them is changed. */
interface Kept<Of, State, Change> {
  /** What holds, when there is something, and what is wrong with it. */
  read: (of: Of) => Promise<{ state?: State; problem?: string }>;
  /** Saves one change. The answer says why it was refused, or nothing. */
  save: (of: Of, change: Change) => Promise<string>;
  /** The state as it will be. */
  changed: (state: State, change: Change) => State;
  /**
   * Whether several screens show this state. A press on a link takes the keyboard from a field, whose text is refused
   * while the button is still down. The next screen says again then what nobody had time to read.
   */
  isOnManyScreens?: boolean;
}

/** How long a message has to be on the screen, in milliseconds, before the player can have read it. */
const TIME_TO_READ = 2000;

/**
 * Makes the hook of a screen whose changes apply at once. A change is seen at once. When it cannot be
 * saved, the old value is back and `problem` says why, until the next change is saved. `whenSaved` is done
 * when no change waits any more.
 */
export function makeKept<Of, State, Change>({ read, save, changed, isOnManyScreens = false }: Kept<Of, State, Change>) {
  /** The change that is being saved, and those before it. They are saved one after the other. */
  let saving: Promise<unknown> = Promise.resolve();
  let changes = 0;
  /**
   * The last change that was refused, until a screen has shown why. The changes that wait after it do not
   * hide it.
   */
  let refusal: { of: Of; why: string; saidAt?: number } | undefined;
  const whenSaved = () => saving.catch(() => undefined);

  /** The refusal that waits to be shown for this one. */
  const refusalOf = (of: Of) => {
    // One that was seen already is for the screen that opens right after, and for none later.
    if (refusal?.saidAt !== undefined && Date.now() - refusal.saidAt >= TIME_TO_READ) refusal = undefined;
    return refusal?.of === of ? refusal : undefined;
  };

  /** `again` is another value when what holds may have changed from outside. */
  function useKept(of: Of, again: string | number = 0) {
    const [state, setState] = useState<State>();
    /** What is wrong with what holds. */
    const [problem, setProblem] = useState("");
    const [refused, setRefused] = useState("");
    /** Shows what holds. */
    const show = useRef(async () => {});
    /** The refusal that was shown last. */
    const said = useRef<typeof refusal>(undefined);

    useEffect(() => {
      let active = true;
      show.current = async () => {
        const number = changes;
        const now = await read(of);
        // While a later change waits, the screen is ahead of the core.
        if (!active || number !== changes) return;
        setState(now.state);
        setProblem(now.problem ?? "");
        // A look from outside, as when the player comes back to the window, does not end the news.
        const news = refusalOf(of);
        if (!news) return;
        setRefused(news.why);
        said.current = { ...news, saidAt: Date.now() };
        refusal = undefined;
      };
      // The screen may have been left and opened again while a change is still being saved.
      void whenSaved().then(() => show.current());
      return () => {
        active = false;
      };
    }, [of, again]);

    /** A later change was saved, so what was said before it is no longer true. */
    const isOver = () => {
      if (refusal?.saidAt !== undefined) refusal = undefined;
      if (refusalOf(of)) return;
      setRefused("");
      said.current = undefined;
    };

    useEffect(
      () => () => {
        if (isOnManyScreens) refusal ??= said.current;
      },
      [],
    );

    const change = (change: Change) => {
      // `false` is a state as well.
      setState((now) => (now === undefined ? now : changed(now, change)));
      const number = ++changes;
      const next = async () => {
        const why = await save(of, change);
        if (why) refusal = { of, why };
        else isOver();
        if (number === changes) await show.current();
      };
      // After one that broke, the next one is still saved.
      saving = whenSaved().then(next);
    };

    /**
     * Saves a change for the part of the screen that asks for it, which says itself how that went: the change
     * is seen when it is saved, and the answer says why it was refused, or nothing. When that part is gone by then
     * (`isThere`), the screen says it, now or when it is opened again.
     */
    const ask = async (change: Change, isThere: () => boolean) => {
      let why = "";
      const number = ++changes;
      saving = whenSaved().then(async () => {
        why = await save(of, change);
        if (why && !isThere()) refusal = { of, why };
        else if (!why) isOver();
        if (number === changes) await show.current();
      });
      await saving;
      return why;
    };

    return { state, problem: refused || problem, refused, change, ask };
  }

  return { useKept, whenSaved };
}
