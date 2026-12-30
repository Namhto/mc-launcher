import type { Collector } from "../core/bindings";
import { say } from "../text/say";

/** The garbage collectors to choose from, and when each of them is right. */
export const COLLECTORS: Record<Collector, { name: () => string; line: () => string }> = {
  automatic: { name: () => say("java.gc.automatic"), line: () => say("java.gc.automatic.line") },
  g1: { name: () => say("java.gc.g1"), line: () => say("java.gc.g1.line") },
  zgc: { name: () => say("java.gc.zgc"), line: () => say("java.gc.zgc.line") },
};
