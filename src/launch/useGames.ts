import { useEffect, useState } from "react";
import { commands, type RunningGame } from "../core/bindings";
import { onCoreEvent } from "../core/events";
import { say } from "../text/say";

/** The games that run now. */
export function useGames(): RunningGame[] {
  const [games, setGames] = useState<RunningGame[]>([]);
  useEffect(() => {
    let active = true;
    // What an event tells is newer than the answer.
    let isTold = false;
    const changed = onCoreEvent("games", (told) => {
      isTold = true;
      setGames(told);
    });
    void changed.ready
      .then(() => commands.runningGames())
      .then((answer) => {
        if (active && !isTold) setGames(answer);
      });
    return () => {
      active = false;
      changed.stop();
    };
  }, []);
  return games;
}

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
