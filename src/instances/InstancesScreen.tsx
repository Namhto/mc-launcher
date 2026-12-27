import { type Ref, useRef, useState } from "react";
import { commands, type Instance, type SignIn, type Task, type UnusableInstance } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfInstance, NEW_INSTANCE, SIGN_IN } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { useTasks } from "../tasks/useTasks";
import { say } from "../text/say";
import { Block } from "./Block";
import "./instances.css";
import { played } from "./played";
import { useInstances } from "./useInstances";

type Shown = "all" | "fabric" | "vanilla";
type TaskKind = Task["state"]["type"] | undefined;

/** The sentence that says why nobody can play now. Every Play button names it. */
const WHY_NOT = "why-no-play";

/** The main screen: a card for each instance. */
export function InstancesScreen({ signIn, heading }: { signIn: SignIn | undefined; heading: Ref<HTMLHeadingElement> }) {
  const tasks = useTasks();
  // A task that ends may have brought the game of an instance. The core numbers the endings.
  const { instances, problem } = useInstances(Math.max(0, ...tasks.map((task) => task.ending ?? 0)));
  const [shown, setShown] = useState<Shown>("all");
  const [typed, setTyped] = useState("");
  const search = useRef<HTMLInputElement>(null);
  const { name, line, drawing } = ABOUT.instances;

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
  const taskOf = (id: string) => tasks.findLast(({ instance }) => instance === id)?.state.type;
  const isSignedIn = signIn?.type === "signedIn";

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
      {hasSome && signIn && !isSignedIn && (
        <div className="instances-notice">
          <p id={WHY_NOT}>{say("instances.sign-in-to-play")}</p>
          <ButtonLink href={addressOf(SIGN_IN)} onClick={openHere}>
            {say("instances.sign-in")}
          </ButtonLink>
        </div>
      )}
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
            <Card key={instance.id} instance={instance} task={taskOf(instance.id)} canPlay={isSignedIn} />
          ))}
          {foundUnusable.map((instance) => (
            <UnusableCard key={instance.id} {...instance} />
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

/** What there is to say of an instance: what it is and what is in it, and how it stands. */
function about({ game, loader, worlds, mods, installed, lastPlayed }: Instance, task: TaskKind): [string[], string] {
  const kind = {
    release: [],
    snapshot: [say("versions.kind.snapshot")],
    old: [say("versions.kind.old")],
  }[game.type];
  const counted = [
    ...(loader ? [mods ? say("instances.mods", { count: mods }) : say("instances.no-mods")] : []),
    worlds ? say("instances.worlds", { count: worlds }) : say("instances.no-worlds"),
  ];
  if (!installed) {
    const facts = [...kind, say("instances.not-installed"), ...(worlds + mods > 0 ? counted : [])];
    if (task === "failed") return [facts, say("instances.not-got")];
    return [facts, say(task === "running" ? "instances.getting-it" : "instances.gets-it-first")];
  }
  return [[...kind, ...counted], lastPlayed == null ? say("instances.ready") : played(lastPlayed)];
}

function Card({ instance, task, canPlay }: { instance: Instance; task: TaskKind; canPlay: boolean }) {
  const { id, name, game, loader } = instance;
  const [facts, state] = about(instance, task);
  const needsYou = !instance.installed && task === "failed";
  /** Why the last press on Play did nothing. */
  const [refused, setRefused] = useState("");
  const play = async () => {
    if (!canPlay) return;
    const answer = await commands.play(id);
    setRefused(answer.status === "ok" ? "" : answer.error.message);
  };

  return (
    <li className="instance">
      <div className="instance-head">
        <Block id={id} />
        <div>
          <h2>
            <a href={addressOfInstance(id)} onClick={openHere}>
              <span>{name}</span>
            </a>
          </h2>
          <div className="instance-tags">
            <span className="instance-version">{game.version}</span>{" "}
            <span className={loader ? "instance-loader instance-fabric" : "instance-loader"}>
              {say(loader ? "instances.fabric" : "instances.vanilla")}
            </span>
          </div>
        </div>
      </div>
      <div className="instance-about">
        <p>{facts.join(" · ")}</p>
        <p className={needsYou ? "instance-needs-you" : undefined}>{state}</p>
      </div>
      <Problem>{refused}</Problem>
      <div className="instance-actions">
        <Button
          primary
          aria-label={say("instances.play-which", { name })}
          aria-disabled={!canPlay}
          aria-describedby={canPlay ? undefined : WHY_NOT}
          onClick={() => void play()}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M6 3v18l15-9L6 3Z" fill="currentColor" />
          </svg>
          {say("instances.play")}
        </Button>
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
function UnusableCard({ id, problem }: UnusableInstance) {
  return (
    <li className="instance instance-unusable">
      <h2>{id}</h2>
      <p>{problem.message}</p>
    </li>
  );
}
