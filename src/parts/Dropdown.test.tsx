import { act, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, test, vi } from "vitest";
import { Choice } from "./Choice";
import { entriesOf } from "./dropdown-in-tests";

const SORTS = { release: "Releases", snapshot: "Snapshots", old: "Old versions", all: "All versions", odd: "Odd ones" };

const button = () => screen.getByRole("combobox", { name: "Show" });
const list = () => screen.queryByRole("listbox");
/** Presses a key on the button. The answer says whether the browser goes on with it. */
const key = (name: string, more = {}) => fireEvent.keyDown(button(), { key: name, ...more });
/** The entry that a screen reader names, and the one that shows the ring. */
const at = () => document.getElementById(button().getAttribute("aria-activedescendant")!)?.textContent;
const marked = () => list()!.querySelector(".dropdown-marked")?.textContent;

function open(value: keyof typeof SORTS = "snapshot") {
  const onChange = vi.fn();
  const onKeyDown = vi.fn();
  function Sample() {
    const [shown, setShown] = useState(value);
    return (
      <div onKeyDown={onKeyDown}>
        <Choice
          name="Show"
          options={SORTS}
          value={shown}
          onChange={(to) => {
            onChange(to);
            setShown(to);
          }}
        />
        <button type="button">Elsewhere</button>
      </div>
    );
  }
  render(<Sample />);
  button().focus();
  return { onChange, onKeyDown };
}

test("a screen reader hears the name and the value apart, and what the list holds", () => {
  open();

  expect(button().textContent).toBe("Snapshots");
  expect(button().getAttribute("aria-haspopup")).toBe("listbox");
  expect(button().getAttribute("aria-expanded")).toBe("false");
  expect(button().hasAttribute("aria-activedescendant")).toBe(false);
  expect(list()).toBeNull();

  expect(entriesOf(button())).toEqual(Object.values(SORTS));
  expect(button().getAttribute("aria-expanded")).toBe("true");
  expect(button().getAttribute("aria-controls")).toBe(list()!.id);
  expect(screen.getByRole("listbox", { name: "Show" })).toBe(list());
  expect(screen.getAllByRole("option", { selected: true }).map((entry) => entry.textContent)).toEqual(["Snapshots"]);
  expect(at()).toBe("Snapshots");
});

test("a press opens and closes it, and a press on an entry chooses", () => {
  const { onChange } = open();

  fireEvent.click(button());
  // The ring is for the keyboard.
  expect(marked()).toBeUndefined();
  fireEvent.click(button());
  expect(list()).toBeNull();
  fireEvent.click(button());
  // The keyboard stays on the button.
  expect(fireEvent.mouseDown(screen.getByRole("option", { name: "All versions" }))).toBe(false);
  fireEvent.click(screen.getByRole("option", { name: "All versions" }));
  expect(list()).toBeNull();
  expect(button().textContent).toBe("All versions");
  // The same value again is no change.
  fireEvent.click(button());
  fireEvent.click(screen.getByRole("option", { name: "All versions" }));
  expect(onChange.mock.calls).toEqual([["all"]]);

  fireEvent.click(button());
  act(() => screen.getByRole("button", { name: "Elsewhere" }).focus());
  expect(list()).toBeNull();
  expect(onChange).toHaveBeenCalledTimes(1);
});

test.each(["Enter", " ", "ArrowDown", "ArrowUp"])("the key %j opens it at the chosen entry", (name) => {
  const { onChange } = open();

  expect(key(name)).toBe(false);
  expect([at(), marked()]).toEqual(["Snapshots", "Snapshots"]);
  expect(onChange).not.toHaveBeenCalled();
});

test("the keyboard goes from entry to entry, and Enter or Space chooses", () => {
  const { onChange } = open();
  const goesTo = (name: string) => {
    expect(key(name)).toBe(false);
    expect(marked()).toBe(at());
    return at();
  };

  key("Enter");
  expect(["ArrowDown", "End", "ArrowDown", "ArrowUp", "Home", "ArrowDown"].map(goesTo)).toEqual([
    "Old versions",
    "Odd ones",
    "Releases",
    "Odd ones",
    "Releases",
    "Snapshots",
  ]);
  // A letter goes to the next entry that begins with it, and around. One that fits none goes nowhere.
  expect(["o", "O", "o", "a"].map(goesTo)).toEqual(["Old versions", "Odd ones", "Old versions", "All versions"]);
  key("x");
  key("a", { ctrlKey: true });
  expect(at()).toBe("All versions");
  expect(onChange).not.toHaveBeenCalled();
  key("Enter");
  expect(list()).toBeNull();
  key(" ");
  key("Home");
  key(" ");
  expect(onChange.mock.calls).toEqual([["all"], ["release"]]);
  expect(document.activeElement).toBe(button());
});

test("Enter held down opens it and chooses nothing", () => {
  open();

  key("Enter");
  key("ArrowDown");
  expect(key("Enter", { repeat: true })).toBe(false);
  expect(at()).toBe("Old versions");
});

test("Escape and Tab close it without a change", () => {
  const { onChange, onKeyDown } = open();

  key("Enter");
  key("ArrowDown");
  onKeyDown.mockClear();
  expect(key("Escape")).toBe(false);
  expect(list()).toBeNull();
  // One press closes one thing.
  expect(onKeyDown).not.toHaveBeenCalled();
  expect(key("Escape")).toBe(true);
  expect(onKeyDown).toHaveBeenCalledTimes(1);

  key("Enter");
  key("ArrowDown");
  expect(key("Tab")).toBe(true);
  expect(list()).toBeNull();
  expect(button().textContent).toBe("Snapshots");
  expect(onChange).not.toHaveBeenCalled();
});

test("a value that cannot be chosen says why, and the list stays open for that", () => {
  const onChange = vi.fn();
  render(<Choice name="Show" options={SORTS} lines={{ release: "The usual ones", old: "There is none." }} greyed={["old"]} value="release" onChange={onChange} />);
  const old = () => screen.getByRole("option", { name: "Old versions There is none." });

  expect(entriesOf(button())[0]).toBe("Releases The usual ones");
  expect(old().getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(old());
  expect(list()).not.toBeNull();
  // The keyboard gets there as well, or a player who cannot see would never hear why.
  key("o");
  expect(at()).toBe("Old versions There is none.");
  key("Enter");
  expect(list()).not.toBeNull();
  expect(onChange).not.toHaveBeenCalled();

  key("Home");
  key("ArrowDown");
  key("Enter");
  expect(onChange).toHaveBeenCalledWith("snapshot");
});
