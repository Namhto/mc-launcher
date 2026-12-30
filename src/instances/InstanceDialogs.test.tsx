import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, renderHook, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, Task } from "../core/bindings";
import { DeleteDialog, DuplicateDialog } from "./InstanceDialogs";
import { useOpensTheCopy } from "./lastCopy";

const survival = { id: "survival", name: "Survival", worlds: 2 };

let asked: unknown[];
let heard: string[];
let refusal: CoreError | undefined;
/** Lets the core answer, when it takes its time. */
let answers: Promise<void> | undefined;

beforeEach(() => {
  asked = [];
  heard = [];
  refusal = undefined;
  answers = undefined;
  mockIPC(async (command, args) => {
    asked.push([command, args]);
    if (answers) await answers;
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
    if (refusal) throw refusal;
    return command === "duplicate_instance" ? 7 : null;
  });
});

const events = { onClose: () => heard.push("close"), onDone: () => heard.push("done") };
const press = (name: string) =>
  act(async () => {
    fireEvent.click(screen.getByRole("button", { name }));
    await Promise.resolve();
  });
const field = (name: RegExp) => screen.getByRole<HTMLInputElement>("textbox", { name });

test("a copy has a name of its own and takes the worlds along", async () => {
  render(<DuplicateDialog instance={survival} {...events} />);

  const dialog = screen.getByRole("dialog", { name: "Duplicate Survival" });
  expect(document.activeElement).toBe(field(/^Name of the copy/));
  expect(field(/^Name of the copy/).value).toBe("Survival copy");
  within(dialog).getByText("Copy its 2 worlds too");
  await press("Duplicate");

  expect(asked).toEqual([
    ["duplicate_instance", { instance: "survival", wanted: { name: "Survival copy", worlds: true } }],
  ]);
  expect(heard).toEqual(["done"]);
});

test("the copy that was asked for is the one that opens", async () => {
  render(<DuplicateDialog instance={survival} {...events} />);
  await press("Duplicate");
  const made = { id: 7, state: { type: "finished" }, made: "copy" } as Task;
  renderHook(() => useOpensTheCopy([{ ...made, id: 6, made: "other" }, made]));
  expect(window.location.hash).toBe("#/instance/copy");
  window.history.replaceState(null, "", "/");
});

test("the worlds can stay out, and without worlds nobody is asked", async () => {
  const { unmount } = render(<DuplicateDialog instance={survival} {...events} />);
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.change(field(/^Name of the copy/), { target: { value: "Test" } });
  await press("Duplicate");
  expect(asked).toEqual([["duplicate_instance", { instance: "survival", wanted: { name: "Test", worlds: false } }]]);
  unmount();

  render(<DuplicateDialog instance={{ ...survival, worlds: 0 }} {...events} />);
  expect(screen.queryByRole("checkbox")).toBeNull();
});

test("what the core refuses is said in the question, which stays", async () => {
  refusal = { code: "invalidInput", message: "This is not the name of the instance." };
  render(<DeleteDialog instance={survival} {...events} />);
  screen.getByRole("dialog", { name: "Delete Survival?" });
  const type = field(/^There are 2 worlds in it\./);
  expect(document.activeElement).toBe(type);

  await press("Delete");
  expect(screen.getByRole("alert").textContent).toBe("This is not the name of the instance.");
  expect(screen.getByRole("button", { name: "Cancel" }).getAttribute("aria-disabled")).toBe("false");
  expect(heard).toEqual([]);

  refusal = undefined;
  fireEvent.change(type, { target: { value: "Survival" } });
  await press("Delete");
  expect(asked).toEqual(["", "Survival"].map((typed) => ["delete_instance", { instance: "survival", typed }]));
  expect(heard).toEqual(["done"]);
});

test("an instance without worlds is deleted without typing, and only once", async () => {
  render(<DeleteDialog instance={{ ...survival, worlds: 0 }} {...events} />);
  expect(screen.queryByRole("textbox")).toBeNull();

  const button = screen.getByRole("button", { name: "Delete" });
  await act(async () => {
    fireEvent.click(button);
    fireEvent.click(button);
    await Promise.resolve();
  });
  expect(asked).toHaveLength(1);
});

test("the name that is suggested is never too long", () => {
  render(<DuplicateDialog instance={{ ...survival, name: `${"é".repeat(54)} and more` }} {...events} />);
  expect(field(/^Name of the copy/).value).toBe(`${"é".repeat(54)} copy`);
});

test("the question cannot be left while the core works, and an answer after it is gone moves nobody", async () => {
  let answer = () => {};
  answers = new Promise((done) => (answer = done));
  const { unmount } = render(<DeleteDialog instance={{ ...survival, worlds: 0 }} {...events} />);
  const dialog = screen.getByRole("dialog");
  const button = (name: string) => screen.getByRole("button", { name });
  expect(screen.getByRole("status").textContent).toBe("");

  await press("Delete");
  expect(screen.getByRole("status").textContent).toBe("It is on its way to the recycle bin. This can take a moment.");
  expect(button("Cancel").getAttribute("aria-disabled")).toBe("true");
  expect(button("Delete").getAttribute("aria-disabled")).toBe("true");
  await press("Cancel");
  dialog.dispatchEvent(new Event("cancel", { cancelable: true }));
  // A second Escape would close it without asking.
  expect(fireEvent.keyDown(dialog, { key: "Escape" })).toBe(false);
  expect(heard).toEqual([]);

  unmount();
  await act(async () => {
    answer();
    await new Promise((done) => setTimeout(done));
  });
  expect(heard).toEqual([]);
});

test("Cancel and Escape close the question and do nothing", async () => {
  render(<DeleteDialog instance={survival} {...events} />);

  await press("Cancel");
  // What a browser makes of Escape.
  const escape = new Event("cancel", { cancelable: true });
  screen.getByRole("dialog").dispatchEvent(escape);

  expect(escape.defaultPrevented).toBe(true);
  expect(heard).toEqual(["close", "close"]);
  expect(asked).toEqual([]);
});
