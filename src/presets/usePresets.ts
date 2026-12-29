import { useCallback, useEffect, useRef, useState } from "react";
import { type CoreError, commands, type PresetsSeen } from "../core/bindings";

type Answer = { status: "ok" } | { status: "error"; error: CoreError };

/** The change that is being saved, and those before it. A look waits for them. */
let saving: Promise<unknown> = Promise.resolve();

/** Changes the presets, after the changes from before. */
export function savePreset<Saved extends Answer>(change: () => Promise<Saved>): Promise<Saved> {
  const saved = saving.then(change);
  saving = saved.catch(() => undefined);
  return saved;
}

/**
 * The presets as their files are now. They are looked at when the screen opens and whenever the player comes back
 * to the window, because meanwhile they may have changed a file by hand.
 */
export function usePresets() {
  const [presets, setPresets] = useState<PresetsSeen>();
  /** Why the folder could not be read. */
  const [problem, setProblem] = useState("");
  const looks = useRef(0);

  const look = useCallback(async () => {
    const number = ++looks.current;
    await saving;
    const answer = await commands.presets();
    // The screen was left, or a later look has begun.
    if (number !== looks.current) return;
    if (answer.status === "ok") setPresets(answer.data);
    setProblem(answer.status === "ok" ? "" : answer.error.message);
  }, []);

  useEffect(() => {
    const onFocus = () => void look();
    const number = looks;
    onFocus();
    window.addEventListener("focus", onFocus);
    return () => {
      number.current++;
      window.removeEventListener("focus", onFocus);
    };
  }, [look]);

  return { presets, problem, look };
}
