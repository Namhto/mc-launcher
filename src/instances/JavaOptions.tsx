import { type ClipboardEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type ExtraOption, type Instance, type JavaOptions as Options, type JavaTest, type Origin, type Others } from "../core/bindings";
import { Button } from "../parts/Button";
import { Fold } from "../parts/Fold";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Group, Row } from "../parts/Rows";
import { WithOptions } from "../parts/WithOptions";
import { useIsThere } from "../parts/useIsThere";
import { openHere } from "../shell/openHere";
import { addressOfInstance } from "../shell/route";
import { say } from "../text/say";
import "./javaOptions.css";
import type { Ask, Change } from "./useInstance";

interface Props {
  instance: Instance;
  /** Saves a change, and says why it was refused, or nothing. */
  ask: Ask;
  /** Starts the game once without the further options. Nothing while the player cannot start it. */
  startWithout?: (() => void) | undefined;
}

/** Who has set an option, in a word or two. */
const ORIGIN: Record<Origin["type"], () => string> = {
  instance: () => say("java.from.instance"),
  preset: () => say("java.from.preset"),
  launcher: () => say("java.from.launcher"),
  game: () => say("java.from.game"),
};

/** The further options of Java of one instance, behind More options of its settings. */
export function JavaOptions({ instance, ask, startWithout }: Props) {
  const { options, problem } = useJavaOptions(instance);
  const title = useRef<HTMLHeadingElement>(null);
  // The row that led here is gone, and the screen begins at its top.
  useEffect(() => {
    if (document.activeElement !== document.body) return;
    document.documentElement.scrollTop = 0;
    title.current?.focus({ preventScroll: true });
  }, []);
  return (
    <div className="instance-settings as-form">
      <div className="java-head">
        <a className="screen-back" href={addressOfInstance(instance.id, "settings")} onClick={openHere}>
          <Icon size={14}>
            <path d="M19 12H5M11 18l-6-6 6-6" />
          </Icon>
          <span>{say("instance.settings")}</span>
        </a>
        <h2 ref={title} tabIndex={-1}>
          {say("java.title")}
        </h2>
        <p>{say("java.line")}</p>
      </div>
      <Problem>{problem}</Problem>
      {options && (
        <>
          <Extra id={instance.id} extra={options.extra} ask={ask}>
            {options.extra.length > 0 && (
              // What came of a test holds for the options that were tested.
              <TestRow key={JSON.stringify(options.runs)} id={instance.id} options={options} startWithout={startWithout} />
            )}
          </Extra>
          <Fold title={say("java.runs")} hint={say("java.runs.hint")}>
            <ol className="java-runs">
              {options.runs.map(({ value, origin }, at) => (
                <li key={at}>
                  <code>{value}</code> <span>{ORIGIN[origin.type]()}</span>
                </li>
              ))}
            </ol>
            <p className="java-others">
              {othersInWords(options.others)}
              {options.others.type === "unreadable" && (
                <>
                  {" "}
                  <a className="java-to" href={addressOfInstance(instance.id, "settings")} onClick={openHere}>
                    {say("java.to-check")}
                  </a>
                </>
              )}
            </p>
          </Fold>
        </>
      )}
    </div>
  );
}

function othersInWords(others: Others) {
  if (others.type === "known") return say("java.others", { count: others.data });
  return others.type === "notInstalled" ? say("java.others.unknown") : say("java.others.unreadable");
}

/** What the core says about the options. It is asked again with each look at the instance. */
function useJavaOptions(instance: Instance) {
  const [options, setOptions] = useState<Options>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    void commands.javaOptions(instance.id).then((answer) => {
      if (!active) return;
      if (answer.status === "ok") setOptions(answer.data);
      setProblem(answer.status === "ok" ? "" : answer.error.message);
    });
    return () => {
      active = false;
    };
  }, [instance]);
  return { options, problem };
}

interface OfTheTest extends Pick<Props, "startWithout"> {
  id: string;
  options: Options;
}

