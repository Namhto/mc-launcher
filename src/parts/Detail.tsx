import { say } from "../text/say";
import { Button } from "./Button";
import "./detail.css";
import { useCopy } from "./useCopy";

interface Props {
  /** What the value is, in plain words: "Player ID". */
  name: string;
  /** While it is empty there is nothing to show, and the row is not there. */
  value: string;
}

/**
 * A folder path, the name of a build, an ID or a hash, with a button that copies it. A screen shows
 * such a value only in its details: a More options section, a details column or a screen of details.
 */
export function Detail({ name, value }: Props) {
  const { copy, said } = useCopy(() => value, value);
  if (value === "") return null;

  return (
    <div className="detail">
      <div className="detail-row">
        <span className="detail-name">{name}</span>
        <span className="detail-value">{value}</span>
        <Button aria-label={say("copy.which", { name })} onClick={copy}>
          {say("copy.button")}
        </Button>
      </div>
      <div role="status">{said}</div>
    </div>
  );
}
