import { memo, type Ref, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { commands, type GameLogLine, type LogLevel } from "../core/bindings";
import { Button } from "../parts/Button";
import { Filter } from "../parts/Filter";
import { Problem } from "../parts/Problem";
import { Search } from "../parts/Search";
import { useCopy } from "../parts/useCopy";
import { say } from "../text/say";
import "./gameLog.css";
import type { useGameLog } from "./useGameLog";

const LEVELS = ["info", "warning", "error"] as const satisfies LogLevel[];

/** The words that the game itself uses. */
const WORDS = { info: "log.word.info", warning: "log.word.warning", error: "log.word.error" } as const;

const time = new Intl.DateTimeFormat("en-GB", { timeStyle: "medium" });

/**
 * What stands before a line: "12:01:07 main/INFO". What Java itself says has no time, and then only a level
 * that has a colour is named, because a colour alone does not say it to everybody. A line that begins with a
 * space goes on with the one above.
 */
export function headOf({ at, clock, thread, level, text }: GameLogLine): string {
  const moment = clock ?? (at == null ? undefined : time.format(new Date(at * 1000)));
  const word = say(WORDS[level]);
  if (moment) return `${moment} ${thread ? `${thread}/${word}` : word}`;
  return level === "info" || /^\s/.test(text) ? "" : word;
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

interface Props {
  id: string;
  /** What the game has written. */
  log: ReturnType<typeof useGameLog>;
  ref?: Ref<HTMLElement>;
}

/** The log of the game of an instance: live while it runs, and that of the last one after it. */
export function GameLog({ id, log: { lines, problem }, ref }: Props) {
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

  const search = useRef<HTMLInputElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  /** Whether the player is at the end, where the new lines come. */
  const isAtEnd = useRef(true);
  const height = useRef(0);
  const goToEnd = () => {
    if (isAtEnd.current) pane.current!.scrollTop = pane.current!.scrollHeight;
  };
  useLayoutEffect(goToEnd, [found]);
  // A lower window takes some of its room, and so does the line below the log.
  useEffect(() => {
    // It can be told of a size when the screen is already gone, and the ref is empty then.
    const part = pane.current!;
    const watch = new ResizeObserver(() => {
      height.current = part.clientHeight;
      if (isAtEnd.current) part.scrollTop = part.scrollHeight;
    });
    watch.observe(part);
    return () => watch.disconnect();
  }, []);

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
    <section ref={ref} tabIndex={-1} className="game-log" aria-label={say("log.name")}>
      <Problem>{problem || refused}</Problem>
      <div className="game-log-box">
        <div className="game-log-tools">
          <Filter
            label={say("log.show")}
            choices={LEVELS.map((level) => [level, names[level]] as const)}
            isPressed={(level) => shown.has(level)}
            onPress={toggle}
          />
          <Search ref={search} label={say("log.search")} typed={typed} onType={setTyped} />
          <Button aria-disabled={found.length === 0} onClick={found.length > 0 ? copy : undefined}>
            {say("copy.button")}
          </Button>
          <Button onClick={() => void showFolder()}>{say("log.folder")}</Button>
        </div>
        <div
          ref={pane}
          className="game-log-lines"
          // So that the arrow keys scroll it.
          tabIndex={0}
          role="group"
          aria-label={say("log.lines")}
          onScroll={({ currentTarget: { scrollTop, scrollHeight, clientHeight } }) => {
            // While its height changes, it is not the player who scrolls.
            if (clientHeight === height.current) isAtEnd.current = scrollHeight - scrollTop - clientHeight < 24;
          }}
        >
          {inBlocks(found).map((block, place, all) => (
            <Block key={Math.floor(block[0]!.number / BLOCK)} lines={block} isLast={place >= all.length - 2} />
          ))}
          {lines && found.length === 0 && <p>{say(lines.length > 0 ? "log.no-match" : "log.none")}</p>}
          {lines && lines.length > 0 && found.length === 0 && (
            <Button
              onClick={() => {
                setShown(new Set(LEVELS));
                setTyped("");
                // The button goes away.
                search.current?.focus();
              }}
            >
              {say("log.show-all")}
            </Button>
          )}
        </div>
        <p className="game-log-said" role="status">
          {said}
        </p>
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
