import type { Followed, PresetJava } from "../core/bindings";

/** A preset that says nothing about Java. */
export const NO_JAVA: PresetJava = { memoryMb: null, gc: null, options: "", count: 0, off: 0 };

/** What an instance follows of such a preset. */
export const FOLLOWS_NOTHING: Followed = { isSaid: false, memoryMb: null, gc: null, count: 0, off: 0 };
