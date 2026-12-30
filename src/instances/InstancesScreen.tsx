import { Fragment, type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import { commands, type Instance, type RunningGame, type SignIn, type Task, type UnusableInstance } from "../core/bindings";
import { RunsFor, StopSign, useStop } from "../launch/Running";
import { useGames } from "../launch/useGames";
import { hasBroken, useLaunch } from "../launch/useLaunch";
import { Button, ButtonLink } from "../parts/Button";
import { Filter } from "../parts/Filter";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Group, LinkRow } from "../parts/Rows";
import { Search } from "../parts/Search";
import { useSettings } from "../settings/useSettings";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, addressOfLogs, MODDED, NEW_INSTANCE, useNewInstanceId } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { goingFor, isFetching, isForContent, isForMods } from "../tasks/going";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { say, sayAround } from "../text/say";
import { Block } from "./Block";
import "./instanceList.css";
import "./instances.css";
import { DeleteDialog } from "./InstanceDialogs";
import { kindOf } from "./kindOf";
import { LayoutSwitch } from "./LayoutSwitch";
import { canPlay, PlayButton, SignInNotice, Tags, usePlay } from "./play";
import { played } from "./played";
import { useInstances } from "./useInstances";
import { useWorldNames } from "./useWorldNames";

type Shown = "all" | "modded" | "modpack" | "preset" | "vanilla";

