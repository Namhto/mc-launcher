import { useState } from "react";
import { commands, type Instance, type LaunchWish, type RunningGame, type SignIn, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfSignIn, goToLogs, type InstancePart, SIGN_IN } from "../shell/route";
import { inShort, openTray, whyNotBegun } from "../tasks/going";
import { say } from "../text/say";
import { kindOf } from "./kindOf";

/** The sentence that says why nobody can play now. Every Play button names it. */
const WHY_NOT = "why-no-play";

/** Whoever is signed in has a licence and a profile, and nobody else has. */
export const canPlay = (signIn: SignIn | undefined) => signIn?.type === "signedIn";

/** Says that nobody can play before they sign in, and leads there. `from` is the instance that they come back to. */
export function SignInNotice({ signIn, from }: { signIn: SignIn | undefined; from?: { id: string; part?: InstancePart } }) {
  // Before the core has said who is signed in, nothing is claimed.
  if (!signIn || canPlay(signIn)) return null;
  return (
    <div className="instances-notice">
      <p id={WHY_NOT}>{say("instances.sign-in-to-play")}</p>
      <ButtonLink primary href={from ? addressOfSignIn(from.id, from.part) : addressOf(SIGN_IN)} onClick={openHere}>
        {say("instances.sign-in")}
      </ButtonLink>
    </div>
  );
}

/** Play as such: every check counts, and the game gets all that is set. */
const PLAIN: LaunchWish = { despiteMods: false, withoutOptions: false, withoutBackup: false };

/** Plays an instance, with a wish also in spite of what a check has found. `refused` says why the last press on Play did nothing. */
export function usePlay(id: string, isAllowed: boolean) {
  const [refused, setRefused] = useState("");
  const play = async (wish: Partial<LaunchWish> = {}) => {
    if (!isAllowed) return;
    const answer = await commands.play(id, { ...PLAIN, ...wish });
    setRefused(whyNotBegun(answer));
  };
  return { refused, play };
}

interface PlayProps {
  name: string;
  /** The game of the instance, while it runs. */
  game: RunningGame | undefined;
  /** Asks whether to stop it. Without this the button of a game that runs leads to its logs. */
  onStop?: () => void;
  /** The work that goes on for the instance. The button shows it, and leads to where it is told. */
  task: Task | undefined;
  /** The logs of the instance are open, so the button of a launch leads to the tasks. */
  isInLogs?: boolean;
  isAllowed: boolean;
  /** Whether it is the filled button of the screen. In a list only one Play is. */
  isMain?: boolean;
  play: () => Promise<void>;
}

/** One button for all of it, so that it keeps the keyboard when the work or the game begins and when it ends. */
export function PlayButton({ name, game, onStop, task, isInLogs = false, isAllowed, isMain = true, play }: PlayProps) {
  if (game && onStop) {
    return (
      <Button danger large aria-disabled={game.stopping} onClick={game.stopping ? undefined : onStop}>
        {say("stop.do")}
      </Button>
    );
  }
  if (game) {
    return (
      <Button accent large aria-label={say("instances.logs-which", { name })} onClick={() => goToLogs(game.instance)}>
        <Icon size={16}>
          <path d="m5 8 4 4-4 4M12 16h7" />
        </Icon>
        {say("instance.logs")}
      </Button>
    );
  }
  if (task) {
    const progress = inShort(task);
    const launch = task.instance?.work === "launch" && !isInLogs ? task.instance : undefined;
    const label = launch ? say("task.open-logs", { task: progress, name }) : say("task.open-tray", { task: progress, name });
    return (
      <Button progress={task.percent ?? null} aria-label={label} onClick={() => (launch ? goToLogs(launch.id) : openTray())}>
        <Icon size={16}>
          <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />
        </Icon>
        <span>{progress}</span>
      </Button>
    );
  }
  return (
    <Button
      // Greyed, all of them look alike.
      primary={isMain || !isAllowed}
      large
      aria-label={say("instances.play-which", { name })}
      aria-disabled={!isAllowed}
      aria-describedby={isAllowed ? undefined : WHY_NOT}
      onClick={() => void play()}
    >
      <svg className="play-sign" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M6 3v18l15-9L6 3Z" fill="currentColor" />
      </svg>
      {say("instances.play")}
    </Button>
  );
}

interface TagsProps extends Pick<Instance, "game" | "loader"> {
  /** Whether to say that the version is no release. A card and a row say it in their line. */
  withKind?: boolean;
}

/** The version of an instance, and whether it is Vanilla. */
export function Tags({ game, loader, withKind = false }: TagsProps) {
  const kind = withKind && kindOf(game);
  return (
    <div className="instance-tags">
      <span className="instance-version">{game.version}</span>{" "}
      {kind && (
        <>
          <span className="instance-loader">{kind}</span>{" "}
        </>
      )}
      <span className={loader ? "instance-loader instance-fabric" : "instance-loader"}>
        {say(loader ? "instances.fabric" : "instances.vanilla")}
      </span>
    </div>
  );
}
