import { useRef, useState } from "react";
import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import "./diagnostics.css";

type Outcome = "copied" | "failed";

const SAID: Record<Outcome, string> = {
  copied: "Copied. You can paste it now.",
  failed: "It could not be copied. Try again.",
};

/** Puts on the clipboard what a report of a problem needs. The core says what that is. */
export function Diagnostics() {
  const [outcome, setOutcome] = useState<Outcome>();
  const copying = useRef(false);

  const copy = async () => {
    if (copying.current) return;
    copying.current = true;
    // A screen reader says a line again only when it was gone in between.
    setOutcome(undefined);
    try {
      await navigator.clipboard.writeText(await commands.diagnostics());
      setOutcome("copied");
    } catch {
      setOutcome("failed");
    }
    copying.current = false;
  };

  return (
    <section className="diagnostics" aria-labelledby="diagnostics">
      <h2 id="diagnostics">When something goes wrong</h2>
      <p>
        Copy what a problem report needs: the version of MC Launcher, the version of your system and
        the latest errors. Your user name is taken out of folder names.
      </p>
      <div className="diagnostics-copy">
        <Button onClick={() => void copy()}>Copy diagnostics</Button>
        <span role="status">{outcome && SAID[outcome]}</span>
      </div>
    </section>
  );
}
