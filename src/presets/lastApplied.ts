/** The task that applies a preset, begun on the screen for it. */
interface Applied {
  task: number;
  instance: string;
  preset: string;
}

/** The last one. The player can leave the screen meanwhile, and what came of it is said in the mods of the instance. */
let last: Applied | undefined;

export const setLastApplied = (applied: Applied | undefined) => void (last = applied);

export const lastApplied = () => last;