/** The main screen: a card or a row for each instance. */
export function InstancesScreen({ signIn, heading }: { signIn: SignIn | undefined; heading: RefObject<HTMLHeadingElement | null> }) {
  const tasks = useTasks();
  const games = useGames();
  const stop = useStop(games, heading);
  // A task that ends may have brought the game of an instance.
  const { instances, problem, lookAgain } = useInstances(lastEnding(tasks));
  const { settings, refused, change } = useSettings();
  const [shown, setShown] = useState<Shown>("all");
  const [typed, setTyped] = useState("");
  const search = useRef<HTMLInputElement>(null);
  const { name, line, drawing } = ABOUT.instances;

  /** The folder that was just deleted from its card. The card takes the keyboard with it. */
  const deleted = useRef<string>(undefined);
  useEffect(() => {
    if (!deleted.current || instances?.unusable.some(({ id }) => id === deleted.current)) return;
    deleted.current = undefined;
    // The card may go much later, when the folders can be read again. By then the player may be elsewhere.
    if (document.activeElement === document.body) heading.current?.focus();
  }, [instances, heading]);

  // Until the layout is known there would be cards for a moment.
  const isKnown = instances !== undefined && settings !== undefined;
  const isList = settings?.layout === "list";
  const all = instances?.all ?? [];
  const unusable = instances?.unusable ?? [];
  const count = all.length + unusable.length;
  /** The one that the player has just made. Its card can be far down, and the keyboard goes on from there. */
  const made = useNewInstanceId();
  const list = useRef<HTMLUListElement>(null);
  const isShown = useRef(false);
  useEffect(() => {
    if (!isKnown || !made || isShown.current) return;
    isShown.current = true;
    const names = list.current?.querySelectorAll<HTMLElement>("h2 > a") ?? [];
    const name = [...names].find((each) => each.getAttribute("href") === addressOfInstance(made));
    name?.focus({ preventScroll: true });
    name?.closest("li")?.scrollIntoView({ block: "center" });
  }, [isKnown, made]);

  // While nobody knows, or the folders cannot be read, the screen counts nothing. The player can still
  // begin one.
  const isEmpty = instances !== undefined && count === 0;
  const hasSome = count > 0;
  // Until it is played for the first time, the one of the first start has the screen alone. It stays like that
  // as long as the screen is open, so that the keyboard stays on its button when the game starts.
  const player = signIn?.type === "signedIn" ? signIn.player.name : undefined;
  const [seen, setSeen] = useState<string>();
  const first =
    player && count === 1
      ? all.find(({ id, lastPlayed }) => id === instances?.first && (lastPlayed == null || id === seen))
      : undefined;
  if (first && first.id !== seen) setSeen(first.id);
  const modded = all.filter(({ loader }) => loader);
  /** What each button shows. An instance can come from a modpack and have a preset as well. Without a loader it is Vanilla, whatever it was. */
  const shownBy: Record<Shown, Instance[]> = {
    all,
    modded,
    modpack: modded.filter(({ modpack }) => modpack),
    preset: modded.filter(({ presets }) => presets.length > 0),
    vanilla: all.filter(({ loader }) => !loader),
  };

  const wanted = typed.trim().toLowerCase();
  const fits = (text: string) => text.toLowerCase().includes(wanted);
  const areWorldsSearched = settings?.searchWorldNames ?? false;
  const worlds = useWorldNames(areWorldsSearched && wanted !== "", instances);
  /** Nobody knows yet whether a world fits. */
  const isAsked = areWorldsSearched && wanted !== "" && !worlds;
  /** The worlds that are the reason why an instance is found. */
  const worldsOf = ({ id, name }: Instance) => (!areWorldsSearched || fits(name) ? [] : (worlds?.get(id) ?? []).filter(fits));
  const found = shownBy[shown]
    .map((instance) => ({ instance, worlds: worldsOf(instance) }))
    .filter(({ instance, worlds }) => fits(instance.name) || worlds.length > 0);
  // Nobody knows what these are, so they are among all of them only.
  const foundUnusable = shown === "all" ? unusable.filter(({ id }) => fits(id)) : [];

  /** How the last task for the game of an instance stands, while there is one in the tray, and what goes on now. */
  const tasksOf = (id: string) => ({
    task: tasks.findLast((task) => task.instance?.id === id && !isForContent(task)),
    going: goingFor(tasks, id),
  });

  const One = isList ? Row : Card;
  const newInstance = (
    <ButtonLink primary={isEmpty && canPlay(signIn)} href={addressOf(NEW_INSTANCE)} onClick={openHere}>
      {!isEmpty && (
        <Icon size={16} strokeWidth={2.5}>
          <path d="M12 5v14M5 12h14" />
        </Icon>
      )}
      {say("new-instance.title")}
    </ButtonLink>
  );
  return (
    <>
      <ScreenHead
        name={say(name)}
        line={
          first && player
            ? say("instances.first.line", { name: player })
            : hasSome
              ? undefined
              : line && say(line)
        }
        heading={heading}
      >
        {!isEmpty && (
          <div className="instances-tools">
            {hasSome && !first && (
              <Search ref={search} label={say(areWorldsSearched ? "instances.search-worlds" : "instances.search")} typed={typed} onType={setTyped} />
            )}
            {newInstance}
          </div>
        )}
      </ScreenHead>
      <Problem>{problem || refused}</Problem>
      {stop.question}
      {instances && <SignInNotice signIn={signIn} />}
      {hasSome && !first && settings && (
        <div className="instances-bar">
          <Filter
            label={say("instances.show")}
            choices={[
              ["all", say("instances.show.all", { count })],
              ["modded", say("instances.show.modded", { count: modded.length })],
              ["modpack", say("instances.show.modpack", { count: shownBy.modpack.length })],
              ["preset", say("instances.show.preset", { count: shownBy.preset.length })],
              ["vanilla", say("instances.show.vanilla", { count: shownBy.vanilla.length })],
            ]}
            isPressed={(each) => each === shown}
            onPress={setShown}
          />
          <span>{say("instances.order")}</span>
          <LayoutSwitch value={settings.layout} onChange={(data) => change({ type: "layout", data })} />
        </div>
      )}
      {first ? (
        <>
          <FirstCard
            instance={first}
            {...tasksOf(first.id)}
            game={games.find((game) => game.instance === first.id)}
            onStop={stop.ask}
            heading={heading}
            isAllowed
          />
          {/* A modpack and a server come beside it with their stories (E13-2, E16-3). */}
          <Group title={say("instances.first.more")}>
            <LinkRow name={say("instances.first.mods")} line={say("instances.first.mods.line")} href={MODDED} onClick={openHere} />
          </Group>
        </>
      ) : !isKnown ? null : found.length + foundUnusable.length > 0 ? (
        <ul ref={list} className={isList ? "instance-list" : "instances"}>
          {found.map(({ instance, worlds }) => (
            <One
              key={instance.id}
              instance={instance}
              found={worlds}
              {...tasksOf(instance.id)}
              game={games.find((game) => game.instance === instance.id)}
              onStop={stop.ask}
              heading={heading}
              isAllowed={canPlay(signIn)}
              isMain={instance === all[0]}
            />
          ))}
          {foundUnusable.map((instance) => (
            <Unusable
              key={instance.id}
              instance={instance}
              isRow={isList}
              onGone={() => {
                deleted.current = instance.id;
                lookAgain();
              }}
            />
          ))}
        </ul>
      ) : isAsked ? null : (
        <div className="not-here-yet">
          <Icon size={26}>{drawing}</Icon>
          <p>{say(isEmpty ? "instances.none" : areWorldsSearched ? "instances.no-match-worlds" : "instances.no-match")}</p>
          {isEmpty ? (
            newInstance
          ) : (
            <Button
              onClick={() => {
                setShown("all");
                setTyped("");
                // The button goes away.
                search.current?.focus();
              }}
            >
              {say("instances.show-all")}
            </Button>
          )}
        </div>
      )}
    </>
  );
}

