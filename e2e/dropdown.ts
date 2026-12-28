import type { Locator } from "playwright-core";

/** Opens a dropdown as a player does, and chooses the entry with this name. */
export async function choose(dropdown: Locator, name: string) {
  await dropdown.click();
  await dropdown.page().getByRole("option", { name, exact: true }).click();
}
