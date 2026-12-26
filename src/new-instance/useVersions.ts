import { useEffect, useState } from "react";
import { commands, type CoreError, type GameVersions } from "../core/bindings";

/** The versions of the game, as far as the core has them. */
export function useVersions() {
  const [versions, setVersions] = useState<GameVersions>();
  /** Why there is no list, or only the one from before. */
  const [problem, setProblem] = useState<CoreError>();
  const [asking, setAsking] = useState(true);
  const [times, setTimes] = useState(1);

  useEffect(() => {
    let active = true;
    void commands.gameVersions().then((answer) => {
      if (!active) return;
      if (answer.status === "ok") setVersions(answer.data);
      setProblem(answer.status === "ok" ? (answer.data.problem ?? undefined) : answer.error);
      setAsking(false);
    });
    return () => {
      active = false;
    };
  }, [times]);

  const askAgain = () => {
    setAsking(true);
    setTimes((times) => times + 1);
  };

  return { versions, problem, asking, askedAgain: times > 1, askAgain };
}
