import { fireEvent, render, screen } from "@testing-library/react";
import { type ComponentProps, useState } from "react";
import { expect, test, vi } from "vitest";
import { MoreMenu } from "./MoreMenu";

const nothing = () => undefined;
const action = (name: string, onChoose: () => void = nothing) => ({ name, onChoose });
const some = [[action("Duplicate"), action("Open folder")]];

const button = (name = "More") => screen.getByRole("button", { name });
const menu = () => screen.queryByRole("menu");
const names = () => [...menu()!.querySelectorAll("button")].map((entry) => entry.textContent);
const held = () => document.activeElement?.textContent;
/** Presses a key where the keyboard is. The answer says whether the browser goes on with it. */
const key = (name: string, more = {}) => fireEvent.keyDown(document.activeElement!, { key: name, ...more });

/** The menu of a list, whose columns it shows and hides, beside that list. */
function List({ groups = some, ...rest }: Partial<ComponentProps<typeof MoreMenu>>) {
  const [on, setOn] = useState(false);
  const versions = { name: "Show versions", on, onChange: setOn };
  return (
    <>
      <MoreMenu groups={[...groups, [versions]]} {...rest} />
      <p>{on ? "Sodium 0.6.13" : "Sodium"}</p>
      <button type="button">Elsewhere</button>
    </>
  );
}

test("the button says whether its menu is open", () => {
  render(<List />);
  expect(button().getAttribute("aria-haspopup")).toBe("menu");
  expect(button().getAttribute("aria-expanded")).toBe("false");
  expect(menu()).toBeNull();

  fireEvent.click(button());
  expect(button().getAttribute("aria-expanded")).toBe("true");
  expect(button().getAttribute("aria-controls")).toBe(menu()!.id);
  expect(screen.getByRole("menu", { name: "More" })).toBe(menu());

  // As a mouse does it: the press must not close the menu for the click to open it again.
  fireEvent.pointerDown(button());
  fireEvent.click(button());
  expect(button().getAttribute("aria-expanded")).toBe("false");
  expect(menu()).toBeNull();
});

test("the menu of a list row is named after the row", () => {
  render(<List of="Sodium" />);

  fireEvent.click(button("More for Sodium"));

  expect(screen.getByRole("menu", { name: "More for Sodium" })).toBe(menu());
});

test("what deletes comes last, after a line, and a group with nothing in it has no line", () => {
  render(<MoreMenu danger={[action("Delete")]} groups={[[action("History")], [], [action("Duplicate")]]} />);

  fireEvent.click(button());

  expect(names()).toEqual(["History", "Duplicate", "Delete"]);
  const groups = [...menu()!.children];
  expect(groups.map((group) => [group.className, group.textContent])).toEqual([
    ["", "History"],
    ["", "Duplicate"],
    ["more-menu-danger", "Delete"],
  ]);
});

test("an entry closes the menu, gives the keyboard back to the button and does its work", () => {
  const where: (string | null | undefined)[] = [];
  const onChoose = vi.fn(() => where.push(held()));
  render(<MoreMenu groups={[[action("Duplicate", onChoose)]]} />);

  fireEvent.click(button());
  fireEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));

  expect(onChoose).toHaveBeenCalledTimes(1);
  expect(where).toEqual(["More"]);
  expect(menu()).toBeNull();
});

test("a details switch shows and hides the columns, and says which it is", () => {
  render(<List />);
  const versions = () => screen.getByRole("menuitemcheckbox", { name: "Show versions" });

  fireEvent.click(button());
  expect(versions().getAttribute("aria-checked")).toBe("false");
  expect(versions().querySelector("svg")).toBeNull();
  fireEvent.click(versions());
  expect(screen.getByText("Sodium 0.6.13")).toBeTruthy();

  fireEvent.click(button());
  expect(versions().getAttribute("aria-checked")).toBe("true");
  expect(versions().querySelector("svg")).not.toBeNull();
  fireEvent.click(versions());
  expect(screen.getByText("Sodium")).toBeTruthy();
});

