import { say } from "../text/say";

/** How many names stand in a sentence. A list beside it has all of them. */
const NAMES = 3;

/** "Sodium, Iris, Jade and 4 more" */
export const someOf = (names: string[]) =>
  names.length <= NAMES + 1
    ? names.join(", ")
    : say("instance-mods.and-more", { names: names.slice(0, NAMES).join(", "), count: names.length - NAMES });
