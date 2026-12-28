import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { Pages, pagesWithButtons } from "./Pages";

/** The buttons as a player reads them, with the first page as 1. */
const read = (page: number, count: number) =>
  pagesWithButtons(page - 1, count)
    .map((each) => (each === undefined ? "…" : each + 1))
    .join(" ");

test("the first, the last and the pages beside the open one have a button", () => {
  expect(read(1, 442)).toBe("1 2 3 … 442");
  expect(read(3, 442)).toBe("1 2 3 4 … 442");
  expect(read(4, 442)).toBe("1 2 3 4 5 … 442");
  expect(read(5, 442)).toBe("1 … 4 5 6 … 442");
  expect(read(439, 442)).toBe("1 … 438 439 440 441 442");
  expect(read(442, 442)).toBe("1 … 440 441 442");
  for (const [count, all] of [[1, "1"], [2, "1 2"], [3, "1 2 3"], [4, "1 2 3 4"]] as const) {
    for (let page = 1; page <= count; page++) expect(read(page, count)).toBe(all);
  }
  expect(read(3, 5)).toBe("1 2 3 4 5");
});

test("the line says which entries are shown, and its buttons turn the page", () => {
  const onPage = vi.fn();
  const pages = (page: number, total: number) => <Pages page={page} size={10} total={total} onPage={onPage} />;
  const { rerender } = render(pages(0, 4415));
  const line = () => screen.getByRole("status").textContent;
  const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

  expect(line()).toBe("1 to 10 of 4,415");
  expect(screen.getByRole("button", { name: "Page 1" }).getAttribute("aria-current")).toBe("page");
  // There is no page before the first one, and the open one is there already.
  press("Previous");
  press("Page 1");
  expect(onPage).not.toHaveBeenCalled();
  press("Next");
  press("Page 3");
  press("Page 442");
  expect(onPage.mock.calls).toEqual([[1], [2], [441]]);

  rerender(pages(441, 4415));
  expect(line()).toBe("4,411 to 4,415 of 4,415");
  press("Next");
  expect(onPage).toHaveBeenCalledTimes(3);
  press("Previous");
  expect(onPage).toHaveBeenLastCalledWith(440);

  // A single page needs no buttons, and an empty list no line.
  rerender(pages(0, 7));
  expect(line()).toBe("1 to 7 of 7");
  expect(screen.queryByRole("navigation")).toBeNull();
  rerender(pages(0, 0));
  expect(line()).toBe("");
});
