import { fireEvent } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { keepBrowserMenuAway } from "./contextMenu";

afterEach(() => document.body.replaceChildren());

/** Whether the browser may open its menu on this element. */
const opensOn = (element: Element) => fireEvent.contextMenu(element);

test("the menu of the browser opens only where text is typed", () => {
  document.body.innerHTML = "<p>Words</p><a href='#/'>Link</a><input /><textarea></textarea>";
  const stop = keepBrowserMenuAway();

  expect(opensOn(document.querySelector("p")!)).toBe(false);
  expect(opensOn(document.querySelector("a")!)).toBe(false);
  expect(opensOn(document.querySelector("input")!)).toBe(true);
  expect(opensOn(document.querySelector("textarea")!)).toBe(true);

  stop();
  expect(opensOn(document.querySelector("p")!)).toBe(true);
});
