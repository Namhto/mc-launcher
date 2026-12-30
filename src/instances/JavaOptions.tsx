import { type ClipboardEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type ExtraOption, type Instance, type JavaOptions as Options, type Origin } from "../core/bindings";
import { Button } from "../parts/Button";
import { Fold } from "../parts/Fold";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Group, Row } from "../parts/Rows";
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
}

/** Who has set an option, in a word or two. */
const ORIGIN: Record<Origin["type"], () => string> = {
  instance: () => say("java.from.instance"),
  preset: () => say("java.from.preset"),
  launcher: () => say("java.from.launcher"),
  game: () => say("java.from.game"),
};

/** The further options of Java of one instance, behind More options of its settings. */
export function JavaOptions({ instance, ask }: Props) {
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
          <Extra id={instance.id} extra={options.extra} ask={ask} />
          <Fold title={say("java.runs")} hint={say("java.runs.hint")}>
            <ol className="java-runs">
              {options.runs.map(({ value, origin }, at) => (
                <li key={at}>
                  <code>{value}</code> <span>{ORIGIN[origin.type]()}</span>
                </li>
              ))}
            </ol>
            <p className="java-others">
              {options.others == null ? say("java.others.unknown") : say("java.others", { count: options.others })}
            </p>
          </Fold>
        </>
      )}
    </div>
  );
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

/** The rows with an option each, and the field for more of them. */
function Extra({ id, extra, ask }: { id: string; extra: ExtraOption[]; ask: Ask }) {
  const isThere = useIsThere();
  const line = useId();
  const [typed, setTyped] = useState("");
  /** What came of the last press. */
  const [news, setNews] = useState<{ text: string; isProblem: boolean }>();
  const part = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  /** Which row was taken away. */
  const removed = useRef<number>(undefined);
  // The keyboard goes on from the row that takes its place, or from the field below the last one.
  useLayoutEffect(() => {
    if (removed.current === undefined || document.activeElement !== document.body) return;
    const buttons = part.current!.querySelectorAll<HTMLElement>(".java-row button");
    (buttons[removed.current] ?? field.current!).focus();
    removed.current = undefined;
  }, [extra]);

  const save = async (change: Change, done: string) => {
    const why = await ask(change, isThere);
    setNews({ text: why || done, isProblem: why !== "" });
    return why === "";
  };
  const add = async () => {
    if (await save({ type: "addJavaOptions", data: typed }, say("java.added"))) setTyped((now) => (now === typed ? "" : now));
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
    setTyped(input.value);
  };

  return (
    <div ref={part}>
      <Group title={say("java.extra")} hint={say("java.extra.hint")}>
        {extra.map((one, at) => (
          <OptionRow
            key={`${at} ${one.text}`}
            id={id}
            option={one}
            onRemove={() => {
              removed.current = at;
              void save({ type: "removeJavaOption", data: one.text }, say("java.removed", { name: one.text }));
            }}
            onDrop={() => void save({ type: "dropJavaOption", data: one.text }, say("java.dropped", { name: one.text }))}
            onUse={() => void save({ type: "useJavaOption", data: one.text }, say("java.used", { name: one.text }))}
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
              onChange={(event) => setTyped(event.target.value)}
              onPaste={paste}
            />
            <Button type="submit">{say("java.add")}</Button>
          </div>
          {/* It has its place from the beginning, so that nothing moves with the news. */}
          <p id={line} role="status" className={news?.isProblem ? "java-refused" : undefined}>
            {news?.text ?? say("java.add.line")}
          </p>
        </form>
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
    case "notAnOption":
      return ignored(say("java.ignored.no-option"));
  }
}

/** How many options an instance has or does without. */
export const countOfJavaOptions = ({ java }: Instance) => (java.extraArgs?.length ?? 0) + (java.droppedArgs?.length ?? 0);

/** The row of More options that leads here says how many there are. */
export function javaInShort({ java }: Instance) {
  const count = java.extraArgs?.length ?? 0;
  return count ? say("java.link.some", { count }) : say("java.link");
}
