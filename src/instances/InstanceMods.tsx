import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Begun, commands, type CoreError, type InstanceMod, type LastUpdate, type Portable, type RunningGame, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Search } from "../parts/Search";
import { type Column, Table } from "../parts/Table";
import { openHere } from "../shell/openHere";
import { SaveAsPreset } from "../presets/PresetDialogs";
import { lastApplied, setLastApplied } from "../presets/lastApplied";
import { addressOfAddMods, addressOfPreset, goToApplyTo } from "../shell/route";
import { inShort, isForMods, isGoing, openTray, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { day } from "../text/day";
import { say } from "../text/say";
import "./instanceMods.css";
import { ChooseVersion } from "../parts/ChooseVersion";
import { ModDetails } from "./ModDetails";
import { type Known, ModRow } from "./ModRow";
import { RemoveMod } from "../parts/RemoveMod";
import { someOf } from "../parts/someOf";
import { useInstanceMods, willBeOn } from "./useInstanceMods";

interface Props {
  id: string;
  /** What the instance is called. */
  name: string;
  tasks: Task[];
  /** Its game, while it runs. */
  game: RunningGame | undefined;
  /** How many mods it has, as far as the screen knows. */
  count: number;
  /** The button that the player pressed made room for this. */
  takesKeyboard: boolean;
  /** There are fewer mods now. */
  onRemoved: () => void;
}

const columns = (hasDetails: boolean): Column[] => [
  { name: say("instance-mods.mod") },
  ...(hasDetails
    ? [
        { name: say("instance-mods.version"), width: "mods-wide mods-of-version" },
        { name: say("instance-mods.source"), width: "mods-wide mods-of-source" },
      ]
    : []),
  { name: say("instance-mods.status"), width: "mods-of-status" },
  { name: say("instance-mods.on"), width: "mods-of-switch" },
  { name: say("more-menu.title"), width: "mods-of-menu", isQuiet: true },
];

/** What the player can go back from. */
function whatWasLast({ at, names, isChosen, preset }: LastUpdate): string {
  if (preset != null) return say("instance-mods.last-preset", { day: day(at), name: preset });
  return say(isChosen ? "instance-mods.last-chosen" : "instance-mods.last", { day: day(at), names: someOf(names) });
}

/** The mods of one instance: what each does, whether it is current, and whether it is on. */
export function InstanceMods({ id, name, tasks, game, count, takesKeyboard, onRemoved }: Props) {
  // What the player has done while the game ran is done when it has ended.
  const looked = useInstanceMods(id, `${lastEnding(tasks)} ${game?.since}`);
  const { mods, updates, isChecked, problem, notChecked, switched, lookAgain, checkNow, lookAtTheMods, turn } = looked;
  const [typed, setTyped] = useState("");
  const [hasDetails, setHasDetails] = useState(false);
  /** The mod whose details are open. */
  const [shown, setShown] = useState<InstanceMod>();
  /** The mod whose version the player chooses. */
  const [choosing, setChoosing] = useState<InstanceMod>();
  const search = useRef<HTMLInputElement>(null);
  /** The number of the task that the player began here last, and whether it goes back. */
  const [started, setStarted] = useState<{ id: number; isBack: boolean } | undefined>(() => {
    // The player came here from the plan of a preset.
    const applied = lastApplied();
    return applied?.instance === id ? { id: applied.task, isBack: false } : undefined;
  });
  // It is said once.
  useEffect(() => () => setLastApplied(undefined), []);
  const [refused, setRefused] = useState("");
  /** The mod that the question is about, and what the player has removed. */
  const [asked, setAsked] = useState<InstanceMod>();
  const [removed, setRemoved] = useState("");
  const part = useRef<HTMLElement>(null);
  const wasPressed = useRef(takesKeyboard);

  /** The mods that get the keyboard when a row is gone or has other buttons: itself, those after it, those before. */
  const around = useRef<string[]>([]);

  // The button that was pressed goes away once there is nothing more to do with it.
  useLayoutEffect(() => {
    if (document.activeElement !== document.body) return;
    const rows = [...(part.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
    const isHeld = around.current.length > 0;
    const next = around.current.map((base) => rows.find((row) => row.dataset.row === base)).find(Boolean);
    around.current = [];
    if (next) return next.focus();
    // The filter shows no other one, or there is none left.
    if (isHeld && search.current) return search.current.focus();
    if (!isHeld && !wasPressed.current) return;
    wasPressed.current = false;
    part.current?.focus({ preventScroll: true });
  });

  const going = tasks.filter(({ instance }) => instance?.id === id && ["update", "undo", "apply"].includes(instance.work)).filter(isGoing);
  const back = going.find((task) => task.instance?.work === "undo");
  const forAll = going.find((task) => task.instance?.work === "update" && !task.instance.project);
  const last = tasks.find((task) => task.id === started?.id);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const all = mods?.mods ?? [];
  const isEmpty = mods ? all.length === 0 : count === 0;
  /** By the file and not by the project, because a strange lockfile can call two files the same. */
  const knownOf = ({ sha512 }: InstanceMod): Known =>
    notChecked ? "notAsked" : updates?.known.includes(sha512) ? "yes" : updates?.unknown.includes(sha512) ? "no" : "asking";
  const isAmong = (mod: InstanceMod, projects: string[] = []) => !!mod.project && projects.includes(mod.project) && knownOf(mod) !== "no";
  const isNewer = (mod: InstanceMod) => isAmong(mod, updates?.newer);
  const isLeft = (mod: InstanceMod) => isAmong(mod, updates?.left);
  // One that did not fit the others when the player tried is not offered with them again.
  const newer = all.filter((mod) => isNewer(mod) && !isLeft(mod));
  const words = typed.trim().toLowerCase();
  const listed = all.filter(({ name }) => name.toLowerCase().includes(words));

  const isOfThis = (task: Task) => task.instance?.id === id && (isForMods(task) || task.instance.work === "launch");
  const work = tasks.find((task) => isGoing(task) && isOfThis(task))?.instance?.work;
  const waitsFor = work && say(work === "launch" ? "instance-mods.wait-start" : "instance-mods.wait");
  const holdTheKeyboard = ({ base }: InstanceMod) => {
    const bases = listed.map((mod) => mod.base);
    const at = bases.indexOf(base);
    around.current = [...bases.slice(at), ...bases.slice(0, at).reverse()];
  };

  const begin = async (ask: () => Promise<{ status: "ok"; data: Begun } | { status: "error"; error: CoreError }>, isBack = false) => {
    wasPressed.current = true;
    setRemoved("");
    const answer = await ask();
    setRefused(whyNotBegun(answer));
    if (answer.status === "ok" && answer.data.type === "task") setStarted({ id: answer.data.data, isBack });
  };
  /** What was said before is not the answer to what comes now. A task that goes on will still say how it went. */
  const forgetTheLast = () => {
    setRemoved("");
    setRefused("");
    if (last && !isGoing(last)) setStarted(undefined);
  };
  const check = () => {
    forgetTheLast();
    checkNow();
  };
  /** What goes into a preset, while the player is asked for its name. */
  const [portable, setPortable] = useState<Portable>();
  const askToSave = async () => {
    forgetTheLast();
    const answer = await commands.modsForPreset(id);
    if (answer.status === "ok") setPortable(answer.data);
    else setRefused(answer.error.message);
  };
  const noneNewer = () =>
    say(all.some(isNewer) ? "instance-mods.none-fits" : all.some((mod) => mod.isPinned) ? "instance-mods.none-newer-but" : "instance-mods.none-newer");
  const lastUpdate = mods?.lastUpdate;
  /** The same mod can be there twice, once on and once off. */
  const isAlone = ({ base }: InstanceMod) => all.filter((mod) => mod.base === base).length === 1;
  const sayHow = (answer: { status: "ok" } | { status: "error"; error: CoreError }) => setRefused(answer.status === "ok" ? "" : answer.error.message);
  const saidBack = started?.isBack && !lastUpdate ? news : "";
  // The mods above it can move it out of the window, because they have updates again.
  const answer = useRef<HTMLParagraphElement>(null);
  useLayoutEffect(() => {
    if (saidBack) answer.current?.scrollIntoView({ block: "nearest" });
  }, [saidBack, newer.length]);

  const addMods = (
    <ButtonLink href={addressOfAddMods(id)} onClick={openHere}>
      <Icon size={16} strokeWidth={2.5}>
        <path d="M12 5v14M5 12h14" />
      </Icon>
      {say("mods.title")}
    </ButtonLink>
  );

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-mods.title")} className="instance-mods">
      <div className="instance-mods-tools">
        {all.length > 0 && <Search ref={search} label={say("instance-mods.filter")} typed={typed} onType={setTyped} />}
        <MoreMenu
          list={say("instance-mods.title")}
          groups={[
            [
              { name: say("apply.title.any"), onChoose: () => goToApplyTo(id) },
              ...(all.length > 0
                ? [
                  { name: say("presets.save"), onChoose: () => void askToSave() },
                  { name: say("instance-mods.check"), onChoose: check },
                ]
              : []),
            ],
            [
              ...(all.length > 0 ? [{ name: say("instance-mods.show-details"), on: hasDetails, onChange: setHasDetails }] : []),
              { name: say("instance-mods.open-folder"), onChoose: () => void commands.showModsFolder(id).then(sayHow) },
            ],
          ]}
        />
        {!isEmpty && addMods}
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
        {removed || (!started?.isBack && news) || (isChecked && newer.length === 0 && noneNewer())}
      </p>
      {isEmpty && (
        <div className="not-here-yet">
          <p>{say("instance-mods.none")}</p>
          {addMods}
        </div>
      )}
      {all.length > 0 && listed.length === 0 && (
        <div className="not-here-yet">
          <p>{say("instance-mods.no-match")}</p>
          <Button
            onClick={() => {
              setTyped("");
              // The button goes away.
              search.current?.focus();
            }}
          >
            {say("mods.show-all")}
          </Button>
        </div>
      )}
      {listed.length > 0 && (
        <Table label={say("instance-mods.title")} columns={columns(hasDetails)}>
          {listed.map((mod) => (
            <ModRow
              key={isAlone(mod) ? mod.base : mod.file}
              instance={id}
              mod={mod}
              isOn={switched[mod.file]?.isOn ?? willBeOn(mod)}
              isRunning={game !== undefined}
              waitsFor={waitsFor}
              isSwitching={mod.file in switched}
              // What stands above stays, so that the switch does not move away from the pointer.
              onTurn={(isOn) => void turn(mod, isOn).then(setRefused)}
              onRemove={() => setAsked(mod)}
              onKeep={() => {
                holdTheKeyboard(mod);
                void commands.changeMods(id, [mod.file], "keep").then(async (answer) => {
                  sayHow(answer);
                  // Its button stays then, and keeps the keyboard.
                  if (answer.status === "error") around.current = [];
                  await lookAtTheMods();
                });
              }}
              isNewer={isNewer(mod)}
              isLeft={isLeft(mod)}
              known={knownOf(mod)}
              hasDetails={hasDetails}
              onDetails={() => setShown(mod)}
              onPage={() => void commands.openModPage(mod.project!).then(sayHow)}
              task={going.find((task) => task.instance?.project && task.instance.project === mod.project)}
              isWaiting={going.length > 0}
              onUpdate={() => void begin(() => commands.updateMods(id, mod.project ?? null))}
              onChoose={() => setChoosing(mod)}
              onLetUpdate={() => {
                forgetTheLast();
                void commands.letModUpdate(id, mod.project!).then((answer) => {
                  sayHow(answer);
                  lookAgain();
                });
              }}
            />
          ))}
        </Table>
      )}
      {lastUpdate && (
        <div className="instance-mods-last">
          <p>{whatWasLast(lastUpdate)}</p>
          <UpdateButton
            words={say("instance-mods.go-back")}
            label={say(lastUpdate.preset != null ? "instance-mods.go-back-preset" : "instance-mods.go-back-which")}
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
      {shown && <ModDetails mod={shown} known={knownOf(shown)} onClose={() => setShown(undefined)} />}
      {choosing && (
        <ChooseVersion
          id={id}
          project={choosing.project!}
          name={choosing.name}
          isPinned={choosing.isPinned}
          onClose={() => setChoosing(undefined)}
          onBegun={(task) => {
            setChoosing(undefined);
            // Its row is another one once the version is there.
            wasPressed.current = true;
            setRemoved("");
            setRefused("");
            setStarted({ id: task, isBack: false });
          }}
        />
      )}
      {portable && (
        <SaveAsPreset
          instance={{ id, name }}
          portable={portable}
          onClose={() => setPortable(undefined)}
          onDone={(preset) => (window.location.hash = addressOfPreset(preset))}
        />
      )}
      {asked && (
        <RemoveMod
          id={id}
          mod={asked}
          isRunning={game !== undefined}
          onClose={() => {
            // The row is still there, and its menu has the keyboard.
            around.current = [];
            setAsked(undefined);
          }}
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
