import { useEffect, useState } from "react";
import { commands, type GameLogLine } from "../core/bindings";
import { onCoreEvent } from "../core/events";

/**
 * What the game of an instance has written, and it follows a game that runs. Nothing while the core has not
 * answered. The core only says that there is more, and each time the lines that are new are asked for.
 */
export function useGameLog(instance: string): { lines: GameLogLine[] | undefined; problem: string } {
  const [lines, setLines] = useState<GameLogLine[]>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    let next = 0;
    let isAsking = false;
    let isMore = false;
    const ask = async () => {
      if (isAsking) {
        isMore = true;
        return;
      }
      isAsking = true;
      do {
        isMore = false;
        const answer = await commands.gameLog(instance, next);
        // `stop` was called meanwhile.
        if (!active) return;
        setProblem(answer.status === "ok" ? "" : answer.error.message);
        if (answer.status === "ok") {
          const { lines: added, first } = answer.data;
          next = answer.data.next;
          setLines((before = []) => {
            const kept = before.length > 0 && before[0]!.number < first ? before.filter(({ number }) => number >= first) : before;
            return added.length > 0 ? [...kept, ...added] : kept;
          });
        }
      } while (isMore);
      isAsking = false;
    };
    const changed = onCoreEvent("gameLog", (told) => {
      if (told === instance) void ask();
    });
    void changed.ready.then(ask);
    return () => {
      active = false;
      changed.stop();
    };
  }, [instance]);
  return { lines, problem };
}
