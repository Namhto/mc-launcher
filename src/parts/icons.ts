import { useEffect, useSyncExternalStore } from "react";
import { commands, type IconOf } from "../core/bindings";

/** How many are fetched at once, so that the first ones do not wait for the last. */
const GROUP = 10;

/** What has been found so far, by the key of what it belongs to. A list that is opened again has its icons at once. */
let pictures = new Map<string, string | null>();
/** What is asked for next, and what is on its way, from the first question until the picture is there or does not come. */
let wanted = new Map<string, IconOf>();
let asked = new Set<string>();
const listeners = new Set<() => void>();

/** The tests begin without any. */
export function forgetIcons() {
  pictures = new Map();
  wanted = new Map();
  asked = new Set();
}

function tell(found: [key: string, picture: string | null][]) {
  for (const [key, picture] of found) pictures.set(key, picture);
  for (const listener of listeners) listener();
}

/** Asks for all that the parts of a screen have wanted since the last time: first what the launcher has, then the rest. */
async function ask() {
  const all = [...wanted];
  wanted = new Map();
  const answer = await commands.icons(all.map(([, of]) => of));
  const over = (keys: string[]) => keys.forEach((key) => asked.delete(key));
  if (answer.status === "error") return over(all.map(([key]) => key));
  tell(all.map(([key], at) => [key, answer.data[at]?.picture ?? null]));
  const missing = all.flatMap(([key, of], at) => (answer.data[at]?.isFresh || of.type !== "project" ? [] : [{ key, project: of.data }]));
  const fetched = new Set(missing.map(({ key }) => key));
  over(all.map(([key]) => key).filter((key) => !fetched.has(key)));
  for (let at = 0; at < missing.length; at += GROUP) {
    const group = missing.slice(at, at + GROUP);
    void commands.fetchIcons(group.map(({ project }) => project)).then((answer) => {
      over(group.map(({ key }) => key));
      // What was there before stays.
      if (answer.status === "ok") tell(group.map(({ key }, at) => [key, answer.data[at] ?? null]));
    });
  }
}

/** What an icon belongs to. A mod is known by its content, so it stays the same while its name changes. A resource pack can
    be too large for that, so it has a stamp in place of it, and so has a world. */
export type IconFor = { project: string } | { instance: string; file: string; sha512: string } | { instance: string; pack: string; stamp: string } | { instance: string; world: string; stamp: string };

function keyOf(one: IconFor): string {
  if ("project" in one) return `project:${one.project}`;
  if ("world" in one) return `world:${one.instance}/${one.world}/${one.stamp}`;
  return "pack" in one ? `pack:${one.instance}/${one.pack}/${one.stamp}` : `file:${one.sha512}`;
}

function questionOf(one: IconFor): IconOf {
  if ("project" in one) return { type: "project", data: one.project };
  const { instance } = one;
  if ("world" in one) return { type: "world", data: { instance, folder: one.world } };
  return "pack" in one ? { type: "pack", data: { instance, file: one.pack } } : { type: "file", data: { instance, file: one.file } };
}

const listen = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

/** The icon of a mod or a pack, or the picture of a world, as an address to draw, or nothing while there is none. Without `one` there never is. */
export function useIcon(one: IconFor | undefined): string | undefined {
  const key = one && keyOf(one);
  const picture = useSyncExternalStore(listen, () => (key === undefined ? undefined : pictures.get(key)));
  const question = one && JSON.stringify(questionOf(one));
  useEffect(() => {
    // One that could not be found is looked for again when a list is opened again. The core knows which have none.
    if (key === undefined || question === undefined || pictures.get(key) || asked.has(key)) return;
    asked.add(key);
    if (wanted.size === 0) queueMicrotask(() => void ask());
    wanted.set(key, JSON.parse(question) as IconOf);
  }, [key, question]);
  return picture ?? undefined;
}
