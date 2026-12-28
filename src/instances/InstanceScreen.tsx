import { type RefObject, useEffect, useState } from "react";
import type { SignIn } from "../core/bindings";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, goTo, goToLogs, useInstancePart } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { goingFor } from "../tasks/going";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import { Block } from "./Block";
import "./instanceScreen.css";
import { DeleteDialog, DuplicateDialog } from "./InstanceDialogs";
import { InstanceLogs } from "../launch/InstanceLogs";
import { RunsSince, StopDialog } from "../launch/Running";
import { useGames } from "../launch/useGames";
import { InstanceSettings } from "./InstanceSettings";
import "./instances.css";
import { canPlay, PlayButton, SignInNotice, Tags, usePlay } from "./play";
import { useInstance } from "./useInstance";

interface Props {
  id: string;
  signIn: SignIn | undefined;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** One instance. Its tabs come with their stories. So far there are Settings, and the logs in the More menu. */
export function InstanceScreen({ id, signIn, heading }: Props) {
  const tasks = useTasks();
  const part = useInstancePart();
  const { instance, problem, change } = useInstance(id, lastEnding(tasks));
  const game = useGames().find((one) => one.instance === id);
  const isAllowed = canPlay(signIn);
  const { refused, play } = usePlay(id, isAllowed);

  /** Which question is open. */
  const [asked, setAsked] = useState<"duplicate" | "delete" | "stop">();
  // The game has ended, by itself or because the player stopped it. The question must not come back with the
  // next one, and an Enter that was meant for it must not start the game: the button behind it has become Play.
  const [unanswered, setUnanswered] = useState(0);
  if (asked === "stop" && !game) {
    setAsked(undefined);
    setUnanswered(unanswered + 1);
  }
  useEffect(() => {
    if (unanswered) heading.current?.focus();
  }, [unanswered, heading]);
  const answers = instance && {
    instance,
    onClose: () => setAsked(undefined),
    // The copy appears there, and the deleted one is there no more.
    onDone: () => goTo("instances"),
  };

  return (
    <>
      <ScreenHead
        name={instance?.name ?? id}
        from={{ name: say(ABOUT.instances.name), address: addressOf("instances") }}
        picture={<Block colour={instance?.colour} size={52} />}
        tags={instance && <Tags {...instance} withKind />}
        heading={heading}
      >
        {instance && game && <RunsSince game={game} />}
        {instance && (
          <PlayButton
            key="play"
            name={instance.name}
            game={game}
            onStop={() => setAsked("stop")}
            task={goingFor(tasks, id)}
            isInLogs={part === "logs"}
            isAllowed={isAllowed}
            play={play}
          />
        )}
      </ScreenHead>
      <Problem>{problem || refused}</Problem>
      {asked === "stop" && game && <StopDialog game={game} onClose={() => setAsked(undefined)} />}
      {instance && answers && (
        <>
          <SignInNotice signIn={signIn} />
          <nav className="tabs" aria-label={say("instance.parts")}>
            <a href={addressOfInstance(id)} aria-current={part === "settings" ? "page" : undefined} onClick={openHere}>
              {say("instance.settings")}
            </a>
            <MoreMenu
              tab
              open={part === "logs" ? say("instance.logs") : undefined}
              groups={[
                [{ name: say("instance.logs"), onChoose: () => goToLogs(id) }],
                [{ name: say("duplicate.menu"), onChoose: () => setAsked("duplicate") }],
              ]}
              danger={[{ name: say("delete.menu"), onChoose: () => setAsked("delete") }]}
            />
          </nav>
          {asked === "duplicate" && <DuplicateDialog {...answers} />}
          {asked === "delete" && <DeleteDialog {...answers} />}
          {part === "logs" ? (
            <InstanceLogs id={id} signIn={signIn} play={play} />
          ) : (
            <InstanceSettings instance={instance} tasks={tasks} change={change} />
          )}
        </>
      )}
    </>
  );
}
