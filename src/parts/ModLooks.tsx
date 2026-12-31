import { useState } from "react";
import type { Stage } from "../core/bindings";
import { say } from "../text/say";
import { Icon } from "./Icon";
import { type IconFor, useIcon } from "./icons";
import "./modLooks.css";

/** The icon before the name of a mod or a pack, or a plain cube when it has none. It is decoration: the name says it. */
export function ModPicture({ of }: { of: IconFor | undefined }) {
  const picture = useIcon(of);
  /** One that the window cannot draw. */
  const [broken, setBroken] = useState<string>();
  return (
    <span className="mod-picture">
      {picture && picture !== broken ? (
        <img src={picture} alt="" draggable={false} onError={() => setBroken(picture)} />
      ) : (
        <Icon size={20}>
          <path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" />
          <path d="m4 7 8 4 8-4M12 11v10" />
        </Icon>
      )}
    </span>
  );
}

/** The name of a mod on one line, and behind it how finished its build is when it is no release. */
export const ModName = ({ name, stage }: { name: string; stage?: Stage | null }) => (
  <span className="mod-name">
    <span className="row-name-short" title={name}>
      {name}
    </span>
    {stage && stage !== "release" && (
      <>
        {" "}
        <StageTag stage={stage} />
      </>
    )}
  </span>
);

/** How finished a build is. A release has no tag. */
export const StageTag = ({ stage }: { stage: Stage }) =>
  stage !== "release" && <span className="mod-stage">{say(stage === "beta" ? "browse.stage.beta" : "browse.stage.alpha")}</span>;
