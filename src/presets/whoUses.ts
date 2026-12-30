import type { Instance } from "../core/bindings";

/** The names of the instances that this preset was applied to. */
export const whoUses = (preset: string, instances: Instance[] = []) => instances.filter(({ presets }) => presets.includes(preset)).map(({ name }) => name);
