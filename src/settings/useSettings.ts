import { useEffect, useState } from "react";
import { commands, type SettingChange, type Settings } from "../core/bindings";

/** The core always sends every setting. Only a file may leave one out. */
type AllSettings = Required<Settings>;

/** The change that is being saved, and those before it. They are saved one after the other. */
let saving: Promise<unknown> = Promise.resolve();
let changes = 0;

/**
 * The settings of the launcher, once the core has given them, and a way to change one. A change is
 * seen at once. When it cannot be saved, the old value is back and `problem` says why.
 */
export function useSettings() {
  const [settings, setSettings] = useState<AllSettings>();
  const [problem, setProblem] = useState("");

  const read = async () => {
    const current = await commands.settings();
    setSettings(current.settings as AllSettings);
    return current.problem?.message ?? "";
  };

  useEffect(() => {
    // The screen may have been left and opened again while a change is still being saved.
    void saving.catch(() => undefined).then(read).then(setProblem);
  }, []);

  const save = async (change: SettingChange, number: number) => {
    const answer = await commands.changeSetting(change);
    setProblem(answer.status === "ok" ? "" : answer.error.message);
    // What the core has saved is what holds. While a later change waits, the screen is ahead of it.
    if (number === changes) await read();
  };

  const change = (change: SettingChange) => {
    setSettings((now) => now && { ...now, [change.type]: change.data });
    // After one that broke, the next one is still saved.
    const number = ++changes;
    saving = saving.catch(() => undefined).then(() => save(change, number));
  };

  return { settings, problem, change };
}
