import { useState } from "react";
import { commands } from "../core/bindings";
import { Button } from "../parts/Button";
import { Row } from "../parts/Rows";
import { say } from "../text/say";

/** The way to the file of the launcher log. No screen shows what is in it. */
export function LauncherLog() {
  const [problem, setProblem] = useState("");
  const open = async () => {
    setProblem("");
    const answer = await commands.showLauncherLog();
    if (answer.status === "error") setProblem(answer.error.message);
  };
  return (
    <Row name={say("launcher-log.title")} line={say("launcher-log.line")} problem={problem}>
      <Button onClick={() => void open()}>{say("log.folder")}</Button>
    </Row>
  );
}
