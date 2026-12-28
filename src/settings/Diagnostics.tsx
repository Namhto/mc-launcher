import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import { Row } from "../parts/Rows";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";

/** Puts on the clipboard what a report of a problem needs. The core says what that is. */
export function Diagnostics() {
  const { copy, said } = useCopy(() => commands.diagnostics());

  return (
    <Row name={say("diagnostics.title")} line={say("diagnostics.line")}>
      <span role="status">{said}</span>
      <Button onClick={copy}>{say("diagnostics.copy")}</Button>
    </Row>
  );
}
