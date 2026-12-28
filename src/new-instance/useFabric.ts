import { useEffect, useState } from "react";
import { commands, type CoreError, type GameVersions } from "../core/bindings";

interface Answer {
  /** What was asked. */
  game: string;
  list: GameVersions;
  times: number;
  /** Whether it was asked because there had been no answer. */
  isAgain: boolean;
  /** The version of its loader that an instance gets. Without one Fabric does not run with this version. */
  loader?: string;
  /** Why nobody can say that. */
  problem?: CoreError;
}

/** What Fabric has for a version of the game. It is asked anew with a new list of the versions: whoever wants
 * Mojang to be asked again wants that for both. */
export function useFabric(game: string | undefined, list: GameVersions) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(1);

  useEffect(() => {
    if (game === undefined) return;
    let active = true;
    const found = (what: Pick<Answer, "loader" | "problem">) =>
      setAnswer((before) => {
        const isAgain = before?.game === game && before.problem !== undefined;
        return { game, list, times, isAgain, ...what };
      });
    void commands.fabricVersions(game).then((answer) => {
      // One that comes late is about a version that the player has left.
      if (!active) return;
      if (answer.status === "error") return found({ problem: answer.error });
      const { support, problem } = answer.data;
      // With the lists of before it can be made. Without it there, it can be newer than they are.
      if (support.type === "supported") found({ loader: support.data.usual });
      else found({ problem: problem ?? undefined });
    });
    return () => {
      active = false;
    };
  }, [game, list, times]);

  const known = answer?.game === game ? answer : undefined;
  const isNew = known?.list === list && known.times === times;
  return {
    asking: !isNew,
    /** There was no answer before this one, or before the one that is awaited. */
    isAgain: isNew ? known.isAgain : known?.problem !== undefined,
    loader: isNew ? known.loader : undefined,
    problem: isNew ? known.problem : undefined,
    askAgain: () => setTimes((times) => times + 1),
  };
}
