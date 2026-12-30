import { useEffect, useRef, useState } from "react";
import type { CoreError, Order } from "../core/bindings";

/** What the player looks for, with what the filters of this kind say. */
interface Wanted<Chosen> {
  words: string;
  chosen: Chosen;
  order: Order;
  /** The first one is 0. */
  page: number;
  /** Whether those are wanted as well that suit the instance less. */
  others: boolean;
  /** The projects that the player has already, when they are not wanted. */
  without: string[];
}

/** One page of what was found. */
interface FoundPage<One> {
  list: One[];
  /** How many there are on all pages. */
  total: number;
  /** How many the player has already, and how many suit the instance less, when that explains what is missing. */
  there: number;
  others: number;
}

export type Ask<Chosen, One> = (
  instance: string | null,
  wanted: Wanted<Chosen>,
) => Promise<{ status: "ok"; data: FoundPage<One> } | { status: "error"; error: CoreError }>;

/** How long the player has not typed before it is searched, in milliseconds. */
const PAUSE = 300;

interface Answer<Chosen, One> {
  question: string;
  found?: FoundPage<One>;
  /** What `found` is the answer to. */
  wanted?: Wanted<Chosen>;
  problem?: CoreError;
  /** How many there are to search in, once that is known. Those that the player has count while they are shown. */
  all?: number;
}

/** Whether both are pages of the same list. */
const areOneList = <Chosen,>(one: Wanted<Chosen>, other: Wanted<Chosen>) =>
  JSON.stringify({ ...one, page: 0 }) === JSON.stringify({ ...other, page: 0 });

/**
 * A page of what Modrinth has for an instance, or without one of what it has for any version of the game. While another one is
 * asked for, the one from before is still there. Nothing is asked for before it is known what is wanted.
 */
export function useFound<Chosen, One>(
  { ask, isFiltered }: { ask: Ask<Chosen, One>; isFiltered: (chosen: Chosen) => boolean },
  instance: string | null,
  wanted: Wanted<Chosen> | undefined,
) {
  const [answer, setAnswer] = useState<Answer<Chosen, One>>();
  const [times, setTimes] = useState(0);
  const words = useRef("");
  const question = wanted && JSON.stringify([instance, wanted, times]);

  useEffect(() => {
    if (!question) return;
    let active = true;
    const [instance, wanted] = JSON.parse(question) as [string | null, Wanted<Chosen>, number];
    const isTyped = words.current !== wanted.words;
    words.current = wanted.words;
    const look = async () => {
      const answer = await ask(instance, wanted);
      // One that comes late is about what the player does not look for any more.
      if (!active) return;
      const isAll = wanted.words.trim() === "" && !isFiltered(wanted.chosen);
      setAnswer((before) =>
        answer.status === "ok"
          ? { question, found: answer.data, wanted, all: isAll ? answer.data.total : before?.all }
          : { question, problem: answer.error, all: before?.all },
      );
    };
    const timer = setTimeout(() => void look(), isTyped ? PAUSE : 0);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [question, ask, isFiltered]);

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