/** Lets the Java of the instance start with the options, without the game. */
function TestRow({ id, options: { version, others }, startWithout }: OfTheTest) {
  const [test, setTest] = useState<JavaTest>();
  const [refused, setRefused] = useState("");
  const [isGoing, setGoing] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  // It is the last of many rows, and what came of the press can need a second line.
  useLayoutEffect(() => {
    if (test || refused) row.current!.scrollIntoView({ block: "nearest" });
  }, [test, refused]);
  // Without the game, or without what describes it, nobody knows which Java it is.
  const whyNot = version != null ? "" : others.type === "unreadable" ? say("java.others.unreadable") : say("java.test.later");
  const canTest = !whyNot && !isGoing;
  const press = async () => {
    setTest(undefined);
    setRefused("");
    setGoing(true);
    const answer = await commands.testJavaOptions(id);
    setGoing(false);
    if (answer.status === "ok") setTest(answer.data);
    else setRefused(answer.error.message);
  };
  const line = isGoing ? say("java.test.going") : whyNot || refused || test?.text || say("java.test.line");
  const look = refused || test?.accepts === false ? "java-refused" : test ? "java-accepted" : undefined;
  return (
    <div ref={row} className="java-test">
      <Row
        isSteady
        name={version == null ? say("java.test.name") : say("java.test.name-of", { version })}
        line={
          <>
            <span role="status" className={look}>
              <WithOptions>{line}</WithOptions>
            </span>
            {(test?.isMemory || others.type === "unreadable") && (
              <>
                {" "}
                <a className="java-to" href={addressOfInstance(id, "settings")} onClick={openHere}>
                  {test?.isMemory ? say("java.to-memory") : say("java.to-check")}
                </a>
              </>
            )}
            {test && !test.accepts && test.startsWithout && startWithout && (
              <Button link onClick={startWithout}>
                {say("java.test.start-without")}
              </Button>
            )}
          </>
        }
      >
        <Button aria-disabled={!canTest} onClick={canTest ? () => void press() : undefined}>
          {say("java.test")}
        </Button>
      </Row>
    </div>
  );
}

interface OfTheRows {
  id: string;
  extra: ExtraOption[];
  ask: Ask;
  /** A row below the field. */
  children: ReactNode;
}

