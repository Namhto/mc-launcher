import { fireEvent, screen } from "@testing-library/react";

/** Opens a dropdown and gives the names of its entries. */
export function entriesOf(dropdown: HTMLElement) {
  if (dropdown.getAttribute("aria-expanded") === "false") fireEvent.click(dropdown);
  return screen.getAllByRole("option").map((entry) => entry.textContent);
}

/** Chooses the entry with this name. */
export function choose(dropdown: HTMLElement, name: string) {
  entriesOf(dropdown);
  fireEvent.click(screen.getByRole("option", { name }));
}
