import { useEffect, useState } from "react";
import { commands, type CoreError, type LoaderVersions } from "../core/bindings";

interface Answer {
  /** What was asked. */
  game: string;
  since: unknown;
  times: number;
  /** Whether it was asked because there had been no answer. */
  isAgain: boolean;
  /** The versions of its loader. Without them Fabric does not run with this version. */
  versions?: LoaderVersions;
  /** Why nobody can say that. */
  problem?: CoreError;
}

/** What Fabric has for a version of the game. It is asked anew when `since` is another one. On New instance that
 * is the list of the game versions: whoever wants Mojang to be asked again wants that for both. */
export function useFabric(game: string | undefined, since?: unknown) {
  const [answer, setAnswer] = useState<Answer>();
  const [times, setTimes] = useState(1);

  useEffect(() => {
    if (game === undefined) return;
    let active = true;
    const found = (what: Pick<Answer, "versions" | "problem">) =>
      setAnswer((before) => {
        const isAgain = before?.game === game && before.problem !== undefined;
        return { game, since, times, isAgain, ...what };
      });
    void commands.fabricVersions(game).then((answer) => {
      // One that comes late is about a version that the player has left.
      if (!active) return;
      if (answer.status === "error") return found({ problem: answer.error });
      const { support, problem } = answer.data;
      // With the lists of before it can be made. Without it there, it can be newer than they are.
      if (support.type === "supported") found({ versions: support.data });
      else found({ problem: problem ?? undefined });
    });
    return () => {
      active = false;
    };
  }, [game, since, times]);

  const known = answer?.game === game ? answer : undefined;
  const isNew = known !== undefined && known.since === since && known.times === times;
  return {
    asking: !isNew,
    /** There was no answer before this one, or before the one that is awaited. */
    isAgain: isNew ? known.isAgain : known?.problem !== undefined,
    versions: isNew ? known.versions : undefined,
    problem: isNew ? known.problem : undefined,
    askAgain: () => setTimes((times) => times + 1),
  };
}
