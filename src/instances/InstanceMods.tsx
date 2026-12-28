import { useLayoutEffect, useRef, useState } from "react";
import { type Begun, commands, type CoreError, type InstanceMod, type ModChange, type RunningGame, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Switch } from "../parts/Switch";
import { openHere } from "../shell/openHere";
import { addressOfAddMods } from "../shell/route";
import { inShort, isForMods, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { day } from "../text/day";
import { say } from "../text/say";
import "./instanceMods.css";
import { RemoveMod } from "./RemoveMod";
import { someOf } from "./someOf";
import { useInstanceMods, willBeOn } from "./useInstanceMods";

interface Props {
  id: string;
  tasks: Task[];
  /** Its game, while it runs. */
  game: RunningGame | undefined;
  /** There are fewer mods now. */
  onRemoved: () => void;
}

/** The mods of one instance, and their updates. The rest of the table comes with its stories. */
export function InstanceMods({ id, tasks, game, onRemoved }: Props) {
  // What the player has done while the game ran is done when it has ended.
  const looked = useInstanceMods(id, `${lastEnding(tasks)} ${game?.since}`);
  const { mods, updates, problem, notChecked, switched, lookAgain, lookAtTheMods, turn } = looked;
  /** The number of the task that the player began here last, and whether it goes back. */
  const [started, setStarted] = useState<{ id: number; isBack: boolean }>();
  const [refused, setRefused] = useState("");
  /** The mod that the question is about, and what the player has removed. */
  const [asked, setAsked] = useState<InstanceMod>();
  const [removed, setRemoved] = useState("");
  const part = useRef<HTMLElement>(null);
  const wasPressed = useRef(false);

  /** The mods that get the keyboard when a row is gone or has other buttons: itself, those after it, those before. */
  const around = useRef<string[]>([]);

  // The button that was pressed goes away once there is nothing more to do with it.
  useLayoutEffect(() => {
    if (document.activeElement !== document.body) return;
    const rows = [...(part.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
    const next = around.current.map((base) => rows.find((row) => row.dataset.row === base)).find(Boolean);
    around.current = [];
    if (next) return next.focus();
    if (!wasPressed.current) return;
    wasPressed.current = false;
    part.current?.focus({ preventScroll: true });
  });

  const going = tasks.filter(({ instance }) => instance?.id === id && ["update", "undo"].includes(instance.work)).filter(isGoing);
  const back = going.find((task) => task.instance?.work === "undo");
  const forAll = going.find((task) => task !== back && !task.instance?.project);
  const last = tasks.find((task) => task.id === started?.id);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const newer = mods?.mods.filter(({ project }) => project && updates?.newer.includes(project)) ?? [];

  const isOfThis = (task: Task) => task.instance?.id === id && (isForMods(task) || task.instance.work === "launch");
  const isBusy = tasks.some((task) => isGoing(task) && isOfThis(task));
  const holdTheKeyboard = ({ base }: InstanceMod) => {
    const all = mods?.mods.map((mod) => mod.base) ?? [];
    const at = all.indexOf(base);
    around.current = [...all.slice(at), ...all.slice(0, at).reverse()];
  };

  const begin = async (ask: () => Promise<{ status: "ok"; data: Begun } | { status: "error"; error: CoreError }>, isBack = false) => {
    wasPressed.current = true;
    setRemoved("");
    const answer = await ask();
    setRefused(whyNotBegun(answer));
    if (answer.status === "ok" && answer.data.type === "task") setStarted({ id: answer.data.data, isBack });
  };
  const lastUpdate = mods?.lastUpdate;
  /** The same mod can be there twice, once on and once off. */
  const isAlone = ({ base }: InstanceMod) => mods?.mods.filter((mod) => mod.base === base).length === 1;
  const saidBack = started?.isBack && !lastUpdate ? news : "";
  // The mods above it can move it out of the window, because they have updates again.
  const answer = useRef<HTMLParagraphElement>(null);
  useLayoutEffect(() => {
    if (saidBack) answer.current?.scrollIntoView({ block: "nearest" });
  }, [saidBack, newer.length]);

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
      <Problem toView>{refused || failed}</Problem>
      {/* Without an answer about updates the mods are there all the same. */}
      <div className="problem-and-button">
        <Problem>{problem || notChecked}</Problem>
        {(problem || notChecked) && (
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
        {removed || (!started?.isBack && news)}
      </p>
      {mods && mods.mods.length === 0 && <p className="not-here-yet">{say("instance-mods.none")}</p>}
      {mods && mods.mods.length > 0 && (
        <Rows>
          {mods.mods.map((mod) => (
            <ModRow
              key={isAlone(mod) ? mod.base : mod.file}
              mod={mod}
              isOn={switched[mod.file]?.isOn ?? willBeOn(mod)}
              isRunning={game !== undefined}
              isBusy={isBusy || mod.file in switched}
              // What stands above stays, so that the switch does not move away from the pointer.
              onTurn={(isOn) => void turn(mod, isOn).then(setRefused)}
              onRemove={() => setAsked(mod)}
              onKeep={() => {
                holdTheKeyboard(mod);
                void commands.changeMods(id, [mod.file], "keep").then(async (answer) => {
                  setRefused(answer.status === "ok" ? "" : answer.error.message);
                  await lookAtTheMods();
                });
              }}
              isNewer={newer.includes(mod)}
              isKnown={updates && !updates.unknown.includes(mod.project ?? "")}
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
          <UpdateButton
            words={say("instance-mods.go-back")}
            label={say("instance-mods.go-back-which")}
            name={say("instance-mods.title")}
            task={back}
            isWaiting={going.length > 0}
            onUpdate={() => void begin(() => commands.undoUpdate(id), true)}
          />
        </div>
      )}
      {/* The answer stands where the button was. */}
      <p ref={answer} role="status" className="instance-mods-news">
        {saidBack}
      </p>
      {asked && (
        <RemoveMod
          id={id}
          mod={asked}
          isRunning={game !== undefined}
          onClose={() => setAsked(undefined)}
          onFailed={() => {
            holdTheKeyboard(asked);
            void lookAtTheMods().then(onRemoved);
          }}
          onDone={(names) => {
            holdTheKeyboard(asked);
            setAsked(undefined);
            setRefused("");
            // While the game runs, their rows say it.
            setRemoved(game ? "" : say("remove-mod.done", { names: someOf(names) }));
            void lookAtTheMods().then(onRemoved);
          }}
        />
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

/** One button for all of it, so that it keeps the keyboard. That of Go back is one as well. */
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
  /** What its switch says. */
  isOn: boolean;
  isRunning: boolean;
  /** Something goes on that the switch has to wait for. */
  isBusy: boolean;
  onTurn: (isOn: boolean) => void;
  onRemove: () => void;
  onKeep: () => void;
  isNewer: boolean;
  /** Whether Modrinth knows the file. Nothing until it has answered. */
  isKnown: boolean | undefined;
  isLooking: boolean;
  task: Task | undefined;
  isWaiting: boolean;
  onUpdate: () => void;
}

/** What waits for the end of the game. Without a game it is done as the next one starts. */
const LATER: Record<ModChange, () => string> = {
  turnOn: () => say("instance-mods.on-later"),
  turnOff: () => say("instance-mods.off-later"),
  remove: () => say("instance-mods.gone-later"),
  keep: () => "",
};
const NEXT: Record<ModChange, () => string> = {
  turnOn: () => say("instance-mods.on-next"),
  turnOff: () => say("instance-mods.off-next"),
  remove: () => say("instance-mods.gone-next"),
  keep: () => "",
};

function ModRow({ mod, isOn, isRunning, isBusy, onTurn, onRemove, onKeep, isNewer, isKnown, isLooking, task, isWaiting, onUpdate }: RowProps) {
  const { name, base, project, waiting, says } = mod;
  const later = waiting && (isRunning ? LATER : NEXT)[waiting]();
  const off = later ? [later] : mod.isOn ? [] : [say("instance-mods.off")];
  const state = !project
    ? say("instance-mods.by-hand")
    : isKnown === undefined
      ? say(isLooking ? "instance-mods.looking" : "mods.installed")
      : isKnown
        ? say("instance-mods.up-to-date")
        : say("instance-mods.unknown", { name });
  // Of a mod that Modrinth knows the player has better words.
  const itself = !project || isKnown === false ? [says.id, says.version].filter(Boolean).join(" ") : "";
  const isLeaving = waiting === "remove";
  return (
    <Row
      place={{ label: name, mark: base }}
      name={
        <span className="row-name-short" title={name}>
          {name}
        </span>
      }
      line={
        isLeaving ? (
          later
        ) : isNewer ? (
          <>
            {off.map((word) => `${word} · `)}
            <span className="instance-mods-newer">{say("instance-mods.newer")}</span>
          </>
        ) : (
          <>
            {[...off, state].join(" · ")}
            {itself && (
              <>
                {" · "}
                <code>{itself}</code>
              </>
            )}
          </>
        )
      }
    >
      {isNewer && !isLeaving && (
        <UpdateButton
          words={say("instance-mods.update")}
          label={say("instance-mods.update-which", { name })}
          name={name}
          task={task}
          isWaiting={isWaiting}
          onUpdate={onUpdate}
        />
      )}
      {isLeaving ? (
        <Button aria-label={say("instance-mods.keep-which", { name })} onClick={onKeep}>
          {say("instance-mods.keep")}
        </Button>
      ) : (
        <>
          <Switch label={name} isOn={isOn} isWaiting={isBusy} onChange={onTurn} />
          <MoreMenu of={name} groups={[]} danger={[{ name: say("remove-mod.do"), onChoose: onRemove }]} />
        </>
      )}
    </Row>
  );
}
