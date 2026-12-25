import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";
import "./diagnostics.css";

/** Puts on the clipboard what a report of a problem needs. The core says what that is. */
export function Diagnostics() {
  const { copy, said } = useCopy(() => commands.diagnostics());

  return (
    <section className="diagnostics" aria-labelledby="diagnostics">
      <h2 id="diagnostics">{say("diagnostics.title")}</h2>
      <p>{say("diagnostics.line")}</p>
      <div className="diagnostics-copy">
        <Button onClick={copy}>{say("diagnostics.copy")}</Button>
        <span role="status">{said}</span>
      </div>
    </section>
  );
}
