import { useLayoutEffect, useRef, useState } from "react";
import { type Begun, commands, type CoreError, type InstanceMod, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { openHere } from "../shell/openHere";
import { addressOfAddMods } from "../shell/route";
import { inShort, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { day } from "../text/day";
import { say } from "../text/say";
import "./instanceMods.css";
import { useInstanceMods } from "./useInstanceMods";

/** How many names stand in a sentence. The rows have all of them. */
const NAMES = 3;

const someOf = (names: string[]) =>
  names.length <= NAMES + 1
    ? names.join(", ")
    : say("instance-mods.and-more", { names: names.slice(0, NAMES).join(", "), count: names.length - NAMES });

interface Props {
  id: string;
  tasks: Task[];
}

/** The mods of one instance, and their updates. The switch, Remove and the rest of the table come with their stories. */
export function InstanceMods({ id, tasks }: Props) {
  const { mods, updates, problem, notChecked, lookAgain } = useInstanceMods(id, lastEnding(tasks));
  /** The number of the task that the player began here last. */
  const [started, setStarted] = useState<number>();
  const [refused, setRefused] = useState("");
  const part = useRef<HTMLElement>(null);
  const wasPressed = useRef(false);

  // The button that was pressed goes away once there is nothing more to do with it.
  useLayoutEffect(() => {
    if (!wasPressed.current || document.activeElement !== document.body) return;
    wasPressed.current = false;
    part.current?.focus({ preventScroll: true });
  });

  const going = tasks.filter((task) => task.instance?.id === id && task.instance.work === "update" && isGoing(task));
  const forAll = going.find((task) => !task.instance?.project);
  const last = tasks.find((task) => task.id === started);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const newer = mods?.mods.filter(({ project }) => project && updates?.includes(project)) ?? [];

  const begin = async (ask: () => Promise<{ status: "ok"; data: Begun } | { status: "error"; error: CoreError }>) => {
    wasPressed.current = true;
    const answer = await ask();
    setRefused(whyNotBegun(answer));
    if (answer.status === "ok" && answer.data.type === "task") setStarted(answer.data.data);
  };
  const lastUpdate = mods?.lastUpdate;

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-mods.title")} className="instance-mods">
      <div className="instance-mods-tools">
        <ButtonLink href={addressOfAddMods(id)} onClick={openHere}>
          <Icon size={16} strokeWidth={2.5}>
            <path d="M12 5v14M5 12h14" />
          </Icon>
          {say("mods.title")}
        </ButtonLink>
      </div>
      <Problem toView>{problem || refused || failed}</Problem>
      {/* The mods are there all the same. Only nobody knows whether they have updates. */}
      <div className="problem-and-button">
        <Problem>{!problem && notChecked}</Problem>
        {!problem && notChecked && (
          <Button
            onClick={() => {
              wasPressed.current = true;
              lookAgain();
            }}
          >
            {say("browse.try-again")}
          </Button>
        )}
      </div>
      {newer.length > 0 && (
        <div className="instance-mods-notice">
          <p>
            <strong>{say("instance-mods.updates", { count: newer.length })}</strong> {someOf(newer.map(({ name }) => name))}
          </p>
          <UpdateButton
            words={say("instance-mods.update-all")}
            label={say("instance-mods.update-all")}
            name={say("instance-mods.title")}
            task={forAll}
            isWaiting={going.length > 0}
            onUpdate={() => void begin(() => commands.updateMods(id, null))}
          />
        </div>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="instance-mods-news">
        {news}
      </p>
      {mods && mods.mods.length === 0 && <p className="not-here-yet">{say("instance-mods.none")}</p>}
      {mods && mods.mods.length > 0 && (
        <Rows>
          {mods.mods.map((mod) => (
            <ModRow
              key={mod.project ?? mod.file}
              mod={mod}
              isNewer={newer.includes(mod)}
              isKnown={updates !== undefined}
              isLooking={!notChecked}
              task={going.find((task) => task.instance?.project && task.instance.project === mod.project)}
              isWaiting={going.length > 0}
              onUpdate={() => void begin(() => commands.updateMods(id, mod.project ?? null))}
            />
          ))}
        </Rows>
      )}
      {lastUpdate && (
        <div className="instance-mods-last">
          <p>{say("instance-mods.last", { day: day(lastUpdate.at), names: someOf(lastUpdate.names) })}</p>
          <Button
            aria-label={say("instance-mods.go-back-which")}
            aria-disabled={going.length > 0}
            onClick={() => going.length === 0 && void begin(() => commands.undoUpdate(id))}
          >
            {say("instance-mods.go-back")}
          </Button>
        </div>
      )}
    </section>
  );
}

interface UpdateProps {
  /** What the button says, and what a screen reader reads for it. */
  words: string;
  label: string;
  /** What is updated. */
  name: string;
  /** The task that it began. The button shows it and leads to the tray. */
  task: Task | undefined;
  /** Another update goes on. */
  isWaiting: boolean;
  onUpdate: () => void;
}

/** One button for all of it, so that it keeps the keyboard. */
function UpdateButton({ words, label, name, task, isWaiting, onUpdate }: UpdateProps) {
  if (!task) {
    return (
      <Button aria-label={label} aria-disabled={isWaiting} onClick={() => !isWaiting && onUpdate()}>
        <span>{words}</span>
      </Button>
    );
  }
  const progress = inShort(task);
  return (
    <Button progress={task.percent ?? null} aria-label={say("task.open-tray", { task: progress, name })} onClick={openTray}>
      <span>{progress}</span>
    </Button>
  );
}

interface RowProps {
  mod: InstanceMod;
  isNewer: boolean;
  /** Somebody knows which mods have a newer build. */
  isKnown: boolean;
  isLooking: boolean;
  task: Task | undefined;
  isWaiting: boolean;
  onUpdate: () => void;
}

function ModRow({ mod: { name, project, isOn }, isNewer, isKnown, isLooking, task, isWaiting, onUpdate }: RowProps) {
  const off = isOn ? [] : [say("instance-mods.off")];
  const state = !project
    ? say("instance-mods.by-hand")
    : isKnown
      ? say("instance-mods.up-to-date")
      : say(isLooking ? "instance-mods.looking" : "mods.installed");
  return (
    <Row
      name={name}
      line={
        isNewer ? (
          <>
            {off.map((word) => `${word} · `)}
            <span className="instance-mods-newer">{say("instance-mods.newer")}</span>
          </>
        ) : (
          [...off, state].join(" · ")
        )
      }
    >
      {isNewer && (
        <UpdateButton
          words={say("instance-mods.update")}
          label={say("instance-mods.update-which", { name })}
          name={name}
          task={task}
          isWaiting={isWaiting}
          onUpdate={onUpdate}
        />
      )}
    </Row>
  );
}
