import { type RefObject, useEffect, useRef, useState } from "react";
import type { SignIn } from "../core/bindings";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { RenameDialog } from "../parts/RenameDialog";
import { Tab, Tabs } from "../parts/Tabs";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, goTo, goToLogs, type InstancePart, nameThePart, useInstancePart, useShownWorld } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { goingFor } from "../tasks/going";
import { lastEnding, useTasks } from "../tasks/useTasks";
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
import { InstanceWorlds } from "./InstanceWorlds";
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

/** One instance. Its tabs come with their stories. So far there are Mods, Resource packs, Shader packs, Worlds, Settings with the Java options behind them, and the logs in the More menu. */
export function InstanceScreen({ id, signIn, heading }: Props) {
  const tasks = useTasks();
  const named = useInstancePart();
  const shownWorld = useShownWorld();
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
  const [asked, setAsked] = useState<"rename" | "duplicate" | "delete">();
  const answers = instance && {
    instance,
    onClose: () => setAsked(undefined),
    // The copy appears there and opens, and the deleted one is there no more.
    onDone: () => goTo("instances"),
  };
  const linkTo = (to: InstancePart) => ({ href: addressOfInstance(id, to), isOpen: part === to, onClick: openHere });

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
        {instance && (
          <MoreMenu
            groups={[
              [{ name: say("instance.logs"), onChoose: () => goToLogs(id) }],
              [
                { name: say("rename.menu"), onChoose: () => setAsked("rename") },
                { name: say("duplicate.menu"), onChoose: () => setAsked("duplicate") },
              ],
            ]}
            danger={[{ name: say("delete.menu"), onChoose: () => setAsked("delete") }]}
          />
        )}
      </ScreenHead>
      {!instance && <Problem>{problem || refused}</Problem>}
      {stop.question}
      {instance && answers && (
        <>
          <SignInNotice signIn={signIn} from={{ id, part }} />
          <Tabs label={say("instance.parts")}>
            <Tab {...linkTo("mods")} name={say("instance-mods.title")} count={instance.mods} />
            <Tab {...linkTo("resource-packs")} name={say("instance-packs.title")} count={instance.resourcePacks} />
            <Tab {...linkTo("shader-packs")} name={say("instance-shaders.title")} count={instance.shaderPacks} />
            <Tab {...linkTo("worlds")} name={say("instance-worlds.title")} count={instance.worlds} />
            <Tab {...linkTo("settings")} isOpen={part === "settings" || part === "java"} name={say("instance.settings")} />
            {/* They open from the menu, and have a tab as long as they are open. */}
            {part === "logs" && <Tab {...linkTo("logs")} name={say("instance.logs")} />}
          </Tabs>
          {/* Below the tabs, which stay where they are for the next press. */}
          <Problem>{problem || refused}</Problem>
          {asked === "rename" && <RenameDialog name={instance.name} rename={(data) => ask({ type: "name", data }, () => true)} onClose={answers.onClose} />}
          {asked === "duplicate" && <DuplicateDialog {...answers} />}
          {asked === "delete" && <DeleteDialog {...answers} />}
          {part === "logs" ? (
            <InstanceLogs id={id} hasMods={!!instance.loader && instance.mods > 0} signIn={signIn} play={play} onRemoved={() => setRemovals((before) => before + 1)} />
          ) : part === "mods" && !instance.loader ? (
            <NoFabric instance={instance} tasks={tasks} ask={ask} isInQuestion={asked !== undefined || !!stop.question} onAdd={() => setOffered(true)} />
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
            <InstancePacks
              key="resource"
              id={id}
              name={instance.name}
              kind="resource"
              tasks={tasks}
              game={game}
              isOrdered={!instance.packInGame}
              version={instance.game.version}
              hasLoader={!!instance.loader}
              mods={instance.mods}
              count={instance.resourcePacks}
              onRemoved={() => setRemovals((before) => before + 1)}
            />
          ) : part === "shader-packs" ? (
            <InstancePacks
              key="shader"
              id={id}
              name={instance.name}
              kind="shader"
              tasks={tasks}
              game={game}
              isOrdered={false}
              version={instance.game.version}
              hasLoader={!!instance.loader}
              mods={instance.mods}
              count={instance.shaderPacks}
              onRemoved={() => setRemovals((before) => before + 1)}
            />
          ) : part === "worlds" ? (
            <InstanceWorlds id={id} tasks={tasks} since={game?.since} count={instance.worlds} folder={shownWorld} />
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
