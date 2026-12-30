import { useEffect, useState } from "react";
import { commands, type PresetGames, type PresetSeen } from "../core/bindings";
import { afterChanges } from "./usePresets";

interface Answer {
  preset: string;
  games?: PresetGames;
  problem: string;
}

/**
 * For which versions of the player's instances a preset is ready. What was known before is there at once, and what
 * Modrinth says about the rest takes its place. It is asked again when the mods of the preset or its builds are others.
 */
export function useGames({ id, builds, entries }: PresetSeen) {
  const [answer, setAnswer] = useState<Answer>();
  const [tries, setTries] = useState(0);
  const question = JSON.stringify([id, builds, entries.map(({ project, kind }) => [project, kind]), tries]);
  const [answered, setAnswered] = useState<string>();
  useEffect(() => {
    let isWanted = true;
    const [preset] = JSON.parse(question) as [string];
    const ask = async (asks: boolean) => {
      // A change to the preset may still be on its way into its file.
      const told = await afterChanges(() => commands.presetGames(preset, asks));
      if (!isWanted) return;
      if (told.status === "ok") setAnswer({ preset, games: told.data, problem: told.data.problem?.message ?? "" });
      else setAnswer((before) => ({ ...(before?.preset === preset && before), preset, problem: told.error.message }));
      if (asks) setAnswered(question);
    };
    void ask(false).then(() => {
      if (isWanted) return ask(true);
    });
    return () => {
      isWanted = false;
    };
  }, [question]);
  const known = answer?.preset === id ? answer : undefined;
  const isAsking = answered !== question;
  return { games: known?.games, problem: isAsking ? "" : (known?.problem ?? ""), isAsking, again: () => setTries((before) => before + 1) };
}