interface About {
  /** What it is and what is in it. */
  facts: ReactNode[];
  /** How it stands. */
  state: ReactNode;
  /** Something went wrong, and the player can do something about it. */
  needsYou?: boolean;
}

/** What there is to say of an instance. */
function about(instance: Instance, { task, going }: Pick<CardProps, "task" | "going">, isBroken: boolean, found: string[] = []): About {
  const { game, loader, worlds, mods, installed, lastPlayed } = instance;
  const kind = kindOf(game) ? [kindOf(game)] : [];
  const counted: ReactNode[] = [
    ...(loader ? [mods ? say("instances.mods", { count: mods }) : say("instances.no-mods")] : []),
    found.length > 0 ? (
      <FoundBy worlds={found} />
    ) : worlds ? (
      say("instances.worlds", { count: worlds })
    ) : (
      say("instances.no-worlds")
    ),
  ];
  const facts = installed ? [...kind, ...counted] : [...kind, say("instances.not-installed"), ...(worlds + mods > 0 ? counted : [])];
  // The button shows it too, and nothing can be played meanwhile.
  if (going && !isForContent(going)) {
    if (going.instance?.work === "verify") return { facts, state: say("instances.being-checked") };
    return { facts, state: say(isFetching(going) ? "instances.getting-it" : "instances.starting") };
  }
  if (task?.state.type === "failed") {
    if (task.instance?.work === "launch") return { facts, state: <WhyInLogs of={instance}>{say("instances.not-started")}</WhyInLogs>, needsYou: true };
    if (!installed) return { facts, state: say("instances.not-got"), needsYou: true };
  }
  if (installed && isBroken) return { facts, state: <WhyInLogs of={instance}>{say("instances.broke")}</WhyInLogs>, needsYou: true };
  if (installed && lastPlayed != null) return { facts, state: played(lastPlayed) };
  if (going) return { facts, state: say(isForMods(going) ? "instances.changing-mods" : "instances.adding-packs") };
  return { facts, state: say(installed ? "instances.ready" : "instances.gets-it-first") };
}

/** What went wrong, and the way to the logs, which say more. */
const WhyInLogs = ({ of: { id, name }, children }: { of: Instance; children: string }) => (
  <>
    {children}{" "}
    <a className="instance-to-logs" href={addressOfLogs(id)} aria-label={say("instances.logs-say-why-which", { name })} onClick={openHere}>
      <span>{say("instances.logs-say-why")}</span>
    </a>
  </>
);

