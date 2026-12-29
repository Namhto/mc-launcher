import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import { Row } from "../parts/Rows";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";

async function diagnostics() {
  const answer = await commands.diagnostics();
  if (answer.status === "error") throw new Error(answer.error.message);
  return answer.data;
}

/** Puts on the clipboard what a report of a problem needs. The core says what that is. */
export function Diagnostics() {
  const { copy, said } = useCopy(diagnostics);

  return (
    <Row name={say("diagnostics.title")} line={say("diagnostics.line")} said={said}>
      <Button onClick={copy}>{say("diagnostics.copy")}</Button>
    </Row>
  );
}
