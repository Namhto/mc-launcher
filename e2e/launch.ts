import type { Page } from "playwright-core";
import type { Launch } from "../src/core/bindings";

/** The last launch of an instance, as the core gives it to a screen. */
export const launchOf = (page: Page, instance: string) =>
  page.evaluate(async (instance) => {
    const core = window as unknown as { __TAURI_INTERNALS__: { invoke(command: string, args: unknown): Promise<Launch | null> } };
    return core.__TAURI_INTERNALS__.invoke("launch_of", { instance });
  }, instance);

/** Its steps, such as "Java 8 is ready (done)". The screen shows them until the game runs. */
export const stepsOf = async (page: Page, instance: string) =>
  ((await launchOf(page, instance))?.steps ?? []).map(({ text, state }) => `${text} (${state.type})`);
