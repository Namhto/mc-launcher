import { type KeyboardEvent, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { say } from "../text/say";
import "./button.css";
import { Icon } from "./Icon";
import "./moreMenu.css";

/** An entry that does something. */
export interface MenuAction {
  name: string;
  onChoose: () => void;
}

/** An entry that shows or hides the extra columns of a list, such as "Show versions and sources". */
export interface DetailsSwitch {
  name: string;
  /** Whether the columns are shown. */
  on: boolean;
  onChange: (on: boolean) => void;
}

interface Props {
  /** The entries. A line stands between one group and the next. */
  groups: (MenuAction | DetailsSwitch)[][];
  /** What deletes or removes something. It comes last, after a line, in the colour of danger. */
  danger?: MenuAction[];
  /** The name of the list row that the menu is for. The button is then the "⋯" of that row. */
  of?: string;
  /** The name of the list that the menu is for, when the screen has another menu. A screen reader reads it. */
  list?: string;
  /** Whether the button stands at the end of a row of tabs, and looks like one of them. */
  tab?: boolean;
  /** The name of the entry whose screen is open. The button names it, and looks like the current tab. */
  open?: string;
}

/** Where the keyboard goes from entry `at` of `count`, or from the button, for which `at` is -1. */
const MOVES: Record<string, (at: number, count: number) => number> = {
  ArrowDown: (at, count) => (at + 1) % count,
  ArrowUp: (at, count) => (at <= 0 ? count : at) - 1,
  Home: () => 0,
  End: (_, count) => count - 1,
};

/** The menu for the less common actions of a screen, a tab or a row of a list. */
export function MoreMenu({ groups, danger = [], of, list, tab = false, open: shownScreen }: Props) {
  // Which entry gets the keyboard as the menu opens. Without one the menu is closed.
  const [open, setOpen] = useState<"first" | "last">();
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const id = useId();

  const entries = () => [...(menu.current?.querySelectorAll("button") ?? [])];

  useLayoutEffect(() => {
    const shown = menu.current;
    if (!open || !shown) return;
    // Over everything else in the window, and never cut off by a list that scrolls.
    shown.showPopover();
    entries().at(open === "first" ? 0 : -1)?.focus();
    return () => shown.hidePopover();
  }, [open]);

  // A press elsewhere closes the menu, and so does the keyboard when it goes elsewhere. That way
  // two menus are never open at once.
  useEffect(() => {
    if (!open) return;
    const onLeave = (event: Event) => {
      const where = event.target as Node;
      if (!menu.current?.contains(where) && !button.current?.contains(where)) setOpen(undefined);
    };
    document.addEventListener("pointerdown", onLeave);
    document.addEventListener("focusin", onLeave);
    return () => {
      document.removeEventListener("pointerdown", onLeave);
      document.removeEventListener("focusin", onLeave);
    };
  }, [open]);

  const close = () => {
    button.current?.focus();
    setOpen(undefined);
  };

  const onKey = (event: KeyboardEvent) => {
    // Enter held down on the button does not press the entry that has just appeared.
    if (event.key === "Enter" && event.repeat) event.preventDefault();
    if (!open) {
      if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
      event.preventDefault();
      setOpen(event.key === "ArrowDown" ? "first" : "last");
      return;
    }
    if (event.key === "Escape") {
      // One press closes one thing: what lies open around the menu stays.
      event.stopPropagation();
      close();
    }
    // The browser goes on from the button, to what comes after or before it.
    if (event.key === "Tab") close();
    const move = MOVES[event.key];
    if (!move) return;
    event.preventDefault();
    const all = entries();
    all[move(all.indexOf(document.activeElement as HTMLButtonElement), all.length)]?.focus();
  };

  const filled = [...groups, danger].filter((group) => group.length > 0);

  if (filled.length === 0) {
    // Else the menu would be half open when entries come back.
    if (open) setOpen(undefined);
    return null;
  }

  return (
    <div className="more-menu" onKeyDown={onKey}>
      <button
        ref={button}
        id={id}
        type="button"
        className={of !== undefined ? "more-menu-dots" : tab ? "more-menu-tab" : "button"}
        aria-label={(of ?? list) === undefined ? undefined : say("more-menu.of", { name: (of ?? list)! })}
        aria-current={shownScreen === undefined ? undefined : "page"}
        aria-haspopup="menu"
        aria-expanded={open !== undefined}
        aria-controls={open && `${id}-menu`}
        onClick={() => setOpen(open ? undefined : "first")}
      >
        {of === undefined ? (
          <>
            {shownScreen === undefined ? say("more-menu.title") : say("more-menu.open", { name: shownScreen })}
            <Icon size={14} strokeWidth={2.5}>
              <path d="m6 9 6 6 6-6" />
            </Icon>
          </>
        ) : (
          <Icon size={18} strokeWidth={4}>
            <path d="M5 12h.01M12 12h.01M19 12h.01" />
          </Icon>
        )}
      </button>
      {open && (
        <div ref={menu} id={`${id}-menu`} role="menu" aria-labelledby={id} popover="manual" className="more-menu-list">
          {filled.map((group, at) => (
            <div key={at} role="group" className={group === danger ? "more-menu-danger" : undefined}>
              {group.map((entry) => {
                const isSwitch = "on" in entry;
                return (
                  <button
                    key={entry.name}
                    type="button"
                    role={isSwitch ? "menuitemcheckbox" : "menuitem"}
                    aria-checked={isSwitch ? entry.on : undefined}
                    tabIndex={-1}
                    onClick={() => {
                      // First, so that the entry may give the keyboard to what it opens.
                      close();
                      if (isSwitch) entry.onChange(!entry.on);
                      else entry.onChoose();
                    }}
                  >
                    {entry.name}
                    {isSwitch && entry.on && (
                      <Icon size={16} strokeWidth={3}>
                        <path d="m5 12 5 5 9-10" />
                      </Icon>
                    )}
                  </button>
                );
              })}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