/** The rows with an option each, and the field for more of them. */
function Extra({ id, extra, ask, children }: OfTheRows) {
  const isThere = useIsThere();
  const line = useId();
  const [typed, setTyped] = useState("");
  /** What came of the last press. It stands below the field. */
  const [news, setNews] = useState("");
  /** Why nothing was added. It stands there too, until the player goes on typing. */
  const [refused, setRefused] = useState("");
  /** Why an option stays as it is. Its row can be far above the field. */
  const [problem, setProblem] = useState("");
  const part = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  /** Which row was taken away. */
  const removed = useRef<number>(undefined);
  // The keyboard goes on from the row that takes its place, or from the field below the last one.
  useLayoutEffect(() => {
    const at = removed.current;
    removed.current = undefined;
    if (at === undefined || document.activeElement !== document.body) return;
    const buttons = part.current!.querySelectorAll<HTMLElement>(".java-row button");
    (buttons[at] ?? field.current!).focus();
  }, [extra]);

  /** Below the field: what came of Add. A pasted line can bring so many rows that they push it out of the window. */
  const below = useRef<HTMLParagraphElement>(null);
  const wasAdded = useRef(false);
  // The rows are read again whenever the player comes back to the window, and nothing may move then.
  const count = extra.length;
  useLayoutEffect(() => {
    if (wasAdded.current && (news || refused)) below.current!.scrollIntoView({ block: "nearest" });
  }, [count, news, refused]);

  const save = async (change: Change, done: string) => {
    const why = await ask(change, isThere);
    if (!why) {
      setNews(done);
      setProblem("");
    }
    return why;
  };
  const add = async () => {
    wasAdded.current = true;
    const why = await save({ type: "addJavaOptions", data: typed }, say("java.added"));
    setRefused(why);
    if (!why) setTyped((now) => (now === typed ? "" : now));
  };
  const turn = async (change: Change, done: string) => {
    wasAdded.current = false;
    // The same reason a second time is news as well.
    setProblem("");
    const why = await save(change, done);
    if (why) removed.current = undefined;
    setProblem(why);
  };
  const type = (text: string) => {
    wasAdded.current = false;
    setTyped(text);
    setRefused("");
    setNews("");
  };
  /** The field has one line, and the page would put the lines of a text together without a space. */
  const paste = (event: ClipboardEvent<HTMLInputElement>) => {
    const text = event.clipboardData.getData("text");
    if (!/[\r\n]/.test(text)) return;
    event.preventDefault();
    const input = event.currentTarget;
    // The sign at the end of a line says to a console that it goes on.
    const inOne = text.replace(/(\s[\\^`])?\s*[\r\n]+\s*/g, " ");
    input.setRangeText(inOne, input.selectionStart ?? 0, input.selectionEnd ?? 0, "end");
    type(input.value);
  };

  return (
    <div ref={part} className="java-extra">
      <Problem toView>{problem}</Problem>
      <Group title={say("java.extra")} hint={say("java.extra.hint")}>
        {extra.map((one, at) => (
          <OptionRow
            key={`${at} ${one.text}`}
            id={id}
            option={one}
            onRemove={() => {
              removed.current = at;
              void turn({ type: "removeJavaOption", data: one.text }, say("java.removed", { name: one.text }));
            }}
            onDrop={() => void turn({ type: "dropJavaOption", data: one.text }, say("java.dropped", { name: one.text }))}
            onUse={() => void turn({ type: "useJavaOption", data: one.text }, say("java.used", { name: one.text }))}
          />
        ))}
        <form
          className="row java-add"
          onSubmit={(event) => {
            event.preventDefault();
            void add();
          }}
        >
          <div>
            <input
              ref={field}
              type="text"
              aria-label={say("java.add.label")}
              aria-describedby={line}
              placeholder={say("java.add.words")}
              value={typed}
              spellCheck={false}
              autoComplete="off"
              onChange={(event) => type(event.target.value)}
              onPaste={paste}
            />
            <Button type="submit">{say("java.add")}</Button>
          </div>
          {/* It has its place from the beginning, so that nothing moves with the news. */}
          <p ref={below} id={line} role="status" className={refused ? "java-refused" : undefined}>
            {refused || news || say("java.add.line")}
          </p>
        </form>
        {children}
      </Group>
    </div>
  );
}

interface OfARow {
  /** The ID of the instance. */
  id: string;
  option: ExtraOption;
  /** Takes one of the instance itself away. */
  onRemove: () => void;
  /** Does without one that comes from elsewhere. */
  onDrop: () => void;
  onUse: () => void;
}

function OptionRow({ id, option, onRemove, onDrop, onUse }: OfARow) {
  const { text, origin, fate } = option;
  const isOwn = origin.type === "instance";
  const isDropped = fate === "dropped";
  const label = isOwn ? say("java.remove", { name: text }) : isDropped ? say("java.use.label", { name: text }) : say("java.drop", { name: text });
  const Name = fate === "used" ? "code" : "s";
  return (
    <div className="java-row">
      <Row
        name={
          <Name className="java-option" title={text}>
            {text}
          </Name>
        }
        line={whatOf(option, id)}
      >
        <span className="java-from">{ORIGIN[origin.type]()}</span>
        {/* The same button before and after, so that it keeps the keyboard. */}
        <Button square={!isDropped} aria-label={label} title={isDropped ? undefined : label} onClick={isOwn ? onRemove : isDropped ? onUse : onDrop}>
          {isDropped ? (
            say("java.use")
          ) : (
            <Icon size={16} strokeWidth={2.5}>
              <path d="M6 6l12 12M18 6 6 18" />
            </Icon>
          )}
        </Button>
      </Row>
    </div>
  );
}

/** What an option does, or why Java does not get it and where the right control is. */
function whatOf({ fate, about }: ExtraOption, id: string): ReactNode {
  const ignored = (why: string, isMemory = false) => (
    <>
      <span className="java-ignored">{why}</span>
      {isMemory && (
        <>
          {" "}
          <a className="java-to" href={addressOfInstance(id, "settings")} onClick={openHere}>
            {say("java.to-memory")}
          </a>
        </>
      )}
    </>
  );
  switch (fate) {
    case "used":
      return about ?? say("java.unknown");
    case "dropped":
      return say("java.left-out");
    case "setAsMemory":
      return ignored(say("java.ignored.memory"), true);
    case "aboveTheMemory":
      return ignored(say("java.ignored.above"), true);
    case "setAsCollector":
      return ignored(say("java.ignored.collector"));
    case "replaced":
      return ignored(say("java.ignored.replaced"));
    case "owned":
      return ignored(say("java.ignored.owned"));
    case "endsJava":
      return ignored(say("java.ignored.ends"));
    case "notAnOption":
      return ignored(say("java.ignored.no-option"));
  }
}

/** Whether an instance has options of its own or does without a usual one. */
export const hasJavaOptions = ({ java }: Instance) => !!java.extraArgs?.length || !!java.droppedArgs?.length;

/** The row of More options that leads here says how many there are. */
export function javaInShort({ java }: Instance) {
  const [count, others] = [java.extraArgs?.length ?? 0, java.droppedArgs?.length ?? 0];
  if (!others) return count ? say("java.link.some", { count }) : say("java.link");
  return count ? say("java.link.both", { count, others }) : say("java.link.left-out", { count: others });
}
