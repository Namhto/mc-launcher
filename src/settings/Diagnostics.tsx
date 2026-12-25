import { useRef, useState } from "react";
import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import { say, type TextKey } from "../text/say";
import "./diagnostics.css";

type Outcome = "copied" | "failed";

const SAID: Record<Outcome, TextKey> = {
  copied: "diagnostics.copied",
  failed: "diagnostics.failed",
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
      <h2 id="diagnostics">{say("diagnostics.title")}</h2>
      <p>{say("diagnostics.line")}</p>
      <div className="diagnostics-copy">
        <Button onClick={() => void copy()}>{say("diagnostics.copy")}</Button>
        <span role="status">{outcome && say(SAID[outcome])}</span>
      </div>
    </section>
  );
}
