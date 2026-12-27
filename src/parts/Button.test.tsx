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
