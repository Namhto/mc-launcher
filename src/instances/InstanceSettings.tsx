import { useId, useState } from "react";
import { commands, type GameWindow, type Instance, type InstanceChange, type Task } from "../core/bindings";
import { Dropdown } from "../parts/Dropdown";
import { InstanceMemory } from "../parts/Memory";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { LinkRow, Row, Rows } from "../parts/Rows";
import { TextRow } from "../parts/TextRow";
import { lastApplied, useSaysTheLastApplied } from "../presets/lastApplied";
import { openHere } from "../shell/openHere";
import { addressOfInstance } from "../shell/route";
import { useSettings } from "../settings/useSettings";
import { goingFor, inShort, isForContent, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { say } from "../text/say";
import { FabricOption } from "./FabricOption";
import { hasJavaOptions, useJavaInShort } from "./JavaOptions";
import { LoaderVersion } from "./LoaderVersion";
import type { Ask } from "./useInstance";

interface Props {
  instance: Instance;
  tasks: Task[];
  change: (change: InstanceChange) => void;
  /** Saves a change, and says why it was refused, or nothing. */
  ask: Ask;
}

/** The settings of one instance. A story that brings another one adds it here. */
export function InstanceSettings({ instance, tasks, change, ask }: Props) {
  const { loader } = instance;
  const applied = useApplied(instance.id, tasks);
  const java = useJavaInShort(instance);
  return (
    <div className="instance-settings as-form">
      {applied?.state.type === "failed" ? (
        <Problem>{lineOf(applied)}</Problem>
      ) : (
        applied && (
          <p role="status" className="instance-mods-news">
            {lineOf(applied)}
          </p>
        )
      )}
      <InstanceMemory id={instance.id} java={instance.java} onChange={(data) => change({ type: "memory", data })} />
      <Rows>
        <TextRow name={say("instance.name")} value={instance.name} onChange={(data) => change({ type: "name", data })} />
        <WindowSize value={instance.window ?? null} onChange={(data) => change({ type: "window", data })} />
      </Rows>
      <MoreOptions rows hint={say(loader ? "instance.more.fabric" : "instance.more")} changed={hasJavaOptions(instance)}>
        <LinkRow href={addressOfInstance(instance.id, "java")} onClick={openHere} name={say("java.title")} line={java} />
        {/* It comes before the loader, so that it stays where it is when the row of the loader comes and goes. */}
        <FabricOption instance={instance} ask={ask} />
        {loader && (
          <LoaderVersion instance={instance} loader={loader} onChange={(data) => change({ type: "loader", data })} />
        )}
        <FileCheck id={instance.id} tasks={tasks} />
      </MoreOptions>
    </div>
  );
}

/** How a preset was applied, for a player who comes from there. It is said once. */
function useApplied(id: string, tasks: Task[]) {
  const [begun] = useState(() => (lastApplied()?.instance === id ? lastApplied()!.task : undefined));
  useSaysTheLastApplied(id, tasks);
  const task = tasks.find((task) => task.id === begun);
  return task && !isGoing(task) ? task : undefined;
}

/** The sizes to choose from. */
const SIZES: GameWindow[] = [
  "maximised",
  { size: { width: 1280, height: 720 } },
  { size: { width: 1920, height: 1080 } },
  "fullScreen",
];

function inWords(window: GameWindow) {
  if (window === "maximised") return say("game-window.maximised");
  return window === "fullScreen" ? say("game-window.full-screen") : say("game-window.size", { ...window.size });
}

/** Stands for the size that the launcher gives every game. */
const USUAL = "usual";

function WindowSize({ value, onChange }: { value: GameWindow | null; onChange: (value: GameWindow | null) => void }) {
  const { settings } = useSettings();
  const id = useId();
  if (!settings) return null;
  // The player can write another size into the file by hand.
  const sizes = new Map([...SIZES, ...(value ? [value] : [])].map((size) => [JSON.stringify(size), size]));
  return (
    <Row name={<span id={id}>{say("instance.window")}</span>}>
      <Dropdown
        labelledBy={id}
        options={{
          [USUAL]: say("instance.window.usual", { size: inWords(settings.gameWindow) }),
          ...Object.fromEntries([...sizes].map(([key, size]) => [key, inWords(size)])),
        }}
        value={value ? JSON.stringify(value) : USUAL}
        onChange={(key) => onChange(sizes.get(key) ?? null)}
      />
    </Row>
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
  const isBusy = !checking && going?.state.type === "running" && !isForContent(going);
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
