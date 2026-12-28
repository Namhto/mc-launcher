import { useEffect, useState } from "react";
import { commands, type RunningGame } from "../core/bindings";
import { useFromCore } from "../core/useFromCore";
import { say } from "../text/say";

const NONE: RunningGame[] = [];

/** The games that run now. */
export const useGames = (): RunningGame[] => useFromCore("games", { ask: () => commands.runningGames() }) ?? NONE;

/** "12 min" or "1 h 5 min". Nothing during the first minute. */
export function runTime(since: number, now: number): string | undefined {
  // The clock may have been set back.
  const minutes = Math.floor((now - since) / 60);
  if (minutes < 1) return undefined;
  if (minutes < 60) return say("time.minutes", { minutes });
  return say("time.hours", { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
}

const SECONDS = 1000;
const inSeconds = () => Date.now() / SECONDS;

/** How long something runs that began at `since`, and it goes on by itself. */
export function useRunTime(since: number): string | undefined {
  const [now, setNow] = useState(inSeconds);
  useEffect(() => {
    const timer = setInterval(() => setNow(inSeconds()), 5 * SECONDS);
    return () => clearInterval(timer);
  }, []);
  return runTime(since, now);
}
