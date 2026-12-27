import type { Ref } from "react";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { addressOf } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { useInstances } from "./useInstances";

/** One instance. So far it says which one it is; its tabs come with their stories, Settings first (E5-4). */
export function InstanceScreen({ id, heading }: { id: string; heading: Ref<HTMLHeadingElement> }) {
  const { instances, problem } = useInstances();
  const { name, drawing } = ABOUT.instances;
  const instance = instances?.all.find((one) => one.id === id);
  const isGone = instances && !instance;

  return (
    <>
      <ScreenHead name={instance?.name ?? id} from={{ name: say(name), address: addressOf("instances") }} heading={heading} />
      <Problem>{problem || (isGone && say("instance.gone"))}</Problem>
      {instance && (
        <div className="not-here-yet">
          <Icon size={26}>{drawing}</Icon>
          <p>{say("instance.later")}</p>
        </div>
      )}
    </>
  );
}
