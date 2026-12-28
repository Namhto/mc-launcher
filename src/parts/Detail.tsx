import { say } from "../text/say";
import { Button } from "./Button";
import "./detail.css";
import { Row } from "./Rows";
import { useCopy } from "./useCopy";

interface Props {
  /** What the value is, in plain words: "Player ID". */
  name: string;
  /** While it is empty there is nothing to show, and the row is not there. */
  value: string;
}

/**
 * A folder path, the name of a build, an ID or a hash, as a row with a button that copies it. A screen
 * shows such a value only in its details: a More options section or a screen of details.
 */
export function Detail({ name, value }: Props) {
  const { copy, said } = useCopy(() => value, value);
  if (value === "") return null;

  // A path that is too long loses its middle, so that its beginning and its last folder can be read.
  const end = Math.max(value.lastIndexOf("\\"), value.lastIndexOf("/"), 0);
  return (
    <Row
      name={name}
      line={
        <span className="detail-value" title={value}>
          <span>{value.slice(0, end)}</span>
          <span>{value.slice(end)}</span>
        </span>
      }
    >
      <span role="status">{said}</span>
      <Button aria-label={say("copy.which", { name })} onClick={copy}>
        {say("copy.button")}
      </Button>
    </Row>
  );
}
