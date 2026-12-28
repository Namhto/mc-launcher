import { useEffect, useState } from "react";
import { commands, type GameVersions } from "../core/bindings";

interface Answer {
  /** What was asked. */
  game: string;
  list: GameVersions;
  times: number;
  /** The version of its loader that an instance gets. Without one Fabric does not run with this version. */
  loader?: string;
  /** Why nobody can say that. */
  problem?: string;
}

/** What Fabric has for a version of the game. It is asked anew with a new list of the versions: whoever wants
 * Mojang to be asked again wants that for both. */
export function useFabric(game: string | undefined, list: GameVersions) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(1);

  useEffect(() => {
    if (game === undefined) return;
    const asked = { game, list, times };
    let active = true;
    void commands.fabricVersions(game).then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setAnswer({ ...asked, problem: answer.error.message });
      const { support, problem } = answer.data;
      // With the lists of before it can be made. Without it there, it can be newer than they are.
      if (support.type === "supported") setAnswer({ ...asked, loader: support.data.usual });
      else setAnswer({ ...asked, problem: problem?.message });
    });
    return () => {
      active = false;
    };
  }, [game, list, times]);

  const isNew = answer?.game === game && answer?.list === list && answer?.times === times;
  return {
    asking: !isNew,
    loader: isNew ? answer.loader : undefined,
    problem: isNew ? answer.problem : undefined,
    askAgain: () => setTimes((times) => times + 1),
  };
}
