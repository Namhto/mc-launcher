import { say } from "../text/say";
import { Button } from "./Button";
import "./detail.css";
import { useCopy } from "./useCopy";

interface Props {
  /** What the value is, in plain words: "Player ID". */
  name: string;
  value: string;
}

/**
 * A folder path, the name of a build, an ID or a hash, with a button that copies it. A screen shows
 * such a value only in its details: a More options section, a details column or a screen of details.
 */
export function Detail({ name, value }: Props) {
  const { copy, said } = useCopy(() => value);

  return (
    <div className="detail">
      <span className="detail-name">{name}</span>
      <span className="detail-rest">
        <span role="status">{said}</span>
        <span className="detail-value">{value}</span>
        <Button aria-label={say("copy.which", { name })} onClick={copy}>
          {say("copy.button")}
        </Button>
      </span>
    </div>
  );
}
