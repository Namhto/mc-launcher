import type { Icon, IconOf } from "../core/bindings";
import { forgetIcons } from "./icons";

/** Answers as a core that has this for each project and each file, and nothing for the others. */
export function iconsInTests(has: Record<string, Partial<Icon>> = {}) {
  forgetIcons();
  const asked: IconOf[] = [];
  const answer = (args: unknown) =>
    (args as { of: IconOf[] }).of.map((of): Icon => {
      asked.push(of);
      return { picture: null, isFresh: true, ...has[of.type === "project" ? of.data : of.type === "world" ? of.data.folder : of.data.file] };
    });
  return { asked, answer };
}
