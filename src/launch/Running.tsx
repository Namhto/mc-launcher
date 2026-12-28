import { commands, type RunningGame } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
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
      <span className="running-word">
        {game.stopping ? say("game.stopping") : time ? say("game.running-time", { time }) : say("game.running")}
      </span>{" "}
      <span className="running-name">{game.name}</span>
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

/** Asks before a game ends that did not save. */
export function StopDialog({ game, onClose }: Props & { onClose: () => void }) {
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
