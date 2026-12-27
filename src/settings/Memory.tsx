import { type ReactNode, useEffect, useRef, useState } from "react";
import { commands, type JavaSettings, type Memory, type MemoryOf, type Origin } from "../core/bindings";
import { Button } from "../parts/Button";
import { Problem } from "../parts/Problem";
import { say } from "../text/say";
import "./memory.css";

const GB = 1024;
/** One step of the slider. */
const STEP = GB / 2;

/** "4 GB" or "4.5 GB". */
const inWords = (mb: number) => say("size.gb", { size: String(Math.round((mb / GB) * 10) / 10) });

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
  /** Nothing while nobody moves it. */
  const [moved, setMoved] = useState<number>();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const slider = input.current;
    // The one of the page itself comes at the end of a move. That of React comes at each step of it.
    const letGo = () => {
      setMoved(undefined);
      onChange(Number(slider!.value));
    };
    slider?.addEventListener("change", letGo);
    return () => slider?.removeEventListener("change", letGo);
  });
  const shown = moved ?? value;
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
      onInput={(event) => setMoved(Number(event.currentTarget.value))}
      // React wants it beside a value.
      onChange={() => undefined}
    />
  );
  /** For another control that sets the value: the slider shows it, and has the keyboard. */
  const followAgain = () => {
    // The page sends no "change" when the player moves it away and lets go of it where it was.
    setMoved(undefined);
    input.current?.focus();
  };
  return { shown, slider, followAgain };
}

/** What the computer has, what is left of it, and what is wrong with the value. */
function InPlainWords({ memory, value, before, after }: { memory: Memory; value: number; before?: string; after?: string }) {
  const warning =
    value < memory.neededMb
      ? say("memory.little", { size: inWords(memory.neededMb) })
      : value > memory.spareMb && say("memory.much");
  // The number and its unit stay on one line.
  const size = (mb: number) => inWords(mb).replace(" ", "\u00a0");
  const left = say("memory.left", { total: size(memory.totalMb), left: size(Math.max(memory.totalMb - value, 0)) });
  return (
    <>
      <p className="memory-left">{[before, left, after].filter(Boolean).join(" ")}</p>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p className="memory-news" role="status">
        {warning && <span className="memory-warning">{warning}</span>}
      </p>
    </>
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
  const { shown, slider, followAgain } = useSlider(memory, value, onChange);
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
    <section className="settings-section" aria-labelledby="memory">
      <div className="memory-head">
        <h2 id="memory">{say("memory.title")}</h2>
        {origin}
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
          <InPlainWords memory={memory} value={shown} after={say("memory.range")} />
          {/* Below the slider, which stays under the pointer when this comes and goes. */}
          {isOwn && (
            <Button
              onClick={() => {
                onChange(null);
                followAgain();
              }}
            >
              {say("memory.back", { size: inWords(memory.inherited.value) })}
            </Button>
          )}
        </>
      )}
    </section>
  );
}

interface Line {
  of: "launcher" | "newInstance";
  /** Nothing while nobody has set it. */
  value: number | null | undefined;
  onChange: (memory: number, isUsual: boolean) => void;
}

/** The memory as one line beside others: that for every game that sets none itself, or of a new instance. */
export function MemoryLine({ of, value, onChange }: Line) {
  const { memory, problem } = useMemory(of);
  const usual = memory?.inherited.value ?? 0;
  const { shown, slider } = useSlider(memory, value ?? usual, (to) => onChange(to, to === usual));
  if (!memory) return problem ? <Problem>{problem}</Problem> : null;
  return (
    <>
      <div className="choice">
        <span>{say("memory.title")}</span>
        <span className="memory-line">
          {slider}
          <span aria-hidden="true">{inWords(shown)}</span>
        </span>
      </div>
      <InPlainWords
        memory={memory}
        value={shown}
        before={of === "newInstance" && shown === usual ? say("memory.untouched") : undefined}
      />
    </>
  );
}
