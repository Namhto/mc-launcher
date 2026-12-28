import { useEffect, useState } from "react";
import { commands } from "../core/bindings";

interface Answer {
  /** What was asked. */
  game: string;
  times: number;
  /** The version of its loader that an instance gets. Without one Fabric does not run with this version. */
  loader?: string;
  /** Why nobody can say that. */
  problem?: string;
}

/** What Fabric has for a version of the game. */
export function useFabric(game: string | undefined) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(1);

  useEffect(() => {
    if (game === undefined) return;
    let active = true;
    void commands.fabricVersions(game).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setAnswer({ game, times, problem: answer.error.message });
      const { support, problem } = answer.data;
      // With the lists of before it can be made. Without it there, it can be newer than they are.
      if (support.type === "supported") setAnswer({ game, times, loader: support.data.usual });
      else setAnswer({ game, times, problem: problem?.message });
    });
    return () => {
      active = false;
    };
  }, [game, times]);

  const isNew = answer?.game === game && answer?.times === times;
  return {
    asking: !isNew,
    loader: isNew ? answer.loader : undefined,
    problem: isNew ? answer.problem : undefined,
    askAgain: () => setTimes((times) => times + 1),
  };
}
