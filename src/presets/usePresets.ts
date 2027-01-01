import { useCallback, useEffect, useState } from "react";
import { commands, type EntrySeen, type PresetChange, type PresetSeen, type PresetsSeen } from "../core/bindings";
import { makeKept } from "../parts/useKept";
import { say } from "../text/say";

/** A change to one of the presets. */
interface Edit {
  preset: string;
  /** What the preset is called now. Another one may be on the screen by the time it is refused. */
  name: string;
  change: PresetChange;
}

const isIt = (project: string, kind: EntrySeen["kind"]) => (entry: EntrySeen) => entry.project === project && entry.kind === kind;

/** The entries once this one has changed places with the one of its kind above it or below it. */
export function moved(entries: EntrySeen[], { project, kind, isUp }: Extract<PresetChange, { type: "move" }>["data"]): EntrySeen[] {
  const own = entries.filter((entry) => entry.kind === kind);
  const at = own.findIndex(isIt(project, kind));
  const one = own[at];
  const other = own[at + (isUp ? -1 : 1)];
  if (!one || !other) return entries;
  return entries.map((entry) => (entry === one ? other : entry === other ? one : entry));
}

/** The preset as the core will give it. What it wants of Fabric and whether it brings anything comes with its answer. */
function changed(preset: PresetSeen, { type, data }: PresetChange): PresetSeen {
  const { java } = preset;
  if (type === "memory") return { ...preset, java: { ...java, memoryMb: data } };
  if (type === "collector") return { ...preset, java: { ...java, gc: data } };
  // How many there are is known once the core has read them.
  if (type === "javaOptions") return { ...preset, java: { ...java, options: data } };
  if (type === "move") return { ...preset, entries: moved(preset.entries, data) };
  if (type !== "remove") return { ...preset, [type]: data };
  const isGone = isIt(data.project, data.kind);
  return { ...preset, entries: preset.entries.filter((entry) => !isGone(entry)) };
}

const { useKept, whenSaved } = makeKept<undefined, PresetsSeen, Edit>({
  read: async () => {
    const answer = await commands.presets();
    return answer.status === "ok" ? { state: answer.data } : { problem: answer.error.message };
  },
  save: async (_, { preset, name, change }) => {
    const answer = await commands.changePreset(preset, change);
    return answer.status === "ok" ? "" : `${say("presets.refused", { name })} ${answer.error.message}`;
  },
  changed: (presets, { preset, change }) => ({
    ...presets,
    all: presets.all.map((one) => (one.id === preset ? changed(one, change) : one)),
  }),
  isOnManyScreens: true,
});

/** Does something else with the presets, after the changes that wait. */
export const afterChanges = <Done>(work: () => Promise<Done>): Promise<Done> => whenSaved().then(work);

/**
 * The presets as their files are now, and the way to change one. They are looked at when the screen opens, after
 * `look`, and whenever the player comes back to the window, because meanwhile they may have changed a file by hand.
 */
export function usePresets() {
  const [looks, setLooks] = useState(0);
  const look = useCallback(() => setLooks((before) => before + 1), []);
  useEffect(() => {
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);
  const { state: presets, ...rest } = useKept(undefined, looks);
  return { presets, look, ...rest };
}
