import { type KeyboardEvent, useId, useLayoutEffect, useRef, useState } from "react";
import "./dropdown.css";
import { Icon } from "./Icon";

interface Props<Value extends string> {
  /** The ID of the element with its name. A screen reader hears the name and the value apart. */
  labelledBy: string;
  /** Each value and what the player reads for it. A map keeps its order also when a value is a number, as the ID of a preset can be. */
  options: Record<Value, string> | Map<Value, string>;
  /** What there is to know about a value, below its name in the list. */
  lines?: Partial<Record<Value, string>>;
  /** Those that cannot be chosen. Their line says why. */
  greyed?: Value[];
  value: Value;
  onChange: (value: Value) => void;
}

/** Where the keyboard goes from entry `at` of `count`. */
const MOVES: Record<string, (at: number, count: number) => number> = {
  ArrowDown: (at, count) => (at + 1) % count,
  ArrowUp: (at, count) => (at + count - 1) % count,
  Home: () => 0,
  End: (_, count) => count - 1,
};

/** A list of values of which one is chosen. The keyboard stays on the button also while the list is open. */
export function Dropdown<Value extends string>({ labelledBy, options, lines, greyed = [], value, onChange }: Props<Value>) {
  // The entry that Enter would choose, and whether it is marked: only for a player who uses the keyboard.
  const [open, setOpen] = useState<{ at: number; marked: boolean }>();
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const names = options instanceof Map ? options : new Map(Object.entries(options) as [Value, string][]);
  const values = [...names.keys()];
  const isOpen = open !== undefined;

  useLayoutEffect(() => {
    if (!isOpen) return;
    const shown = list.current!;
    // Over everything else in the window, and never cut off by what scrolls.
    shown.showPopover();
    return () => shown.hidePopover();
  }, [isOpen]);

  useLayoutEffect(() => {
    if (open) list.current!.children[open.at]?.scrollIntoView({ block: "nearest" });
  }, [open]);

  const show = (marked: boolean) => setOpen({ at: Math.max(0, values.indexOf(value)), marked });
  const close = () => setOpen(undefined);
  const choose = (chosen: Value | undefined) => {
    // The list stays, so that the player can read why.
    if (chosen !== undefined && greyed.includes(chosen)) return;
    close();
    if (chosen !== undefined && chosen !== value) onChange(chosen);
  };

  const onKey = (event: KeyboardEvent) => {
    const { key } = event;
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (key === "Enter" || key === " ") {
      // Here, so that the browser does not press the button as well.
      event.preventDefault();
      // Held down, it does not choose from the list that has just appeared.
      if (event.repeat) return;
      if (open) choose(values[open.at]);
      else show(true);
      return;
    }
    if (!open) {
      if (key !== "ArrowDown" && key !== "ArrowUp") return;
      event.preventDefault();
      show(true);
      return;
    }
    if (key === "Escape") {
      // One press closes one thing: a question around the list stays.
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    // The browser goes on to the next control.
    if (key === "Tab") return close();
    let at = MOVES[key]?.(open.at, values.length);
    if (at === undefined && key.length === 1) {
      const next = values.map((_, step) => (open.at + 1 + step) % values.length);
      at = next.find((at) => names.get(values[at]!)!.toLowerCase().startsWith(key.toLowerCase()));
    }
    if (at === undefined) return;
    event.preventDefault();
    setOpen({ at, marked: true });
  };

  return (
    <div className="dropdown">
      <button
        type="button"
        role="combobox"
        aria-labelledby={labelledBy}
        aria-haspopup="listbox"
        aria-expanded={isOpen}
        aria-controls={isOpen ? `${id}-list` : undefined}
        aria-activedescendant={open && `${id}-${open.at}`}
        onClick={() => (open ? close() : show(false))}
        onKeyDown={onKey}
        // A press elsewhere takes the keyboard there.
        onBlur={close}
      >
        <span>{names.get(value)}</span>
        <Icon size={14} strokeWidth={2.5}>
          <path d="m6 9 6 6 6-6" />
        </Icon>
      </button>
      {open && (
        <div
          ref={list}
          id={`${id}-list`}
          role="listbox"
          aria-labelledby={labelledBy}
          popover="manual"
          className="dropdown-list"
          // The keyboard stays on the button.
          onMouseDown={(event) => event.preventDefault()}
        >
          {values.map((each, at) => (
            <div
              key={each}
              id={`${id}-${at}`}
              role="option"
              aria-selected={each === value}
              aria-disabled={greyed.includes(each) || undefined}
              className={open.marked && at === open.at ? "dropdown-marked" : undefined}
              onClick={() => choose(each)}
            >
              <span>
                {names.get(each)}
                {lines?.[each] && (
                  <>
                    {" "}
                    <span className="dropdown-line">{lines[each]}</span>
                  </>
                )}
              </span>
              {each === value && (
                <Icon size={16} strokeWidth={3}>
                  <path d="m5 12 5 5 9-10" />
                </Icon>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
