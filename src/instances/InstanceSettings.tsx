import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { commands, type GameWindow, type Instance, type InstanceChange, type Task } from "../core/bindings";
import { Choice } from "../parts/Choice";
import { MoreOptions } from "../parts/MoreOptions";
import "../parts/sections.css";
import { InstanceMemory } from "../settings/Memory";
import { useSettings } from "../settings/useSettings";
import { goingFor, inShort, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { say } from "../text/say";
import { kindOf } from "./kindOf";

interface Props {
  instance: Instance;
  tasks: Task[];
  change: (change: InstanceChange) => void;
}

/** The settings of one instance. A story that brings another one adds it here. */
export function InstanceSettings({ instance, tasks, change }: Props) {
  return (
    <div className="settings-columns as-form">
      <div>
        <InstanceMemory
          id={instance.id}
          java={instance.java}
          onChange={(data) => change({ type: "memory", data })}
        />
        <section className="settings-section" aria-labelledby="game-window">
          <h2 id="game-window">{say("instance.window")}</h2>
          <WindowSize value={instance.window ?? null} onChange={(data) => change({ type: "window", data })} />
        </section>
      </div>
      <div>
        <section className="settings-section" aria-labelledby="this-instance">
          <h2 id="this-instance">{say("instance.this")}</h2>
          <Name value={instance.name} onChange={(data) => change({ type: "name", data })} />
          <div className="choice">
            <span>{say("instance.version")}</span>
            <span className="instance-game">
              <span className="instance-version">{instance.game.version}</span> {kindOf(instance.game)}
            </span>
          </div>
        </section>
        <MoreOptions hint={say("instance.more")}>
          <FileCheck id={instance.id} tasks={tasks} />
        </MoreOptions>
      </div>
    </div>
  );
}

/** The sizes to choose from, as on the mockup. */
const SIZES: GameWindow[] = [
  { size: { width: 1280, height: 720 } },
  { size: { width: 1920, height: 1080 } },
  "fullScreen",
];

const inWords = (window: GameWindow) =>
  window === "fullScreen" ? say("game-window.full-screen") : say("game-window.size", { ...window.size });

/** Stands for the size that the launcher gives every game. */
const USUAL = "usual";

function WindowSize({ value, onChange }: { value: GameWindow | null; onChange: (value: GameWindow | null) => void }) {
  const { settings } = useSettings();
  if (!settings) return null;
  // The player can write another size into the file by hand.
  const sizes = new Map([...SIZES, ...(value ? [value] : [])].map((size) => [JSON.stringify(size), size]));
  return (
    <Choice
      name={say("instance.window.size")}
      options={{
        [USUAL]: say("instance.window.usual", { size: inWords(settings.gameWindow) }),
        ...Object.fromEntries([...sizes].map(([key, size]) => [key, inWords(size)])),
      }}
      value={value ? JSON.stringify(value) : USUAL}
      onChange={(key) => onChange(sizes.get(key) ?? null)}
    />
  );
}

/** The name is saved when the player leaves the field or the screen, or presses Enter. */
function Name({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  /** Nothing while the player does not type. */
  const [typed, setTyped] = useState<string>();
  const save = () => {
    if (typed !== undefined && typed.trim() !== value) onChange(typed.trim());
    setTyped(undefined);
  };
  // The way back through the history takes the field away without leaving it first.
  const atTheEnd = useRef(save);
  useEffect(() => {
    atTheEnd.current = save;
  });
  useEffect(() => () => atTheEnd.current(), []);
  return (
    <label className="choice">
      {say("instance.name")}
      <input
        type="text"
        value={typed ?? value}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => setTyped(event.target.value)}
        onBlur={save}
        onKeyDown={(event: KeyboardEvent) => {
          if (event.key === "Enter") save();
        }}
      />
    </label>
  );
}

/** Starts the check of the game files, and says how it stands. The task tray shows it as well. */
function FileCheck({ id, tasks }: { id: string; tasks: Task[] }) {
  /** The number of the task. */
  const [started, setStarted] = useState<number>();
  const [refused, setRefused] = useState("");
  const task = tasks.find((task) => task.id === started);
  const going = goingFor(tasks, id);
  const checking = going?.instance?.work === "verify" ? going : undefined;
  // No check begins while something else runs for the instance, so a press shows what it waits for.
  const isBusy = !checking && going?.state.type === "running";
  const line = isBusy ? "instance.check.busy" : checking ? "instance.check.open" : "instance.check.line";
  const check = async () => {
    const answer = await commands.verifyInstance(id);
    setRefused(whyNotBegun(answer));
    if (answer.status === "ok" && answer.data.type === "task") setStarted(answer.data.data);
  };
  return (
    <>
      <button type="button" className="option" onClick={() => (checking || isBusy ? openTray() : void check())}>
        <span className="option-name">{checking ? inShort(checking) : say("instance.check")}</span>
        <span>{say(line)}</span>
      </button>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p className={refused || task?.state.type === "failed" ? "option-news option-failed" : "option-news"} role="status">
        {refused || (task && lineOf(task))}
      </p>
    </>
  );
}
