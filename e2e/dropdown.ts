import type { Locator } from "playwright-core";

/** Opens a dropdown as a player does, and chooses the entry with this name. A pattern finds one that has a line below its name. */
export async function choose(dropdown: Locator, name: string | RegExp) {
  await dropdown.click();
  await dropdown.page().getByRole("option", { name, exact: true }).click();
}
