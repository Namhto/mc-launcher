import { useEffect, useEffectEvent, useRef, useState } from "react";
import { commands, type CoreError, type ModFinding } from "../core/bindings";
import { onCoreEvent } from "../core/events";

interface State {
  /** Nothing until the core has answered. */
  findings?: ModFinding[];
  /** Why the mods could not be looked at, or a change not made. */
  problem: string;
  /** Why nobody knows what can be installed. */
  notAsked: string;
  /** Counts the answers, so that the screen knows when what was pressed has had its effect. */
  answers: number;
}

const canBeAsked = ({ problem, off, project }: ModFinding) => problem === "missing" && !off && !project;

/**
 * What about the mods of an instance does not fit. It is looked at again when work for the instance ends, when the
 * player comes back to the window, when `ending` changes, and with `look`. What is in the files is there at once, and
 * what can be installed comes once Modrinth has answered.
 */
export function useModFindings(instance: string, ending: string) {
  const [state, setState] = useState<State>({ problem: "", notAsked: "", answers: 0 });
  /** The number of the last look. An answer to one before it says nothing any more. */
  const last = useRef(0);
  /** What the files said when Modrinth answered last. As long as they say the same, its answer stays on the screen. */
  const answered = useRef("");

  const look = async (failed = "") => {
    const mine = ++last.current;
    const say = (more: Partial<State>) => setState((now) => ({ ...now, ...more, answers: now.answers + 1 }));
    const files = await commands.modFindings(instance, false);
    if (mine !== last.current) return;
    if (files.status === "error") return say({ problem: failed || files.error.message });
    const same = JSON.stringify(files.data);
    const isAnswered = same === answered.current;
    if (!isAnswered) answered.current = "";
    say({ problem: failed, ...(isAnswered ? {} : { findings: files.data, notAsked: "" }) });
    if (!files.data.some(canBeAsked)) return;
    const all = await commands.modFindings(instance, true);
    if (mine !== last.current) return;
    if (all.status === "error") return say({ notAsked: all.error.message });
    answered.current = same;
    say({ findings: all.data, notAsked: "" });
  };

  const onChange = useEffectEvent(() => void look());
  useEffect(() => {
    const again = () => onChange();
    again();
    window.addEventListener("focus", again);
    const { stop } = onCoreEvent("task", (task) => {
      if (task.instance?.id === instance && task.state.type === "finished") again();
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
