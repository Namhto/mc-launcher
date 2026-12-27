import { memo, useDeferredValue, useLayoutEffect, useMemo, useRef, useState } from "react";
import { commands, type GameLogLine, type LogLevel } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";
import "./gameLog.css";
import { useGameLog } from "./useGameLog";

const LEVELS = ["info", "warning", "error"] as const satisfies LogLevel[];

/** The words that the game itself uses. */
const WORDS = { info: "log.word.info", warning: "log.word.warning", error: "log.word.error" } as const;

const time = new Intl.DateTimeFormat("en-GB", { timeStyle: "medium" });

/** What stands before a line: "12:01:07 main/INFO". Not every line has it. */
export function headOf({ at, clock, thread, level }: GameLogLine): string {
  const moment = clock ?? (at == null ? undefined : time.format(new Date(at * 1000)));
  const word = say(WORDS[level]);
  return [moment, moment && (thread ? `${thread}/${word}` : word)].filter(Boolean).join(" ");
}

/** The whole line, as it is copied and searched. */
const wholeOf = (line: GameLogLine) => [headOf(line), line.text].filter(Boolean).join(" ");

/** How many lines are drawn as one block. The window draws only the blocks that are in view. */
const BLOCK = 200;

function inBlocks(lines: GameLogLine[]): GameLogLine[][] {
  const blocks: GameLogLine[][] = [];
  for (const line of lines) {
    const last = blocks.at(-1);
    // By their numbers, so that a line stays in its block when old lines go.
    if (last && Math.floor(last[0]!.number / BLOCK) === Math.floor(line.number / BLOCK)) last.push(line);
    else blocks.push([line]);
  }
  return blocks;
}

/** The log of the game of an instance: live while it runs, and that of the last one after it. */
export function GameLog({ id }: { id: string }) {
  const { lines, problem } = useGameLog(id);
  const [shown, setShown] = useState<ReadonlySet<LogLevel>>(new Set(LEVELS));
  const [typed, setTyped] = useState("");
  const [refused, setRefused] = useState("");
  // Typing goes on while a long log is searched.
  const wanted = useDeferredValue(typed.trim().toLowerCase());

  const found = useMemo(
    () => (lines ?? []).filter((line) => shown.has(line.level) && (!wanted || wholeOf(line).toLowerCase().includes(wanted))),
    [lines, shown, wanted],
  );
  const count = useMemo(() => {
    const count = { info: 0, warning: 0, error: 0 };
    for (const { level } of lines ?? []) count[level]++;
    return count;
  }, [lines]);
  const { copy, said } = useCopy(() => found.map(wholeOf).join("\n"));

  const pane = useRef<HTMLDivElement>(null);
  /** Whether the player is at the end, where the new lines come. */
  const isAtEnd = useRef(true);
  useLayoutEffect(() => {
    if (isAtEnd.current) pane.current!.scrollTop = pane.current!.scrollHeight;
  }, [found]);

  const names = {
    info: say("log.info"),
    warning: say("log.warnings", { count: count.warning }),
    error: say("log.errors", { count: count.error }),
  };
  const toggle = (level: LogLevel) =>
    setShown((before) => {
      const after = new Set(before);
      if (!after.delete(level)) after.add(level);
      return after;
    });
  const showFolder = async () => {
    const answer = await commands.showLogFolder(id);
    setRefused(answer.status === "ok" ? "" : answer.error.message);
  };
  return (
    <section className="game-log" aria-label={say("log.name")}>
      <div className="game-log-tools">
        <div role="group" aria-label={say("log.show")}>
          {LEVELS.map((level) => (
            <button
              key={level}
              type="button"
              className={`game-log-level game-log-${level}`}
              aria-pressed={shown.has(level)}
              onClick={() => toggle(level)}
            >
              {names[level]}
            </button>
          ))}
        </div>
        <label className="game-log-search">
          <Icon size={14}>
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </Icon>
          <input
            type="search"
            aria-label={say("log.search")}
            placeholder={say("log.search")}
            spellCheck={false}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
          />
        </label>
        <Button aria-disabled={found.length === 0} onClick={found.length > 0 ? copy : undefined}>
          {say("copy.button")}
        </Button>
        <Button onClick={() => void showFolder()}>{say("log.folder")}</Button>
      </div>
      <Problem>{problem || refused}</Problem>
      <p className="game-log-said" role="status">
        {said}
      </p>
      <div
        ref={pane}
        className="game-log-lines"
        // So that the arrow keys scroll it.
        tabIndex={0}
        role="group"
        aria-label={say("log.lines")}
        onScroll={({ currentTarget: { scrollTop, scrollHeight, clientHeight } }) => {
          isAtEnd.current = scrollHeight - scrollTop - clientHeight < 24;
        }}
      >
        {inBlocks(found).map((block, place, all) => (
          <Block key={Math.floor(block[0]!.number / BLOCK)} lines={block} isLast={place >= all.length - 2} />
        ))}
        {lines && found.length === 0 && <p>{say(lines.length > 0 ? "log.no-match" : "log.none")}</p>}
      </div>
    </section>
  );
}

const Block = memo(
  function Block({ lines, isLast }: { lines: GameLogLine[]; isLast: boolean }) {
    return (
      <div
        className={isLast ? undefined : "game-log-block"}
        // How high it is about, until it is drawn for the first time.
        style={isLast ? undefined : { containIntrinsicBlockSize: `auto ${lines.length * 1.75}em` }}
      >
        {lines.map((line) => {
          const head = headOf(line);
          return (
            <div key={line.number} className={`game-log-line game-log-line-${line.level}`}>
              {head && <span>{head} </span>}
              {line.text}
            </div>
          );
        })}
      </div>
    );
  },
  // The lines are never changed: with the same ones at both ends and as many of them it is the same block.
  (before, after) =>
    before.isLast === after.isLast &&
    before.lines.length === after.lines.length &&
    before.lines[0] === after.lines[0] &&
    before.lines.at(-1) === after.lines.at(-1),
);
