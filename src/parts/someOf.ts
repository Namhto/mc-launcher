import { say } from "../text/say";

/** How many names stand in a sentence. A list beside it has all of them. */
export const SHOWN_NAMES = 3;

/** "Sodium, Iris, Jade and 4 more" */
export const someOf = (names: string[]) =>
  names.length <= SHOWN_NAMES + 1
    ? names.join(", ")
    : say("instance-mods.and-more", { names: names.slice(0, SHOWN_NAMES).join(", "), count: names.length - SHOWN_NAMES });
