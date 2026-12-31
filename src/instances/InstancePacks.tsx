import { useLayoutEffect, useRef, useState } from "react";
import { type AddedPacks, commands, type CoreError, IRIS, type InstancePack, type PackKind, type Portable, type RefusedPack, type RunningGame, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { DropFiles } from "../parts/DropFiles";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Search } from "../parts/Search";
import { someOf } from "../parts/someOf";
import { type Column, Table } from "../parts/Table";
import { UpdateButton } from "../parts/UpdateButton";
import { openHere } from "../shell/openHere";
import { addressOfBrowse, goToPreset } from "../shell/route";
import { isGoing, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { PresetComes } from "../presets/ApplyAPreset";
import { SaveAsPreset } from "../presets/PresetDialogs";
import { isApplying, lastApplied, useSaysTheLastApplied } from "../presets/lastApplied";
import { lastEnding } from "../tasks/useTasks";
import { say } from "../text/say";
import "./instanceMods.css";
import { hideIris, isIrisHidden, showIris } from "./hiddenIris";
import type { Known } from "./ModRow";
import { NeedsIris } from "./NeedsIris";
import { PACKS } from "./packKinds";
import { PackRow } from "./PackRow";
import { CopyPacks } from "./CopyPacks";
import { RemovePack } from "./RemovePack";
import { useInstancePacks } from "./useInstancePacks";
import { useIris } from "./useIris";

interface Props {
  id: string;
  name: string;
  kind: PackKind;
  tasks: Task[];
  /** The game of the instance, while it runs. */
  game: RunningGame | undefined;
  /** Whether the packs have an order here. Resource packs without one are chosen in the game, and a shader pack is the only one that is on. */
  isOrdered: boolean;
  /** The version of the game, and whether the instance has Fabric. */
  version: string;
  hasLoader: boolean;
  /** How many mods it has. */
  mods: number;
  /** How many packs it has, as far as the screen knows. */
  count: number;
  /** A pack has gone, and the instance has another number of them. */
  onRemoved: () => void;
}

/** How many files are named that are no packs. */
const NAMED = 3;

/** A line for each of the first files, and one for the rest. */
function whyRefused(refused: RefusedPack[], kind: PackKind): string {
  const said = refused.slice(0, NAMED).map(({ name, why }) => PACKS[kind].refused[why](name));
  const more = refused.length - NAMED;
  if (more > 0) said.push(say("instance-packs.refused.more", { count: more }));
  return said.join("\n");
}

/** Whether the game uses a pack at its next start. */
const willBeOn = ({ isOn, waiting }: InstancePack) => (waiting ? waiting === "turnOn" : isOn);

const columns = (kind: PackKind, hasDetails: boolean, isOrdered: boolean, hasSwitch: boolean): Column[] => [
  ...(!isOrdered ? [] : [{ name: say("instance-packs.order"), width: "packs-of-place" }]),
  { name: say("instance-packs.pack") },
  ...(hasDetails
    ? [
        { name: say("instance-packs.version"), width: "mods-wide mods-of-version" },
        ...(PACKS[kind].hasFormats ? [{ name: say("instance-packs.format"), width: "mods-wide mods-of-source" }] : []),
      ]
    : []),
  { name: say("instance-mods.status"), width: "mods-of-status" },
  ...(!hasSwitch ? [] : [{ name: say("instance-mods.on"), width: "mods-of-switch" }]),
  { name: say("more-menu.title"), width: "mods-of-menu", isQuiet: true },
];

/** The packs of one kind of an instance: which are on and which wins, the ways to add one, and which have a newer version. */
export function InstancePacks({ id, name, kind, tasks, game, isOrdered, version, hasLoader, mods, count, onRemoved }: Props) {
  const about = PACKS[kind];
  // The game has changed which are on, and what the player has done meanwhile is done when it has ended.
  const ending = `${lastEnding(tasks)} ${game?.since}`;
  const looked = useInstancePacks(id, kind, ending);
  const { packs, of, updates, isChecked, problem, notChecked, switched, lookAgain, checkNow, lookAtThePacks, turn, move } = looked;
  /** Shader packs do nothing without Iris. The player can put away what is said about it. */
  const isShader = kind === "shader";
  const hasSwitch = isOrdered || isShader;
  const [isHidden, setHidden] = useState(() => isIrisHidden(id));
  const iris = useIris(isShader ? id : undefined, !isHidden, `${ending} ${hasLoader}`);
  const waitsForIris = isShader && iris.isThere === false;
  const isIrisShown = waitsForIris && !isHidden;
  /** Often the same thing keeps both answers away, and it is said once. */
  const unanswered = [...new Set([problem || notChecked, isIrisShown ? iris.problem : ""])].filter(Boolean).join("\n");
  const [typed, setTyped] = useState("");
  const [hasDetails, setHasDetails] = useState(false);
  const [refused, setRefused] = useState("");
  /** Counts the answers, because the same one can come twice and is news each time. */
  const [answers, setAnswers] = useState(0);
  const [notShown, setNotShown] = useState("");
  /** The files that were there when the task began, until it is known what it has brought. */
  const before = useRef<string[]>(undefined);
  /** The first pack that the task has brought. */
  const [arrived, setArrived] = useState<string>();
  /** The number of the task that the player began here last, or of the preset that they applied before they came here. */
  const [started, setStarted] = useState(() => (lastApplied()?.instance === id ? lastApplied()!.task : undefined));
  useSaysTheLastApplied(id, tasks);
  const search = useRef<HTMLInputElement>(null);
  const part = useRef<HTMLElement>(null);
  /** The player has begun an update, and its button goes away once there is nothing more to do with it. */
  const wasPressed = useRef(false);
  /** The pack that the question is about, and the name of the one that the player has removed. */
  const [asked, setAsked] = useState<InstancePack>();
  const [removed, setRemoved] = useState("");
  /** What goes into a preset, while the player is asked for its name. */
  const [portable, setPortable] = useState<Portable>();
  /** The question is open which packs of another instance are copied. */
  const [isCopying, setCopying] = useState(false);
  /** The file of the pack that the player has moved or turned on last, and whether it comes into view when it is there. */
  const [placed, setPlaced] = useState<string>();
  const isToBeSeen = useRef(false);
  /** The rows that get the keyboard when one is gone or has other buttons: itself, those after it, those before. */
  const around = useRef<string[]>([]);
  useLayoutEffect(() => {
    if (document.activeElement !== document.body) return;
    const rows = [...(part.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
    const isHeld = around.current.length > 0;
    const next = around.current.map((key) => rows.find((row) => row.dataset.row === key)).find(Boolean);
    around.current = [];
    if (next) return next.focus();
    // The filter shows no other one, or there is none left.
    if (isHeld && search.current) return search.current.focus();
    if (!isHeld && !wasPressed.current) return;
    wasPressed.current = false;
    part.current?.focus({ preventScroll: true });
  });

  const all = packs ?? [];
  const isEmpty = !problem && (packs ? all.length === 0 : count === 0);
  const words = typed.trim().toLowerCase();
  const listed = all.filter(({ name }) => name.toLowerCase().includes(words));
  // They come first, and the filter changes nothing about their places.
  const on = !isOrdered ? [] : all.filter(({ isOn }) => isOn);
  const placeOf = (pack: InstancePack | undefined) => (pack && on.includes(pack) ? on.indexOf(pack) + 1 : undefined);
  const place = placeOf(all.find(({ file }) => file === placed));
  const isOfThis = (task: Task) => task.instance?.id === id && ["launch", about.updating].includes(task.instance.work);
  const work = tasks.find((task) => isGoing(task) && isOfThis(task))?.instance?.work;
  /** The other shader packs go off with the press that turns this one on. */
  const turnedOn = isShader && placed && switched[placed]?.isOn ? placed : undefined;
  const isTurnedOn = (pack: InstancePack) => (turnedOn ? pack.file === turnedOn : (switched[pack.file]?.isOn ?? willBeOn(pack)));
  /** While one that the game still draws with goes off or away, its row says what comes. */
  const isNoneOn = !all.some((pack) => pack.isOn || isTurnedOn(pack));
  const waitsFor = work && say(work === "launch" ? "instance-mods.wait-start" : "instance-packs.wait");
  const knownOf = ({ file }: InstancePack): Known =>
    notChecked ? "notAsked" : updates?.known.includes(file) ? "yes" : updates?.unknown.includes(file) ? "no" : "asking";
  const isNewer = (pack: InstancePack) => !!pack.project && !!updates?.newer.includes(pack.project) && knownOf(pack) !== "no";
  const newer = all.filter(isNewer);
  const updating = tasks.filter(({ instance }) => instance?.id === id && instance.work === about.updating).filter(isGoing);
  /** Its row stays the same one when an update brings another file. A strange lockfile can name a project twice. */
  const keyOf = ({ project, file }: InstancePack) =>
    project && all.filter((pack) => pack.project === project).length === 1 ? `/${project}` : file;
  const holdTheKeyboard = (pack: InstancePack) => {
    const keys = listed.map(keyOf);
    const at = keys.indexOf(keyOf(pack));
    around.current = [...keys.slice(at), ...keys.slice(0, at).reverse()];
  };
  const last = tasks.find((task) => task.id === started);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const hasBrought = last?.state.type === "finished" && of === ending;

  // A row takes the keyboard along to its new place.
  useLayoutEffect(() => {
    if (isToBeSeen.current) document.activeElement?.closest("[data-row]")?.scrollIntoView({ block: "nearest" });
    isToBeSeen.current = false;
  }, [packs]);

  // What was added comes into view, unless there is something to read about the others.
  useLayoutEffect(() => {
    const had = before.current;
    if (!hasBrought || !packs || !had) return;
    before.current = undefined;
    const first = packs.find(({ file }) => !had.includes(file));
    if (!first || refused) return;
    if (!first.name.toLowerCase().includes(words)) setTyped("");
    setArrived(first.file);
  }, [hasBrought, packs, refused, words]);

  const add = async (ask: () => Promise<{ status: "ok"; data: AddedPacks } | { status: "error"; error: CoreError }>) => {
    const answer = await ask();
    setNotShown("");
    if (answer.status === "error") {
      setAnswers((before) => before + 1);
      setStarted(undefined);
      return setRefused(answer.error.message);
    }
    const { begun, refused } = answer.data;
    if (begun) setRemoved("");
    // The player has closed the dialog, and what was said before is still true.
    if (!begun && refused.length === 0) return;
    setAnswers((before) => before + 1);
    before.current = all.map(({ file }) => file);
    setArrived(undefined);
    const notBegun = begun ? whyNotBegun({ status: "ok", data: begun }) : "";
    setRefused([notBegun, whyRefused(refused, kind)].filter(Boolean).join("\n"));
    setStarted(begun?.type === "task" ? begun.data : undefined);
    // What the empty list says goes away with it.
    if (begun && isEmpty) part.current?.focus({ preventScroll: true });
  };
  const update = async (project: string | null) => {
    wasPressed.current = true;
    before.current = undefined;
    setNotShown("");
    setRemoved("");
    const answer = await commands.updatePacks(id, kind, project);
    setAnswers((before) => before + 1);
    setRefused(whyNotBegun(answer));
    setStarted(answer.status === "ok" && answer.data.type === "task" ? answer.data.data : undefined);
  };
  const adding = tasks.findLast(({ instance }) => instance?.id === id && instance.work === "mods" && instance.project === IRIS);
  const addIris = async (despite: boolean) => {
    wasPressed.current = true;
    before.current = undefined;
    setNotShown("");
    setRemoved("");
    const answer = await commands.addIris(id, despite);
    setAnswers((before) => before + 1);
    setRefused(whyNotBegun(answer));
    setStarted(answer.status === "ok" && answer.data.type === "task" ? answer.data.data : undefined);
  };
  /** What was said before is not the answer to what comes now. A task that goes on will still say how it went. */
  const check = () => {
    setNotShown("");
    setRefused("");
    setRemoved("");
    if (last && !isGoing(last)) setStarted(undefined);
    checkNow();
  };
  const sayHow = (answer: { status: "ok" } | { status: "error"; error: CoreError }) => {
    // What was said before stays in its place, so that no button moves away from the pointer.
    if (answer.status === "error") setAnswers((before) => before + 1);
    setNotShown(answer.status === "ok" ? "" : answer.error.message);
  };
  const choose = () => void add(() => commands.choosePacks(id, kind));
  const askToSave = async () => {
    const answer = await commands.modsForPreset(id);
    if (answer.status === "error") return sayHow(answer);
    setNotShown("");
    setPortable(answer.data);
  };

  const browse = (
    <ButtonLink href={addressOfBrowse(about.browse, id)} onClick={openHere}>
      <Icon size={16} strokeWidth={2.5}>
        <path d="M12 5v14M5 12h14" />
      </Icon>
      {say("instance-packs.browse")}
    </ButtonLink>
  );

  return (
    <section ref={part} tabIndex={-1} aria-label={about.title()} className="instance-mods">
      <DropFiles
        title={about.drop()}
        line={about.dropLine()}
        onDrop={() => void add(() => commands.addDroppedPacks(id, kind))}
      />
      <div className="instance-mods-tools">
        {all.length > 0 && <Search ref={search} label={about.filter()} typed={typed} onType={setTyped} />}
        <MoreMenu
          list={about.title()}
          groups={[
            [
              { name: say("instance-packs.add"), onChoose: choose },
              { name: say("copy-packs.menu"), onChoose: () => setCopying(true) },
              // The Mods tab has it where there are mods, for them and the packs together.
              ...(all.length > 0 && (!hasLoader || mods === 0) ? [{ name: say("presets.save-packs"), onChoose: () => void askToSave() }] : []),
              ...(all.length > 0 ? [{ name: say("instance-mods.check"), onChoose: check }] : []),
            ],
            ...(waitsForIris && isHidden
              ? [
                  [
                    {
                      name: say("needs-iris.show"),
                      onChoose: () => {
                        showIris(id);
                        setHidden(false);
                      },
                    },
                  ],
                ]
              : []),
            [
              ...(all.length > 0 ? [{ name: about.details(), on: hasDetails, onChange: setHasDetails }] : []),
              {
                name: about.openFolder(),
                onChoose: () => void commands.showPacksFolder(id, kind).then(sayHow),
              },
            ],
          ]}
        />
        {!isEmpty && browse}
      </div>
      <Problem key={answers} toView>
        {notShown || [refused, failed].filter(Boolean).join("\n")}
      </Problem>
      {/* Without an answer about updates the packs are there all the same. */}
      <div className="problem-and-button">
        <Problem>{unanswered}</Problem>
        {unanswered && (
          <Button
            onClick={() => {
              // The button goes away.
              part.current?.focus({ preventScroll: true });
              lookAgain();
              iris.lookAgain();
            }}
          >
            {say("browse.try-again")}
          </Button>
        )}
      </div>
      {isIrisShown && (
        <NeedsIris
          version={version}
          hasLoader={hasLoader}
          plan={iris.plan}
          isUnknown={iris.problem !== ""}
          task={adding && isGoing(adding) ? adding : undefined}
          isDone={adding?.state.type === "finished" && iris.of !== `${ending} ${hasLoader}`}
          onAdd={(despite) => void addIris(despite)}
          onHide={() => {
            // The buttons go away.
            wasPressed.current = true;
            hideIris(id);
            setHidden(true);
          }}
        />
      )}
      {newer.length > 0 && (
        <div className="instance-mods-notice">
          <p>
            <strong>{say("instance-mods.updates", { count: newer.length })}</strong> {someOf(newer.map(({ name }) => name))}
          </p>
          <UpdateButton
            words={say("instance-mods.update-all")}
            label={say("instance-mods.update-all")}
            name={about.title()}
            task={updating.find((task) => !task.instance?.project)}
            isWaiting={updating.length > 0}
            onUpdate={() => void update(null)}
          />
        </div>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="instance-mods-news">
        {removed || news || (isChecked && newer.length === 0 && say("instance-mods.none-newer"))}
      </p>
      {isEmpty && isApplying(tasks, id) && <PresetComes />}
      {isEmpty && !isApplying(tasks, id) && (
        <div className="not-here-yet">
          <p>
            {about.none()} {say("instance-packs.none.how")}
          </p>
          {browse}
        </div>
      )}
      {all.length > 0 && listed.length === 0 && (
        <div className="not-here-yet">
          <p>{about.noMatch()}</p>
          <Button
            onClick={() => {
              setTyped("");
              // The button goes away.
              search.current?.focus();
            }}
          >
            {about.showAll()}
          </Button>
        </div>
      )}
      {listed.length > 0 && (
        <Table label={about.title()} columns={columns(kind, hasDetails, isOrdered, hasSwitch)}>
          {listed.map((pack) => (
            <PackRow
              key={keyOf(pack)}
              instance={id}
              kind={kind}
              pack={pack}
              row={keyOf(pack)}
              place={placeOf(pack)}
              of={on.length}
              isOn={isTurnedOn(pack)}
              isOrdered={isOrdered}
              hasSwitch={hasSwitch}
              isRunning={game !== undefined}
              waitsForIris={waitsForIris}
              waitsFor={waitsFor}
              isSwitching={pack.file in switched}
              onTurn={(isOn) => {
                if (isOn) setPlaced(pack.file);
                // It wins now, so it goes to the top. A pointer stays where the next switch is.
                isToBeSeen.current = document.activeElement?.matches(":focus-visible") ?? false;
                void turn(pack, isOn).then(sayHow);
              }}
              onMove={(isUp) => {
                setPlaced(pack.file);
                isToBeSeen.current = true;
                void move(pack, isUp).then(sayHow);
              }}
              onRemove={() => setAsked(pack)}
              onKeep={() => {
                holdTheKeyboard(pack);
                void commands.changePack(id, kind, pack.file, "keep").then(async (answer) => {
                  sayHow(answer);
                  // Its button stays then, and keeps the keyboard.
                  if (answer.status === "error") around.current = [];
                  await lookAtThePacks();
                });
              }}
              hasDetails={hasDetails}
              isNew={pack.file === arrived}
              isNewer={isNewer(pack)}
              known={knownOf(pack)}
              task={updating.find((task) => task.instance?.project && task.instance.project === pack.project)}
              isWaiting={updating.length > 0}
              onUpdate={() => void update(pack.project ?? null)}
              onPage={() => void commands.openModPage(pack.project!).then(sayHow)}
            />
          ))}
        </Table>
      )}
      {!hasSwitch && listed.length > 0 && <p className="packs-order">{say("instance-packs.in-game")}</p>}
      {isShader && listed.length > 0 && (all.length > 1 || isNoneOn) && (
        <p className="packs-order">{say(isNoneOn ? "instance-shaders.none-on" : "instance-shaders.one-at-a-time")}</p>
      )}
      {waitsForIris && isHidden && <p className="packs-order">{say("needs-iris.needed")}</p>}
      {on.length > 1 && <p className="packs-order">{game ? say("instance-packs.order-later") : say("instance-packs.which-wins")}</p>}
      <p role="status" className="only-heard">
        {place && say("instance-packs.place", { name: all.find(({ file }) => file === placed)!.name, place, count: on.length })}
      </p>
      {isCopying && (
        <CopyPacks
          id={id}
          kind={kind}
          version={version}
          isTurnedOn={hasSwitch}
          onClose={() => setCopying(false)}
          onCopy={(from, files) => {
            setCopying(false);
            void add(() => commands.copyPacks(id, kind, from, files));
          }}
        />
      )}
      {portable && (
        <SaveAsPreset instance={{ id, name }} portable={portable} isForPacks onClose={() => setPortable(undefined)} onDone={goToPreset} />
      )}
      {asked && (
        <RemovePack
          id={id}
          kind={kind}
          pack={asked}
          isRunning={game !== undefined}
          isInUse={isShader && asked.isOn && isTurnedOn(asked)}
          onClose={() => {
            // The row is still there, and its menu has the keyboard.
            around.current = [];
            setAsked(undefined);
          }}
          onDone={() => {
            holdTheKeyboard(asked);
            setAsked(undefined);
            setNotShown("");
            setRefused("");
            // While the game runs, its row says it.
            setRemoved(game ? "" : say("remove-mod.done", { names: asked.name }));
            void lookAtThePacks().then(onRemoved);
          }}
        />
      )}
    </section>
  );
}
