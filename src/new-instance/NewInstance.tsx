import { useRef, useState } from "react";
import { Button } from "../parts/Button";
import { Problem } from "../parts/Problem";
import { day } from "../text/day";
import { say } from "../text/say";
import "./newInstance.css";
import { useVersions } from "./useVersions";
import { VersionChoice } from "./VersionChoice";

/** What there is to say about the list of versions. Nothing while all is as it should be. */
function news({ versions, problem, asking, askedAgain }: ReturnType<typeof useVersions>) {
  if (asking) return say("versions.asking");
  // Without any list it is a problem, and stands at the top.
  if (problem) return versions && `${problem.message} ${say("versions.updated", { day: day(versions.updated) })}`;
  return askedAgain && say("versions.up-to-date");
}

/** Where an instance begins. A story that brings another choice adds it here. */
export function NewInstance() {
  const list = useVersions();
  const { versions, problem, asking, askAgain } = list;
  /** Nothing means the latest release, also when a newer list names another one. */
  const [version, setVersion] = useState<string>();
  const line = useRef<HTMLParagraphElement>(null);

  return (
    <>
      <Problem>{!versions && !asking && problem?.message}</Problem>
      <div className="versions-news">
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status" ref={line} tabIndex={-1}>
          {news(list)}
        </p>
        {problem && !asking && (
          <Button
            onClick={() => {
              // The button goes away, and the answer comes in the line.
              line.current?.focus();
              askAgain();
            }}
          >
            {say("versions.try-again")}
          </Button>
        )}
      </div>
      {versions && <VersionChoice versions={versions} value={version} onChange={setVersion} />}
    </>
  );
}