/** The world that the search has found an instance by, and how many more there are. */
function FoundBy({ worlds: [world, ...others] }: { worlds: string[] }) {
  const [before, after] =
    others.length > 0
      ? sayAround("instances.found-worlds", "world", { count: others.length })
      : sayAround("instances.found-world", "world");
  return (
    <>
      {before}
      <span className="instance-world" title={world}>
        {world}
      </span>
      {after}
    </>
  );
}

/** Facts in one line. */
const inLine = (facts: ReactNode[]) =>
  facts.map((fact, place) => (
    <Fragment key={place}>
      {place > 0 && " · "}
      {fact}
    </Fragment>
  ));

interface CardProps {
  instance: Instance;
  /** The worlds that the search has found it by. */
  found?: string[];
  /** The last task for its game. */
  task: Task | undefined;
  /** What the button shows. */
  going: Task | undefined;
  /** Its game, while it runs. */
  game: RunningGame | undefined;
  /** Asks whether to stop it. */
  onStop: (instance: string) => void;
  /** Gets the keyboard when what has it goes away. */
  heading: RefObject<HTMLHeadingElement | null>;
  isAllowed: boolean;
  /** The one played last, or the first one of all while none was played. Its Play is the filled one. */
  isMain?: boolean;
}

function Card({ instance, found, task, going, game, onStop, heading, isAllowed, isMain }: CardProps) {
  const { id, name } = instance;
  const { facts, state, needsYou } = about(instance, { task, going }, hasBroken(useLaunch(id)), found);
  const { refused, play } = usePlay(id, isAllowed);

  return (
    <li className={game ? "instance instance-running" : "instance"}>
      <div className="instance-head">
        <Block colour={instance.colour} />
        <div>
          <h2>
            <a href={addressOfInstance(id)} title={name} onClick={openHere}>
              <span>{name}</span>
            </a>
          </h2>
          <Tags {...instance} />
        </div>
      </div>
      <div className="instance-about">
        <p>{inLine(facts)}</p>
        <p className={needsYou && !game ? "instance-needs-you" : undefined}>{game ? <RunsFor game={game} /> : state}</p>
      </div>
      <Problem>{refused}</Problem>
      <div className="instance-actions">
        <PlayButton
          name={name}
          game={game}
          task={going}
          isAllowed={isAllowed}
          isMain={isMain}
          play={play}
        />
        <ButtonLink
          href={addressOfInstance(id)}
          aria-label={say("instances.manage-which", { name })}
          onClick={openHere}
        >
          {say("instances.manage")}
        </ButtonLink>
        {game && <StopSign game={game} heading={heading} onStop={onStop} />}
      </div>
    </li>
  );
}

/** One line of the list. It leads into the instance as a whole, so it has no Manage. */
function Row({ instance, found, task, going, game, onStop, heading, isAllowed, isMain }: CardProps) {
  const { id, name, loader } = instance;
  const { facts, state, needsYou } = about(instance, { task, going }, hasBroken(useLaunch(id)), found);
  const { refused, play } = usePlay(id, isAllowed);
  const stands = game ? <RunsFor game={game} /> : <span className={needsYou ? "instance-needs-you" : undefined}>{state}</span>;

  return (
    <li className="instance-row">
      <Block colour={instance.colour} size={40} />
      <div className="instance-row-words">
        <h2>
          {/* It lies over the whole row, so its tooltip has the names of the worlds too. */}
          <a href={addressOfInstance(id)} title={[name, ...(found ?? [])].join("\n")} onClick={openHere}>
            {name}
          </a>
          <Icon size={14}>
            <path d="m9 6 6 6-6 6" />
          </Icon>
        </h2>
        <p>
          {inLine([
            <span className="instance-row-version">{instance.game.version}</span>,
            say(loader ? "instances.fabric" : "instances.vanilla"),
            ...facts,
          ])}
          <span className="instance-row-below"> · {stands}</span>
        </p>
      </div>
      {/* The same words once more, and a style shows one of the two. */}
      <div className="instance-row-state">{stands}</div>
      {/* On the left, so that a second press on Play finds the logs under the pointer and not Stop. */}
      {game && <StopSign game={game} heading={heading} onStop={onStop} />}
      <PlayButton
        name={name}
        game={game}
        task={going}
        isAllowed={isAllowed}
        isMain={isMain}
        play={play}
      />
      <Problem>{refused}</Problem>
    </li>
  );
}

