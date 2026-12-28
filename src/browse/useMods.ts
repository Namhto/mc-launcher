import { useEffect, useRef, useState } from "react";
import { commands, type CoreError, type FoundMods, type ModSearch } from "../core/bindings";

/** How long the player has not typed before it is searched, in milliseconds. */
const PAUSE = 300;

interface Answer {
  question: string;
  found?: FoundMods;
  problem?: CoreError;
  /** How many mods there are without words and filters, once that is known. */
  all?: number;
}

/** A page of the mods for an instance. While another one is asked for, the one from before is still there. */
export function useMods(instance: string, wanted: ModSearch) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(0);
  const words = useRef(wanted.words);
  const question = JSON.stringify([instance, wanted, times]);

  useEffect(() => {
    let active = true;
    const [instance, wanted] = JSON.parse(question) as [string, ModSearch, number];
    const isTyped = words.current !== wanted.words;
    words.current = wanted.words;
    const ask = async () => {
      const answer = await commands.findMods(instance, wanted);
      // One that comes late is about what the player does not look for any more.
      if (!active) return;
      const isAll = wanted.words.trim() === "" && wanted.categories.length === 0;
      setAnswer((before) =>
        answer.status === "ok"
          ? { question, found: answer.data, all: isAll ? answer.data.total : before?.all }
          : { question, problem: answer.error, all: before?.all },
      );
    };
    const timer = setTimeout(() => void ask(), isTyped ? PAUSE : 0);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [question]);

  const asking = answer?.question !== question;
  return {
    asking,
    found: answer?.found,
    problem: asking ? undefined : answer.problem,
    all: answer?.all,
    askAgain: () => setTimes((times) => times + 1),
  };
}
