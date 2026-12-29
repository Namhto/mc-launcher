import { commands, type SettingChange, type Settings } from "../core/bindings";
import { makeKept } from "../parts/useKept";

/** The core always sends every setting. Only a file may leave one out. */
type AllSettings = Required<Settings>;

const { useKept } = makeKept<undefined, AllSettings, SettingChange>({
  read: async () => {
    const answer = await commands.settings();
    if (answer.status === "error") return { problem: answer.error.message };
    const { settings, problem } = answer.data;
    return { state: settings as AllSettings, problem: problem?.message };
  },
  save: async (_, change) => {
    const answer = await commands.changeSetting(change);
    return answer.status === "ok" ? "" : answer.error.message;
  },
  changed: (settings, change) =>
    change.type === "memory"
      ? { ...settings, java: { ...settings.java, memoryMb: change.data } }
      : { ...settings, [change.type]: change.data },
});

/** The settings of the launcher, once the core has given them, and a way to change one. */
export function useSettings() {
  const { state: settings, ...rest } = useKept(undefined);
  return { settings, ...rest };
}
