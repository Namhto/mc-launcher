import { type RefObject, useEffect, useRef, useState } from "react";
import type { Instance, RunningGame, SignIn, Task, UnusableInstance } from "../core/bindings";
import { RunsFor } from "../launch/Running";
import { useGames } from "../launch/useGames";
import { hasBroken, useLaunch } from "../launch/useLaunch";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, NEW_INSTANCE } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { isGoing } from "../tasks/going";
import { lastEnding, useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import { Block } from "./Block";
import "./instances.css";
import { DeleteDialog } from "./InstanceDialogs";
import { kindOf } from "./kindOf";
import { canPlay, PlayButton, SignInNotice, Tags, usePlay } from "./play";
import { played } from "./played";
import { useInstances } from "./useInstances";

type Shown = "all" | "fabric" | "vanilla";

/** The main screen: a card for each instance. */
export function InstancesScreen({ signIn, heading }: { signIn: SignIn | undefined; heading: RefObject<HTMLHeadingElement | null> }) {
  const tasks = useTasks();
  const games = useGames();
  // A task that ends may have brought the game of an instance.
  const { instances, problem, lookAgain } = useInstances(lastEnding(tasks));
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

  const all = instances?.all ?? [];
  const unusable = instances?.unusable ?? [];
  const count = all.length + unusable.length;
  // While nobody knows, or the folders cannot be read, the screen counts nothing. The player can still
  // begin one.
  const isEmpty = instances !== undefined && count === 0;
  const hasSome = count > 0;
  const fabric = all.filter(({ loader }) => loader);
  const vanilla = all.filter(({ loader }) => !loader);

  const fits = (text: string) => text.toLowerCase().includes(typed.trim().toLowerCase());
  const found = { all, fabric, vanilla }[shown].filter((instance) => fits(instance.name));
  // Nobody knows what these are, so they are among all of them only.
  const foundUnusable = shown === "all" ? unusable.filter(({ id }) => fits(id)) : [];

  /** How the task of an instance stands, while there is one in the tray. */
  const taskOf = (id: string) => tasks.findLast(({ instance }) => instance?.id === id);

  const newInstance = (
    <ButtonLink primary={isEmpty} href={addressOf(NEW_INSTANCE)} onClick={openHere}>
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
        line={hasSome ? say("instances.line", { count }) : line && say(line)}
        heading={heading}
      >
        {!isEmpty && (
          <div className="instances-tools">
            {hasSome && (
              <label className="instances-search">
                <Icon size={16}>
                  <circle cx="11" cy="11" r="7" />
                  <path d="m20 20-3.5-3.5" />
                </Icon>
                <input
                  type="search"
                  ref={search}
                  aria-label={say("instances.search")}
                  placeholder={say("instances.search")}
                  value={typed}
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(event) => setTyped(event.target.value)}
                />
              </label>
            )}
            {newInstance}
          </div>
        )}
      </ScreenHead>
      <Problem>{problem}</Problem>
      {hasSome && <SignInNotice signIn={signIn} />}
      {hasSome && (
        <div className="instances-bar">
          <div role="group" aria-label={say("instances.show")}>
            {(["all", "fabric", "vanilla"] as const).map((each) => (
              <button
                key={each}
                type="button"
                className="instances-filter"
                aria-pressed={shown === each}
                onClick={() => setShown(each)}
              >
                {each === "all"
                  ? say("instances.show.all", { count })
                  : each === "fabric"
                    ? say("instances.show.fabric", { count: fabric.length })
                    : say("instances.show.vanilla", { count: vanilla.length })}
              </button>
            ))}
          </div>
          <span>{say("instances.order")}</span>
        </div>
      )}
      {found.length + foundUnusable.length > 0 ? (
        <ul className="instances">
          {found.map((instance) => (
            <Card
              key={instance.id}
              instance={instance}
              task={taskOf(instance.id)}
              game={games.find((game) => game.instance === instance.id)}
              isAllowed={canPlay(signIn)}
            />
          ))}
          {foundUnusable.map((instance) => (
            <UnusableCard
              key={instance.id}
              instance={instance}
              onGone={() => {
                deleted.current = instance.id;
                lookAgain();
              }}
            />
          ))}
        </ul>
      ) : (
        instances && (
          <div className="not-here-yet">
            <Icon size={26}>{drawing}</Icon>
            <p>{say(isEmpty ? "instances.none" : "instances.no-match")}</p>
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
        )
      )}
    </>
  );
}

