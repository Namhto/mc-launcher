import type { Ref } from "react";
import type { SignIn } from "../core/bindings";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import { Block } from "./Block";
import "./instanceScreen.css";
import { InstanceSettings } from "./InstanceSettings";
import "./instances.css";
import { canPlay, PlayButton, SignInNotice, Tags, usePlay } from "./play";
import { useInstance } from "./useInstance";

interface Props {
  id: string;
  signIn: SignIn | undefined;
  heading: Ref<HTMLHeadingElement>;
}

/** One instance. Its tabs come with their stories, and so far there is Settings. */
export function InstanceScreen({ id, signIn, heading }: Props) {
  const tasks = useTasks();
  const { instance, problem, change } = useInstance(id, lastEnding(tasks));
  const isAllowed = canPlay(signIn);
  const { refused, play } = usePlay(id, isAllowed);

  return (
    <>
      <ScreenHead
        name={instance?.name ?? id}
        from={{ name: say(ABOUT.instances.name), address: addressOf("instances") }}
        picture={<Block id={id} size={52} />}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      >
        {instance && <PlayButton name={instance.name} isAllowed={isAllowed} play={play} />}
      </ScreenHead>
      <Problem>{problem || refused}</Problem>
      {instance && (
        <>
          <SignInNotice signIn={signIn} />
          <nav className="tabs" aria-label={say("instance.parts")}>
            <a href={addressOfInstance(id)} aria-current="page" onClick={openHere}>
              {say("instance.settings")}
            </a>
          </nav>
          <InstanceSettings instance={instance} tasks={tasks} change={change} />
        </>
      )}
    </>
  );
}
