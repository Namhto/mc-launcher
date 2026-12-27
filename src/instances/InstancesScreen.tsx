import type { Ref } from "react";
import type { Instance, UnusableInstance } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, NEW_INSTANCE } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import "./instances.css";
import { useInstances } from "./useInstances";

/** The main screen: a card for each instance. */
export function InstancesScreen({ heading }: { heading: Ref<HTMLHeadingElement> }) {
  const { instances, problem } = useInstances();
  const { name, line, drawing } = ABOUT.instances;
  const all = instances?.all ?? [];
  const unusable = instances?.unusable ?? [];
  const isEmpty = all.length + unusable.length === 0;

  const newInstance = (
    <ButtonLink primary={isEmpty} href={addressOf(NEW_INSTANCE)} onClick={openHere}>
      {say("new-instance.title")}
    </ButtonLink>
  );
  return (
    <>
      <ScreenHead name={name} line={line} heading={heading}>
        {!isEmpty && newInstance}
      </ScreenHead>
      <Problem>{problem}</Problem>
      {!isEmpty ? (
        <ul className="instances">
          {all.map((instance) => (
            <Card key={instance.id} {...instance} />
          ))}
          {unusable.map((instance) => (
            <UnusableCard key={instance.id} {...instance} />
          ))}
        </ul>
      ) : (
        instances && (
          <div className="not-here-yet">
            <Icon size={26}>{drawing}</Icon>
            <p>{say("instances.none")}</p>
            {newInstance}
          </div>
        )
      )}
    </>
  );
}

function Card({ name, game }: Instance) {
  return (
    <li className="instance">
      <h2>{name}</h2>
      <div className="instance-tags">
        <span className="instance-version">{game.version}</span>
        <span className="instance-loader">{say("instances.vanilla")}</span>
      </div>
    </li>
  );
}

/** Of this one only the name of its folder is known. */
function UnusableCard({ id, problem }: UnusableInstance) {
  return (
    <li className="instance instance-unusable">
      <h2>{id}</h2>
      <p>{problem.message}</p>
    </li>
  );
}