interface About {
  /** What it is and what is in it. */
  facts: string[];
  /** How it stands. */
  state: string;
  /** Something went wrong, and the player can do something about it. */
  needsYou?: boolean;
}

/** What there is to say of an instance. */
function about(instance: Instance, task: Task | undefined, isBroken: boolean): About {
  const { game, loader, worlds, mods, installed, lastPlayed } = instance;
  const kind = kindOf(game) ? [kindOf(game)] : [];
  const counted = [
    ...(loader ? [mods ? say("instances.mods", { count: mods }) : say("instances.no-mods")] : []),
    worlds ? say("instances.worlds", { count: worlds }) : say("instances.no-worlds"),
  ];
  const notStarted = task?.instance?.work === "launch" && task.state.type === "failed";
  if (!installed) {
    const facts = [...kind, say("instances.not-installed"), ...(worlds + mods > 0 ? counted : [])];
    if (notStarted) return { facts, state: say("instances.not-started"), needsYou: true };
    if (task?.state.type === "failed") return { facts, state: say("instances.not-got"), needsYou: true };
    return { facts, state: say(task && isGoing(task) ? "instances.getting-it" : "instances.gets-it-first") };
  }
  const facts = [...kind, ...counted];
  if (task?.instance?.work === "verify" && isGoing(task)) return { facts, state: say("instances.being-checked") };
  if (notStarted) return { facts, state: say("instances.not-started"), needsYou: true };
  if (isBroken) return { facts, state: say("instances.broke"), needsYou: true };
  return { facts, state: lastPlayed == null ? say("instances.ready") : played(lastPlayed) };
}

interface CardProps {
  instance: Instance;
  task: Task | undefined;
  /** Its game, while it runs. */
  game: RunningGame | undefined;
  isAllowed: boolean;
}

function Card({ instance, task, game, isAllowed }: CardProps) {
  const { id, name } = instance;
  const { facts, state, needsYou } = about(instance, task, hasBroken(useLaunch(id)));
  const { refused, play } = usePlay(id, isAllowed);

  return (
    <li className={game ? "instance instance-running" : "instance"}>
      <div className="instance-head">
        <Block id={id} />
        <div>
          <h2>
            <a href={addressOfInstance(id)} onClick={openHere}>
              <span>{name}</span>
            </a>
          </h2>
          <Tags {...instance} />
        </div>
      </div>
      <div className="instance-about">
        <p>{facts.join(" · ")}</p>
        {game ? <RunsFor game={game} /> : <p className={needsYou ? "instance-needs-you" : undefined}>{state}</p>}
      </div>
      <Problem>{refused}</Problem>
      <div className="instance-actions">
        <PlayButton
          name={name}
          game={game}
          task={task && isGoing(task) ? task : undefined}
          isAllowed={isAllowed}
          play={play}
        />
        <ButtonLink
          href={addressOfInstance(id)}
          aria-label={say("instances.manage-which", { name })}
          onClick={openHere}
        >
          {say("instances.manage")}
        </ButtonLink>
      </div>
    </li>
  );
}

/** Of this one only the name of its folder is known. */
function UnusableCard({ instance, onGone }: { instance: UnusableInstance; onGone: () => void }) {
  const { id, problem } = instance;
  const [isAsked, setAsked] = useState(false);
  return (
    <li className="instance instance-unusable">
      <h2>{id}</h2>
      <p>{problem.message}</p>
      <div className="instance-actions">
        <Button danger aria-label={say("instances.delete-which", { name: id })} onClick={() => setAsked(true)}>
          {say("delete.menu")}
        </Button>
      </div>
      {isAsked && (
        <DeleteDialog
          instance={{ ...instance, name: id }}
          onClose={() => setAsked(false)}
          onDone={() => {
            // The folders may not be readable now, and then the card stays.
            setAsked(false);
            onGone();
          }}
        />
      )}
    </li>
  );
}