test("the arrows, Home and End go through the entries", () => {
  render(<List />);
  button().focus();

  expect(key("ArrowDown")).toBe(false);
  expect(held()).toBe("Duplicate");
  key("ArrowDown");
  expect(held()).toBe("Open folder");
  key("End");
  expect(held()).toBe("Show versions");
  key("ArrowDown");
  expect(held()).toBe("Duplicate");
  key("ArrowUp");
  expect(held()).toBe("Show versions");
  // The page behind does not scroll meanwhile.
  expect(key("Home")).toBe(false);
  expect(held()).toBe("Duplicate");
});

test("the arrow up opens the menu at its end", () => {
  render(<List />);
  button().focus();

  key("ArrowUp");

  expect(held()).toBe("Show versions");
});

test("from the button of an open menu the arrows go to its ends", () => {
  render(<List />);
  fireEvent.click(button());

  button().focus();
  key("ArrowUp");
  expect(held()).toBe("Show versions");
  button().focus();
  key("ArrowDown");
  expect(held()).toBe("Duplicate");
});

test("the button looks as its place asks, and is not there when the menu is empty", () => {
  render(
    <>
      <MoreMenu groups={some} />
      <MoreMenu groups={some} tab />
      <MoreMenu groups={some} of="Sodium" />
      <MoreMenu groups={[[], []]} danger={[]} />
    </>,
  );

  expect(screen.getAllByRole("button").map((each) => each.className)).toEqual([
    "button",
    "more-menu-tab",
    "more-menu-dots",
  ]);
});

test("a menu that lost its entries while it was open is closed when they come back", () => {
  const { rerender } = render(<MoreMenu groups={some} />);
  fireEvent.click(button());

  rerender(<MoreMenu groups={[]} />);
  rerender(<MoreMenu groups={some} />);

  expect(button().getAttribute("aria-expanded")).toBe("false");
  expect(menu()).toBeNull();
});

test("Escape closes the menu and nothing around it", () => {
  const around = vi.fn();
  document.addEventListener("keydown", around);
  render(<List />);
  fireEvent.click(button());

  key("Escape");
  expect(menu()).toBeNull();
  expect(document.activeElement).toBe(button());
  expect(around).not.toHaveBeenCalled();

  key("Escape");
  expect(around).toHaveBeenCalledTimes(1);
  document.removeEventListener("keydown", around);
});

test("Tab closes the menu and goes on from the button", () => {
  render(<List />);
  fireEvent.click(button());

  expect(key("Tab")).toBe(true);

  expect(menu()).toBeNull();
  expect(document.activeElement).toBe(button());
});

test("Enter that is held down does not press the entry that has just appeared", () => {
  render(<List />);
  fireEvent.click(button());

  expect(key("Enter", { repeat: true })).toBe(false);
  expect(key("Enter")).toBe(true);
});

test("a press or the keyboard elsewhere closes the menu, and a press inside does not", () => {
  render(<List />);

  fireEvent.click(button());
  fireEvent.pointerDown(screen.getByRole("menuitem", { name: "Duplicate" }));
  expect(menu()).not.toBeNull();
  fireEvent.pointerDown(document.body);
  expect(menu()).toBeNull();

  fireEvent.click(button());
  fireEvent.focusIn(button("Elsewhere"));
  expect(menu()).toBeNull();
});

test("only one menu is open at a time", () => {
  render(
    <>
      <MoreMenu of="Sodium" groups={some} />
      <MoreMenu of="Iris" groups={some} />
    </>,
  );

  fireEvent.click(button("More for Sodium"));
  fireEvent.click(button("More for Iris"));

  expect(screen.getAllByRole("menu")).toEqual([screen.getByRole("menu", { name: "More for Iris" })]);
});
