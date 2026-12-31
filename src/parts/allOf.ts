import { say } from "../text/say";

/** "Fabric, Iris and Sodium", for a few names that a sentence is about. */
export const allOf = (names: string[]) =>
  names.length < 2 ? names.join() : say("needs-iris.and", { names: names.slice(0, -1).join(", "), last: names.at(-1)! });
