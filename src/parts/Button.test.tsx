import { createEvent, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { Button } from "./Button";

test("a key that is held down does not press what has just appeared under it", () => {
  const onKeyDown = vi.fn();
  render(<Button onKeyDown={onKeyDown}>Play</Button>);
  const button = screen.getByRole("button");
  /** Whether the browser goes on, and presses the button. */
  const presses = (more: object) => {
    const event = createEvent.keyDown(button, { key: "Enter", ...more });
    fireEvent(button, event);
    return !event.defaultPrevented;
  };

  expect(presses({})).toBe(true);
  expect(presses({ repeat: true })).toBe(false);
  // The arrows go on in a list.
  expect(presses({ repeat: true, key: "ArrowDown" })).toBe(true);
  expect(onKeyDown).toHaveBeenCalledTimes(3);
});

test("the second click of a double click does not press what has just appeared under it", () => {
  const cancel = vi.fn();
  const start = vi.fn();
  const { rerender } = render(<Button key="cancel" onClick={cancel}>Cancel</Button>);
  fireEvent.click(screen.getByRole("button"), { detail: 1 });
  rerender(<Button key="start" onClick={start}>Start</Button>);
  fireEvent.click(screen.getByRole("button"), { detail: 2 });
  expect([cancel.mock.calls.length, start.mock.calls.length]).toEqual([1, 0]);

  // Two quick clicks on the same button are two, and the keyboard has no number.
  fireEvent.click(screen.getByRole("button"), { detail: 1 });
  fireEvent.click(screen.getByRole("button"), { detail: 2 });
  fireEvent.click(screen.getByRole("button"));
  expect(start).toHaveBeenCalledTimes(3);
});
