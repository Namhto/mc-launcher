import { useEffect, useState } from "react";
import { commands, type PresetGames, type PresetSeen } from "../core/bindings";
import { keyOf } from "./shelves";
import { afterChanges } from "./usePresets";

interface Answer {
  preset: string;
  games?: PresetGames;
  /** Why Modrinth did not say it all. */
  silent: string;
  /** Why there is no answer at all. */
  failed: string;
}

/**
 * For which versions of the player's instances a preset is ready. What was known before is there at once, and what
 * Modrinth says about the rest takes its place. It is asked again when the preset has other entries or its builds are others, and not when only their order is another one.
 * Until then what went wrong is still said, so that nothing on the screen moves away and back.
 */
export function useGames({ id, builds, entries }: PresetSeen) {
  const [answer, setAnswer] = useState<Answer>();
  const [tries, setTries] = useState(0);
  const question = JSON.stringify([id, builds, entries.map(keyOf).sort(), tries]);
  const [answered, setAnswered] = useState<string>();
  useEffect(() => {
    let isWanted = true;
    const [preset] = JSON.parse(question) as [string];
    // A change to the preset may still be on its way into its file.
    const ask = (asks: boolean) => afterChanges(() => commands.presetGames(preset, asks));
    const both = async () => {
      const before = await ask(false);
      if (!isWanted) return;
      // Why it failed is said by the next answer.
      if (before.status === "ok") setAnswer((last) => ({ silent: "", failed: "", ...(last?.preset === preset && last), preset, games: before.data }));
      const now = await ask(true);
      if (!isWanted) return;
      if (now.status === "ok") setAnswer({ preset, games: now.data, silent: now.data.problem?.message ?? "", failed: "" });
      else setAnswer((last) => ({ silent: "", ...(last?.preset === preset && last), preset, failed: now.error.message }));
      setAnswered(question);
    };
    void both();
    return () => {
      isWanted = false;
    };
  }, [question]);
  const { games, silent = "", failed = "" } = answer?.preset === id ? answer : {};
  return { games, silent, failed, isAsking: answered !== question, tries, onAgain: () => setTries((before) => before + 1) };
}
