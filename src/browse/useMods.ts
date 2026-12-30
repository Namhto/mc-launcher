import { useEffect, useRef, useState } from "react";
import { commands, type CoreError, type FoundMods, type ModSearch } from "../core/bindings";

/** How long the player has not typed before it is searched, in milliseconds. */
const PAUSE = 300;

interface Answer {
  question: string;
  found?: FoundMods;
  /** What `found` is the answer to. */
  wanted?: ModSearch;
  problem?: CoreError;
  /** How many mods there are to search in, once that is known. Those that the player has count while they are shown. */
  all?: number;
}

/** Whether both are pages of the same list. */
const areOneList = (one: ModSearch, other: ModSearch) =>
  JSON.stringify({ ...one, page: 0 }) === JSON.stringify({ ...other, page: 0 });

/**
 * A page of the mods for an instance, or without one of those for any version of the game. While another one is
 * asked for, the one from before is still there. Nothing is asked for before it is known what is wanted.
 */
export function useMods(instance: string | null, wanted: ModSearch | undefined) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(0);
  const words = useRef("");
  const question = wanted && JSON.stringify([instance, wanted, times]);

  useEffect(() => {
    if (!question) return;
    let active = true;
    const [instance, wanted] = JSON.parse(question) as [string | null, ModSearch, number];
    const isTyped = words.current !== wanted.words;
    words.current = wanted.words;
    const ask = async () => {
      const answer = await commands.findMods(instance, wanted);
      // One that comes late is about what the player does not look for any more.
      if (!active) return;
      const isAll = wanted.words.trim() === "" && wanted.categories.length === 0;
      setAnswer((before) =>
        answer.status === "ok"
          ? { question, found: answer.data, wanted, all: isAll ? answer.data.total : before?.all }
          : { question, problem: answer.error, all: before?.all },
      );
    };
    const timer = setTimeout(() => void ask(), isTyped ? PAUSE : 0);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [question]);

  const asking = !question || answer?.question !== question;
  return {
    asking,
    found: answer?.found,
    /** Which page of the list that is. */
    page: answer?.wanted?.page ?? 0,
    /** Whether it is a page of the list that is wanted now, so that its pages can be turned. */
    isOfThisList: answer?.wanted !== undefined && wanted !== undefined && areOneList(answer.wanted, wanted),
    problem: asking ? undefined : answer.problem,
    all: answer?.all,
    askAgain: () => setTimes((times) => times + 1),
  };
}
