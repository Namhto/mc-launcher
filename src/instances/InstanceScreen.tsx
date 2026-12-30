import { type RefObject, useEffect, useRef, useState } from "react";
import type { SignIn } from "../core/bindings";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, goTo, goToLogs, type InstancePart, nameThePart, useInstancePart } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { goingFor } from "../tasks/going";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { number } from "../text/number";
import { say } from "../text/say";
import { Block } from "./Block";
import "./instanceScreen.css";
import { DeleteDialog, DuplicateDialog } from "./InstanceDialogs";
import { InstanceLogs } from "../launch/InstanceLogs";
import { RunsSince, useStop } from "../launch/Running";
import { useGames } from "../launch/useGames";
import { InstanceMods } from "./InstanceMods";
import { InstancePacks } from "./InstancePacks";
import { InstanceSettings } from "./InstanceSettings";
import { JavaOptions } from "./JavaOptions";
import "./instances.css";
import { NoFabric } from "./NoFabric";
import { canPlay, PlayButton, SignInNotice, Tags, usePlay } from "./play";
import { useInstance } from "./useInstance";

interface Props {
  id: string;
  signIn: SignIn | undefined;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** One instance. Its tabs come with their stories. So far there are Mods, Resource packs, Settings with the Java options behind them, and the logs in the More menu. */
export function InstanceScreen({ id, signIn, heading }: Props) {
  const tasks = useTasks();
  const named = useInstancePart();
  const games = useGames();
  const game = games.find((one) => one.instance === id);
  /** How often mods were removed here. The tab says how many there are. */
  const [removals, setRemovals] = useState(0);
  const { instance, problem, change, ask } = useInstance(id, `${lastEnding(tasks)} ${removals} ${game?.since}`);
  // A Vanilla instance loads no mods, so its settings say more.
  const suits = instance && (instance.loader ? "mods" : "settings");
  const part = named ?? suits;
  // Else the player would be taken to the mods the moment they add Fabric in the settings.
  useEffect(() => {
    if (!named && suits) nameThePart(id, suits);
  }, [id, named, suits]);
  // The link that leads back from the Java options goes with them.
  const before = useRef(part);
  useEffect(() => {
    if (before.current === "java" && document.activeElement === document.body) heading.current?.focus();
    before.current = part;
  }, [part, heading]);
  /** Whether the player has pressed the button in the Mods tab that adds Fabric. */
  const [isOffered, setOffered] = useState(false);
  // The mods that take the place of the button get the keyboard, and not the tab when it is opened later.
  useEffect(() => () => setOffered(false), [part]);
  const stop = useStop(games, heading);
  const isAllowed = canPlay(signIn);
  const { refused, play } = usePlay(id, isAllowed);

  const task = goingFor(tasks, id);
  /** From the test of the Java options, when nothing else goes on. The logs show what comes of it. */
  const startWithout = () => {
    goToLogs(id);
    void play({ withoutOptions: true });
  };

  /** Which question is open. */
  const [asked, setAsked] = useState<"duplicate" | "delete">();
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
            onStop={() => stop.ask(id)}
            task={task}
            isInLogs={part === "logs"}
            isAllowed={isAllowed}
            play={play}
          />
        )}
      </ScreenHead>
      <Problem>{problem || refused}</Problem>
      {stop.question}
      {instance && answers && (
        <>
          <SignInNotice signIn={signIn} />
          <nav className="tabs" aria-label={say("instance.parts")}>
            <CountedTab id={id} to="mods" open={part} name={say("instance-mods.title")} count={instance.mods} />
            <CountedTab id={id} to="resource-packs" open={part} name={say("instance-packs.title")} count={instance.resourcePacks} />
            <a href={addressOfInstance(id, "settings")} aria-current={part === "settings" || part === "java" ? "page" : undefined} onClick={openHere}>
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
            <InstanceLogs id={id} signIn={signIn} play={play} onRemoved={() => setRemovals((before) => before + 1)} />
          ) : part === "mods" && !instance.loader ? (
            <NoFabric instance={instance} ask={ask} isInQuestion={asked !== undefined || !!stop.question} onAdd={() => setOffered(true)} />
          ) : part === "mods" ? (
            <InstanceMods
              id={id}
              name={instance.name}
              tasks={tasks}
              game={game}
              count={instance.mods}
              takesKeyboard={isOffered}
              onRemoved={() => setRemovals((before) => before + 1)}
            />
          ) : part === "resource-packs" ? (
            <InstancePacks id={id} tasks={tasks} count={instance.resourcePacks} />
          ) : part === "java" ? (
            <JavaOptions instance={instance} ask={ask} startWithout={isAllowed && !game && !task ? startWithout : undefined} />
          ) : (
            <InstanceSettings instance={instance} tasks={tasks} change={change} ask={ask} />
          )}
        </>
      )}
    </>
  );
}

interface CountedTabProps {
  id: string;
  to: InstancePart;
  /** What is open now. */
  open: InstancePart | undefined;
  name: string;
  count: number;
}

/** A tab that says how many things are in it. */
const CountedTab = ({ id, to, open, name, count }: CountedTabProps) => (
  <a href={addressOfInstance(id, to)} aria-current={open === to ? "page" : undefined} onClick={openHere}>
    {name}
    {count > 0 && (
      <>
        {" "}
        <span className="tab-count">{number(count)}</span>
      </>
    )}
  </a>
);
