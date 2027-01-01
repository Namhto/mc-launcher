import { mockIPC } from "@tauri-apps/api/mocks";
import type { CoreError, EntrySeen, Instance, PresetChange, PresetSeen, PresetsSeen } from "../core/bindings";
import { iconsInTests } from "../parts/icons-in-tests";
import { NO_JAVA } from "./java-in-tests";
import { forgetModNames } from "./useModNames";

export const wrong = (message: string): CoreError => ({ code: "storage", message });

export const entry = (project: string, more: Partial<EntrySeen> = {}): EntrySeen => ({ project, kind: "mod", short: `short-${project}`, ...more });
export const preset = (id: string, more: Partial<PresetSeen> = {}): PresetSeen => ({ id, name: `Name of ${id}`, builds: "release", java: NO_JAVA, entries: [], fabric: "nothing", brings: false, ...more });

/** An instance with these presets, as far as a preset shows it. */
export const user = (name: string, ...presets: string[]) => ({ id: name.toLowerCase(), name, colour: "green" as const, presets });

const nothing = () => ({
  /** What is in the folder. */
  there: { all: [], unusable: [] } as PresetsSeen,
  /** Why it cannot be read. */
  unreadable: undefined as CoreError | undefined,
  /** Why the next change is refused. */
  refusal: undefined as CoreError | undefined,
  /** Everything that was asked of it. */
  asked: [] as unknown[],
  /** Which builds the file of the preset asked for each time that somebody wanted to know for which versions it is ready. */
  lookedAt: [] as unknown[],
  /** Until when a change is on its way into its file. */
  saving: undefined as Promise<void> | undefined,
  /** The instances, with the presets that were applied to each. */
  instancesAreUnreadable: false,
  instances: [] as Pick<Instance, "id" | "name" | "colour" | "presets">[],
  /** What was found of the icons. */
  icons: undefined as unknown as ReturnType<typeof iconsInTests>,
  names: (projects: string[]): (string | null)[] | CoreError => projects.map((project) => `Mod ${project}`),
});

/** Does what the core does with one preset. What it wants of Fabric and whether it brings anything stay as the test gave them. */
function changed(one: PresetSeen, change: PresetChange): PresetSeen {
  if (change.type === "name") return { ...one, name: change.data };
  if (change.type === "builds") return { ...one, builds: change.data };
  if (change.type === "memory") return { ...one, java: { ...one.java, memoryMb: change.data } };
  if (change.type === "collector") return { ...one, java: { ...one.java, gc: change.data } };
  if (change.type === "javaOptions") return { ...one, java: { ...one.java, options: change.data, count: change.data ? change.data.split(" ").length : 0 } };
  if (change.type === "move") {
    const { project, kind, isUp } = change.data;
    const entries = [...one.entries];
    const at = entries.findIndex((entry) => entry.project === project && entry.kind === kind);
    const isOfThem = (entry: EntrySeen, place: number) => entry.kind === kind && (isUp ? place < at : place > at);
    const other = isUp ? entries.findLastIndex(isOfThem) : entries.findIndex(isOfThem);
    if (at >= 0 && other >= 0) [entries[at], entries[other]] = [entries[other]!, entries[at]!];
    return { ...one, entries };
  }
  return { ...one, entries: one.entries.filter(({ project, kind }) => project !== change.data.project || kind !== change.data.kind) };
}

function fail(answer: CoreError): never {
  // eslint-disable-next-line @typescript-eslint/only-throw-error -- as the bridge does
  throw answer;
}

/** Stands in for the core. It has presets, and a test changes what it has and how it answers. */
export function coreInTests() {
  forgetModNames();
  const core = nothing();
  core.icons = iconsInTests();
  mockIPC((command, args) => {
    const given = args as { preset: string; name: string; change: PresetChange; projects: string[] };
    const one = () => core.there.all.find(({ id }) => id === given.preset);
    if (command === "icons") return core.icons.answer(args);
    if (command === "instances" && core.instancesAreUnreadable) fail(wrong("The folder cannot be read."));
    if (command === "instances") return { all: core.instances, unusable: [] };
    if (command === "presets") {
      if (core.unreadable) fail(core.unreadable);
      return { ...core.there, all: core.there.all.toSorted((one, other) => one.name.localeCompare(other.name)) };
    }
    if (command === "memory") return { totalMb: 16384, spareMb: 12288, neededMb: 1024, leastMb: 512, mostMb: 16384, inherited: { value: 4096, origin: { type: "launcher" } } };
    // Without an instance there is no version of the game to be ready for.
    if (command === "preset_games") core.lookedAt.push(one()?.builds);
    if (command === "preset_games" && core.instancesAreUnreadable) fail(wrong("The folder cannot be read."));
    if (command === "preset_games") return { games: [], mods: 0, entries: [], problem: null };
    if (command === "mod_names") {
      const answer = core.names(given.projects);
      return "code" in answer ? fail(answer) : answer;
    }
    core.asked.push([command, args]);
    if (core.refusal) fail(core.refusal);
    const { there } = core;
    if (command === "create_preset" || command === "duplicate_preset") {
      const made = { ...one(), ...preset(given.name.toLowerCase().replaceAll(" ", "-"), { name: given.name }) };
      core.there = { ...there, all: [...there.all, made] };
      return made;
    }
    if (command === "change_preset") {
      const change = () => {
        const next = changed(one()!, given.change);
        core.there = { ...core.there, all: core.there.all.map((before) => (before.id === next.id ? next : before)) };
        return next;
      };
      return core.saving ? core.saving.then(change) : change();
    }
    if (command === "delete_preset") {
      core.there = { all: there.all.filter(({ id }) => id !== given.preset), unusable: there.unusable.filter(({ id }) => id !== given.preset) };
    }
    return null;
  }, { shouldMockEvents: true });
  return core;
}