/** The instance of the first start, which is all there is on the screen. The mockup "FirstStart". */
function FirstCard({ instance, task, going, game, onStop, heading, isAllowed }: CardProps) {
  const { id, name, installed, lastPlayed } = instance;
  const { refused, play } = usePlay(id, isAllowed);
  const { state, needsYou } = about(instance, { task, going }, hasBroken(useLaunch(id)));
  return (
    <div className={game ? "instance instance-first instance-running" : "instance instance-first"}>
      <Block colour={instance.colour} size={88} />
      <div className="instance-first-about">
        <h2>
          <a href={addressOfInstance(id)} onClick={openHere}>
            <span>{name}</span>
            <Icon size={16}>
              <path d="m9 6 6 6-6 6" />
            </Icon>
          </a>
        </h2>
        <Tags {...instance} />
        {!installed && <p>{say("instances.first.gets-it")}</p>}
        {game ? (
          <p>
            <RunsFor game={game} />
          </p>
        ) : needsYou ? (
          <p className="instance-needs-you">{state}</p>
        ) : (
          lastPlayed != null && <p>{state}</p>
        )}
        <Problem>{refused}</Problem>
      </div>
      <div className="instance-actions">
        {/* On the left, so that a second press on Play finds the logs under the pointer and not Stop. */}
        {game && <StopSign game={game} heading={heading} onStop={onStop} />}
        <PlayButton name={name} game={game} task={going} isAllowed={isAllowed} play={play} />
      </div>
    </div>
  );
}

interface UnusableProps {
  instance: UnusableInstance;
  /** In the list, and not among the cards. */
  isRow: boolean;
  onGone: () => void;
}

/** Of this one only the name of its folder is known. */
function Unusable({ instance, isRow, onGone }: UnusableProps) {
  const { id, problem } = instance;
  const [isAsked, setAsked] = useState(false);
  /** Why its folder did not open. */
  const [refused, setRefused] = useState("");
  const openFolder = async () => {
    setRefused("");
    const answer = await commands.showInstanceFolder(id);
    if (answer.status === "error") setRefused(answer.error.message);
  };
  const buttons = (
    <>
      <Button aria-label={say("instances.open-folder-which", { name: id })} onClick={() => void openFolder()}>
        {say("instances.open-folder")}
      </Button>
      <Button danger aria-label={say("instances.delete-which", { name: id })} onClick={() => setAsked(true)}>
        {say("delete.menu")}
      </Button>
    </>
  );
  return (
    <li className={isRow ? "instance-row" : "instance instance-unusable"}>
      {isRow ? (
        <>
          <span className="instance-row-sign">
            <Icon size={20}>
              <path d="M12 4 2.8 20h18.4ZM12 10.5v4M12 17.2v.1" />
            </Icon>
          </span>
          <div className="instance-row-words">
            <h2>
              <span title={id}>{id}</span>
            </h2>
            <p className="instance-needs-you">{problem.message}</p>
          </div>
          {buttons}
          <Problem>{refused}</Problem>
        </>
      ) : (
        <>
          <h2 title={id}>{id}</h2>
          <p>{problem.message}</p>
          <Problem>{refused}</Problem>
          <div className="instance-actions">{buttons}</div>
        </>
      )}
      {isAsked && (
        <DeleteDialog
          instance={{ ...instance, name: id }}
          onClose={() => setAsked(false)}
          onDone={() => {
            // The folders may not be readable now, and then it stays.
            setAsked(false);
            onGone();
          }}
        />
      )}
    </li>
  );
}
