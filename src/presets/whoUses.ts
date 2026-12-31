import type { Instance } from "../core/bindings";

/** What a preset says of an instance that has it. */
export type User = Pick<Instance, "id" | "name" | "colour">;

/** The instances that this preset was applied to, in their order. */
export const whoUses = (preset: string, instances: Instance[] = []): User[] => instances.filter(({ presets }) => presets.includes(preset));

export const namesOf = (users: User[]) => users.map(({ name }) => name);
