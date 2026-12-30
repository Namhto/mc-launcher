import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands, type JavaSettings, type Memory, type MemoryOf, type Origin } from "../core/bindings";
import { Button } from "./Button";
import { Problem } from "./Problem";
import { Row } from "./Rows";
import { say } from "../text/say";
import "./memory.css";

const GB = 1024;
/** One step of the slider. */
const STEP = GB / 2;

/** "4 GB" or "4.5 GB". */
export const inWords = (mb: number) => say("size.gb", { size: String(Math.round((mb / GB) * 10) / 10) });

/** What the slider goes by, once the core has said it. Without the ID of an instance it is of `type`. */
function useMemory(type: Exclude<MemoryOf["type"], "instance">, id?: string) {
  const [memory, setMemory] = useState<Memory>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    void commands.memory(id === undefined ? { type } : { type: "instance", data: id }).then((answer) => {
      if (!active) return;
      if (answer.status === "ok") setMemory(answer.data);
      else setProblem(answer.error.message);
    });
    return () => {
      active = false;
    };
  }, [type, id]);
  return { memory, problem };
}

/**
 * A slider that says where it stands while the player moves it, and is saved when they let go of it.
 * `shown` is the value of that moment.
 */
function useSlider(memory: Memory | undefined, value: number, onChange: (value: number) => void) {
  /**
   * Nothing while nobody moves it. The page does not say so when the player lets go of it where it was, and then
   * a new value ends the move.
   */
  const [moved, setMoved] = useState<{ from: number; to: number }>();
  const input = useRef<HTMLInputElement>(null);
  // Before anybody can move it: what is let go of in the moment after would not be saved.
  useLayoutEffect(() => {
    const slider = input.current;
    // The one of the page itself comes at the end of a move. That of React comes at each step of it.
    const letGo = () => {
      setMoved(undefined);
      onChange(Number(slider!.value));
    };
    slider?.addEventListener("change", letGo);
    return () => slider?.removeEventListener("change", letGo);
  });
  const shown = moved?.from === value ? moved.to : value;
  const slider = memory && (
    <input
      ref={input}
      className="memory-slider"
      type="range"
      aria-label={say("memory.title")}
      aria-valuetext={inWords(shown)}
      min={memory.leastMb}
      // The player can write more into the file by hand.
      max={Math.max(memory.mostMb, value)}
      step={STEP}
      value={shown}
      onInput={(event) => setMoved({ from: value, to: Number(event.currentTarget.value) })}
      // React wants it beside a value.
      onChange={() => undefined}
    />
  );
  return { shown, slider, focus: () => input.current?.focus() };
}

/** The number and its unit stay on one line. */
const onOneLine = (mb: number) => inWords(mb).replace(" ", "\u00a0");

/** What is wrong with the value. It stays without a reason to warn, so that a screen reader hears what appears in it. */
function Warning({ memory, value }: { memory: Memory; value: number }) {
  const warning =
    value < memory.neededMb
      ? say("memory.little", { size: inWords(memory.neededMb) })
      : value > memory.spareMb && say("memory.much");
  return (
    <span className="memory-news" role="status">
      {warning && <span className="memory-warning">{warning}</span>}
    </span>
  );
}

/** Where the value of an instance comes from. */
const ORIGIN: Record<Origin["type"], () => string> = {
  instance: () => say("memory.own"),
  preset: () => say("memory.preset"),
  launcher: () => say("memory.usual"),
  game: () => say("memory.usual"),
};

interface OfAnInstance {
  id: string;
  java: JavaSettings;
  onChange: (memory: number | null) => void;
}

/** The memory for the game of one instance. */
export function InstanceMemory({ id, java, onChange }: OfAnInstance) {
  const { memory, problem } = useMemory("newInstance", id);
  const value = java.memoryMb ?? memory?.inherited.value ?? 0;
  const { shown, slider, focus } = useSlider(memory, value, onChange);
  const isOwn = java.memoryMb != null;
  let origin: ReactNode;
  if (memory) {
    origin = (
      <span className={isOwn ? "memory-origin memory-own" : "memory-origin"}>
        {ORIGIN[isOwn ? "instance" : memory.inherited.origin.type]()}
      </span>
    );
  }
  return (
    <section className="memory" aria-labelledby="memory">
      <div className="memory-head">
        <h2 id="memory">{say("memory.title")}</h2>
        {origin}
        {memory && isOwn && (
          <Button
            onClick={() => {
              onChange(null);
              focus();
            }}
          >
            {memory.inherited.origin.type === "preset"
              ? say("memory.back-preset", { size: inWords(memory.inherited.value) })
              : say("memory.back", { size: inWords(memory.inherited.value) })}
          </Button>
        )}
      </div>
      {problem && <Problem>{problem}</Problem>}
      {memory && (
        <>
          <div className="memory-value">
            {slider}
            <span aria-hidden="true" className="memory-size">
              {inWords(shown)}
            </span>
          </div>
          <p>
            {say("memory.left", {
              total: onOneLine(memory.totalMb),
              left: onOneLine(Math.max(memory.totalMb - shown, 0)),
            })}{" "}
            {say("memory.range")}
          </p>
          <Warning memory={memory} value={shown} />
        </>
      )}
    </section>
  );
}

interface OfARow {
  of: "launcher" | "newInstance";
  /** Nothing while nobody has set it. */
  value: number | null | undefined;
  /** What the preset has that the instance begins with. */
  ofThePreset?: number | null;
  onChange: (memory: number, isUsual: boolean) => void;
}

/** The memory as a row beside others: that for every game that sets none itself, or of a new instance. */
export function MemoryRow({ of, value, ofThePreset, onChange }: OfARow) {
  const { memory, problem } = useMemory(of);
  const usual = ofThePreset ?? memory?.inherited.value ?? 0;
  const { shown, slider } = useSlider(memory, value ?? usual, (to) => onChange(to, to === usual));
  if (!memory) return problem ? <Row name={say("memory.title")} problem={problem} /> : null;
  return (
    <Row
      isSteady
      name={say("memory.title")}
      line={
        <>
          <span>
            {of === "newInstance" && shown === usual && `${ofThePreset ? say("memory.untouched-preset") : say("memory.untouched")} `}
            {say("memory.computer", { total: onOneLine(memory.totalMb) })}
          </span>{" "}
          <Warning memory={memory} value={shown} />
        </>
      }
    >
      <span className="memory-line">
        {slider}
        <span aria-hidden="true">{inWords(shown)}</span>
      </span>
    </Row>
  );
}
