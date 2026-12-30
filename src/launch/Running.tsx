import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands, type RunningGame } from "../core/bindings";
import { Block } from "../instances/Block";
import { Button } from "../parts/Button";
import { Dialog } from "../parts/Dialog";
import { Icon } from "../parts/Icon";
import { useOnce } from "../parts/useOnce";
import { addressOfLogs } from "../shell/route";
import { openHere } from "../shell/openHere";
import { clock } from "../tasks/format";
import { say } from "../text/say";
import "./running.css";
import { useGames, useRunTime } from "./useGames";

interface Props {
  game: RunningGame;
}

/** The games that run, in the sidebar. Each leads to its logs. */
export function RunningGames() {
  return useGames().map((game) => <InSidebar key={game.instance} game={game} />);
}

function InSidebar({ game }: Props) {
  const time = useRunTime(game.since);
  return (
    <a className="running-game" href={addressOfLogs(game.instance)} onClick={openHere}>
      <Block colour={game.colour} size={24} />
      <span className="sidebar-label">
        <span className="running-word">
          {game.stopping ? say("game.stopping") : time ? say("game.running-time", { time }) : say("game.running")}
        </span>{" "}
        <span className="running-name">{game.name}</span>
      </span>
    </a>
  );
}

/** What a card and a row of the list say. */
export function RunsFor({ game }: Props) {
  const time = useRunTime(game.since);
  return (
    <span className="running-word">
      {game.stopping ? say("game.stopping") : time ? say("game.running-for", { time }) : say("game.running")}
    </span>
  );
}

/** Beside the button that stops it. */
export function RunsSince({ game }: Props) {
  const time = useRunTime(game.since);
  const started = clock(game.since);
  return (
    <div className="running-since">
      <span className="running-word">{say(game.stopping ? "game.stopping" : "game.running")}</span>{" "}
      <span>{time ? say("game.time-started", { time, clock: started }) : say("game.started", { clock: started })}</span>
    </div>
  );
}

type Heading = RefObject<HTMLHeadingElement | null>;

/** The question before a game is stopped, for a screen that shows these games. */
export function useStop(games: RunningGame[], heading: Heading) {
  const [asked, setAsked] = useState<string>();
  const game = games.find(({ instance }) => instance === asked);
  // The game has ended, by itself or because the player stopped it. The question must not come back with the
  // next one, and an Enter that was meant for it must not start the game: the button behind it can be Play.
  const [unanswered, setUnanswered] = useState(0);
  if (asked !== undefined && !game) {
    setAsked(undefined);
    setUnanswered(unanswered + 1);
  }
  useEffect(() => {
    if (unanswered) heading.current?.focus();
  }, [unanswered, heading]);
  return { ask: setAsked, question: game && <StopDialog game={game} onClose={() => setAsked(undefined)} /> };
}

/** Stops the game of a card, where there is room for a sign alone. It goes away with the game. */
export function StopSign({ game, heading, onStop }: Props & { heading: Heading; onStop: (instance: string) => void }) {
  const sign = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const [shown, title] = [sign.current, heading.current];
    return () => {
      // Otherwise the keyboard would be nowhere.
      if (shown?.contains(document.activeElement)) title?.focus();
    };
  }, [heading]);
  return (
    <span ref={sign}>
      <Button
        danger
        square
        title={say("stop.do")}
        aria-label={say("instances.stop-which", { name: game.name })}
        aria-disabled={game.stopping}
        onClick={game.stopping ? undefined : () => onStop(game.instance)}
      >
        <Icon size={16}>
          <path d="M6 6h12v12H6z" fill="currentColor" />
        </Icon>
      </Button>
    </span>
  );
}

/** Asks before a game ends that did not save. */
function StopDialog({ game, onClose }: Props & { onClose: () => void }) {
  const { problem, isBusy, run } = useOnce(() => commands.stopGame(game.instance), onClose);
  return (
    <Dialog
      title={say("stop.title", { name: game.name })}
      action={say("stop.do")}
      cancel={say("stop.stay")}
      danger
      problem={problem}
      busy={isBusy ? say("game.stopping") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say("stop.line")}</p>
    </Dialog>
  );
}
