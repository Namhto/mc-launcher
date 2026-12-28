import type { Stage } from "../core/bindings";
import { say } from "../text/say";
import { Icon } from "./Icon";
import "./modLooks.css";

/** Stands before the name of a mod. */
export const ModPicture = () => (
  <span className="mod-picture">
    <Icon size={20}>
      <path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" />
      <path d="m4 7 8 4 8-4M12 11v10" />
    </Icon>
  </span>
);

/** The name of a mod on one line, and behind it how finished its build is when it is no release. */
export const ModName = ({ name, stage }: { name: string; stage?: Stage | null }) => (
  <span className="mod-name">
    <span className="row-name-short" title={name}>
      {name}
    </span>
    {stage && stage !== "release" && (
      <>
        {" "}
        <span className="mod-stage">{say(stage === "beta" ? "browse.stage.beta" : "browse.stage.alpha")}</span>
      </>
    )}
  </span>
);
