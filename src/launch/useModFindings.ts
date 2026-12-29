import { useEffect, useEffectEvent, useRef, useState } from "react";
import { commands, type CoreError, type ModFinding } from "../core/bindings";
import { onCoreEvent } from "../core/events";

interface State {
  /** Nothing until the core has answered. */
  findings?: ModFinding[];
  /** Why the mods could not be looked at, or a change not made. */
  problem: string;
  /** What Modrinth is asked about, by the ID that the mods need, as long as nothing is known about it. */
  asking: string[];
  /** Why nobody knows what can be installed. It stays until there is another answer. */
  notAsked: string;
}

/** Whether Modrinth can know what is missing. */
export const canBeAsked = ({ problem, off, project }: ModFinding) => problem === "missing" && !off && !project;

/** Several IDs can be in one project. They are one finding then, as in the answer of Modrinth. */
function byProject(all: ModFinding[]) {
  const found: ModFinding[] = [];
  for (const one of all) {
    // Each mod that needs another version of a library can need a different one.
    const at = found.findIndex(({ problem, project }) => project && project === one.project && [problem, one.problem].every((both) => both === "missing"));
    const same = found[at];
    if (!same) {
      found.push(one);
      continue;
    }
    const more = one.mods.filter(({ file }) => !same.mods.some((mod) => mod.file === file));
    found[at] = { ...same, needs: [...same.needs, ...one.needs], mods: [...same.mods, ...more] };
  }
  return found;
}

/**
 * What about the mods of an instance does not fit. It is looked at again when work for the instance ends, when the
 * player comes back to the window, when `ending` changes, and with `look`. What is in the files is there at once, and
 * what can be installed comes once Modrinth has answered.
 */
export function useModFindings(instance: string, ending: string) {
  const [state, setState] = useState<State>({ problem: "", asking: [], notAsked: "" });
  /** The number of the last look. An answer to one before it says nothing any more. */
  const last = useRef(0);
  /** The last answer of Modrinth. What it said about a mod that is still missing stays on the screen. */
  const answered = useRef<ModFinding[]>([]);

  const look = async (failed = "") => {
    const mine = ++last.current;
    const say = (more: Partial<State>) => setState((now) => ({ ...now, ...more }));
    const files = await commands.modFindings(instance, false);
    if (mine !== last.current) return;
    if (files.status === "error") return say({ problem: failed || files.error.message, asking: [] });
    const known = (one: ModFinding) => canBeAsked(one) && answered.current.find((other) => other.needs.some((id) => one.needs.includes(id)));
    const findings = byProject(
      files.data.map((one) => {
        const { other, project } = known(one) || one;
        return { ...one, other, project };
      }),
    );
    const open = files.data.filter(canBeAsked);
    const asking = open.filter((one) => !known(one)).flatMap(({ needs }) => needs);
    say({ problem: failed, findings, asking, ...(open.length > 0 ? {} : { notAsked: "" }) });
    if (open.length === 0) return;
    const all = await commands.modFindings(instance, true);
    if (mine !== last.current) return;
    if (all.status === "error") return say({ asking: [], notAsked: all.error.message });
    answered.current = all.data;
    say({ findings: all.data, asking: [], notAsked: "" });
  };

  const onChange = useEffectEvent((failed?: string) => void look(failed));
  useEffect(() => {
    const again = () => onChange();
    again();
    window.addEventListener("focus", again);
    const { stop } = onCoreEvent("task", (task) => {
      if (task.instance?.id !== instance) return;
      if (task.state.type === "finished") again();
      // A library whose version the player has chosen here. An install has its own place for that.
      if (task.state.type === "failed" && task.instance.work === "update") onChange(task.state.error.message);
    });
    return () => {
      last.current += 1;
      window.removeEventListener("focus", again);
      stop();
    };
  }, [instance, ending]);

  /** Does something about it, and looks what is left. */
  const fix = async (change: () => Promise<{ status: "ok" } | { status: "error"; error: CoreError }>) => {
    const answer = await change();
    await look(answer.status === "error" ? answer.error.message : "");
  };

  return { ...state, look: () => void look(), fix: (change: Parameters<typeof fix>[0]) => void fix(change) };
}
