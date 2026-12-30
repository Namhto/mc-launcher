import { useLayoutEffect, useRef, useState } from "react";
import { type AddedPacks, commands, type CoreError, type InstancePack, type PackFault, type RefusedPack, type Task } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { DropFiles } from "../parts/DropFiles";
import { Icon } from "../parts/Icon";
import { ModName, ModPicture } from "../parts/ModLooks";
import { type MenuAction, MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Search } from "../parts/Search";
import { someOf } from "../parts/someOf";
import { type Column, Table } from "../parts/Table";
import { UpdateButton } from "../parts/UpdateButton";
import { openHere } from "../shell/openHere";
import { addressOfAddPacks } from "../shell/route";
import { inShort, isGoing, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { say } from "../text/say";
import "./instanceMods.css";
import type { Known } from "./ModRow";
import { useInstancePacks } from "./useInstancePacks";

interface Props {
  id: string;
  tasks: Task[];
  /** How many packs it has, as far as the screen knows. */
  count: number;
}

/** How many files are named that are no packs. */
const NAMED = 3;

const REFUSED: Record<PackFault, (name: string) => string> = {
  noZip: (name) => say("instance-packs.refused.no-zip", { name }),
  damaged: (name) => say("instance-packs.refused.damaged", { name }),
  unsafe: (name) => say("instance-packs.refused.unsafe", { name }),
  noPack: (name) => say("instance-packs.refused.no-pack", { name }),
  // The core adds such a pack.
  unclear: (name) => say("instance-packs.refused.damaged", { name }),
};

/** Why a pack that is there may not be in the game. The core looks for the first two only while a file comes in. */
const FAULTS: Record<PackFault, () => string> = {
  noZip: () => say("instance-packs.no-pack"),
  unsafe: () => say("instance-packs.no-pack"),
  noPack: () => say("instance-packs.no-pack"),
  damaged: () => say("instance-packs.damaged"),
  unclear: () => say("instance-packs.unclear"),
};

/** A line for each of the first files, and one for the rest. */
function whyRefused(refused: RefusedPack[]): string {
  const said = refused.slice(0, NAMED).map(({ name, why }) => REFUSED[why](name));
  const more = refused.length - NAMED;
  if (more > 0) said.push(say("instance-packs.refused.more", { count: more }));
  return said.join("\n");
}

/** The one format that a pack is made for, or the first and the last. */
function Format({ of: { formats } }: { of: InstancePack }) {
  if (!formats) return say("instance-packs.no-format");
  const { from, to } = formats;
  return <code>{from === to ? from : `${from}–${to}`}</code>;
}

const columns = (hasDetails: boolean): Column[] => [
  { name: say("instance-packs.pack") },
  ...(hasDetails
    ? [
        { name: say("instance-packs.version"), width: "mods-wide mods-of-version" },
        { name: say("instance-packs.format"), width: "mods-wide mods-of-source" },
      ]
    : []),
  { name: say("instance-mods.status"), width: "mods-of-status" },
  { name: say("more-menu.title"), width: "mods-of-menu", isQuiet: true },
];

/** The resource packs of one instance, the ways to add one, and which have a newer version. */
export function InstancePacks({ id, tasks, count }: Props) {
  const ending = lastEnding(tasks);
  const { packs, of, updates, isChecked, problem, notChecked, lookAgain, checkNow } = useInstancePacks(id, ending);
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
  /** The number of the task that the player began here last. */
  const [started, setStarted] = useState<number>();
  const search = useRef<HTMLInputElement>(null);
  const part = useRef<HTMLElement>(null);
  /** The player has begun an update, and its button goes away once there is nothing more to do with it. */
  const wasPressed = useRef(false);
  useLayoutEffect(() => {
    if (!wasPressed.current || document.activeElement !== document.body) return;
    wasPressed.current = false;
    part.current?.focus({ preventScroll: true });
  });

  const all = packs ?? [];
  const isEmpty = !problem && (packs ? all.length === 0 : count === 0);
  const words = typed.trim().toLowerCase();
  const listed = all.filter(({ name }) => name.toLowerCase().includes(words));
  const knownOf = ({ file }: InstancePack): Known =>
    notChecked ? "notAsked" : updates?.known.includes(file) ? "yes" : updates?.unknown.includes(file) ? "no" : "asking";
  const isNewer = (pack: InstancePack) => !!pack.project && !!updates?.newer.includes(pack.project) && knownOf(pack) !== "no";
  const newer = all.filter(isNewer);
  const updating = tasks.filter(({ instance }) => instance?.id === id && instance.work === "updatePacks").filter(isGoing);
  /** Its row stays the same one when an update brings another file. A strange lockfile can name a project twice. */
  const keyOf = ({ project, file }: InstancePack) =>
    project && all.filter((pack) => pack.project === project).length === 1 ? `/${project}` : file;
  const last = tasks.find((task) => task.id === started);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const hasBrought = last?.state.type === "finished" && of === ending;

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
    // The player has closed the dialog, and what was said before is still true.
    if (!begun && refused.length === 0) return;
    setAnswers((before) => before + 1);
    before.current = all.map(({ file }) => file);
    setArrived(undefined);
    const notBegun = begun ? whyNotBegun({ status: "ok", data: begun }) : "";
    setRefused([notBegun, whyRefused(refused)].filter(Boolean).join("\n"));
    setStarted(begun?.type === "task" ? begun.data : undefined);
    // The button of the empty list goes away with it.
    if (begun && isEmpty) part.current?.focus({ preventScroll: true });
  };
  const update = async (project: string | null) => {
    wasPressed.current = true;
    before.current = undefined;
    setNotShown("");
    const answer = await commands.updatePacks(id, project);
    setAnswers((before) => before + 1);
    setRefused(whyNotBegun(answer));
    setStarted(answer.status === "ok" && answer.data.type === "task" ? answer.data.data : undefined);
  };
  /** What was said before is not the answer to what comes now. A task that goes on will still say how it went. */
  const check = () => {
    setNotShown("");
    setRefused("");
    if (last && !isGoing(last)) setStarted(undefined);
    checkNow();
  };
  const sayHow = (answer: { status: "ok" } | { status: "error"; error: CoreError }) => {
    // What was said before stays in its place.
    if (answer.status === "error") setAnswers((before) => before + 1);
    setNotShown(answer.status === "ok" ? "" : answer.error.message);
  };
  const choose = () => void add(() => commands.choosePacks(id));

  const browse = (
    <ButtonLink href={addressOfAddPacks(id)} onClick={openHere}>
      <Icon size={16} strokeWidth={2.5}>
        <path d="M12 5v14M5 12h14" />
      </Icon>
      {say("instance-packs.browse")}
    </ButtonLink>
  );

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-packs.title")} className="instance-mods">
      <DropFiles
        title={say("instance-packs.drop")}
        line={say("instance-packs.drop.line")}
        onDrop={() => void add(() => commands.addDroppedPacks(id))}
      />
      <div className="instance-mods-tools">
        {all.length > 0 && <Search ref={search} label={say("instance-packs.filter")} typed={typed} onType={setTyped} />}
        <MoreMenu
          list={say("instance-packs.title")}
          groups={[
            // The empty list has a button for it.
            isEmpty
              ? []
              : [
                  { name: say("instance-packs.add"), onChoose: choose },
                  ...(all.length > 0 ? [{ name: say("instance-mods.check"), onChoose: check }] : []),
                ],
            [
              ...(all.length > 0 ? [{ name: say("instance-packs.show-details"), on: hasDetails, onChange: setHasDetails }] : []),
              {
                name: say("instance-packs.open-folder"),
                onChoose: () => void commands.showPacksFolder(id).then(sayHow),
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
        <Problem>{problem || notChecked}</Problem>
        {(problem || notChecked) && (
          <Button
            onClick={() => {
              // The button goes away.
              part.current?.focus({ preventScroll: true });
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
            name={say("instance-packs.title")}
            task={updating.find((task) => !task.instance?.project)}
            isWaiting={updating.length > 0}
            onUpdate={() => void update(null)}
          />
        </div>
      )}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="instance-mods-news">
        {news || (isChecked && newer.length === 0 && say("instance-mods.none-newer"))}
      </p>
      {isEmpty && (
        <div className="not-here-yet">
          <p>
            {say("instance-packs.none")} {say("instance-packs.none.how")}
          </p>
          {browse}
          <Button onClick={choose}>{say("instance-packs.add")}</Button>
        </div>
      )}
      {all.length > 0 && listed.length === 0 && (
        <div className="not-here-yet">
          <p>{say("instance-packs.no-match")}</p>
          <Button
            onClick={() => {
              setTyped("");
              // The button goes away.
              search.current?.focus();
            }}
          >
            {say("instance-packs.show-all")}
          </Button>
        </div>
      )}
      {listed.length > 0 && (
        <Table
          label={say("instance-packs.title")}
          columns={columns(hasDetails)}
        >
          {listed.map((pack) => (
            <PackRow
              key={keyOf(pack)}
              instance={id}
              pack={pack}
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
    </section>
  );
}

interface RowProps {
  instance: string;
  pack: InstancePack;
  /** Whether the versions and formats are shown. */
  hasDetails: boolean;
  /** Whether it was just added. */
  isNew: boolean;
  /** Whether it has a newer build. */
  isNewer: boolean;
  known: Known;
  /** The update of this pack alone, while it goes on. */
  task: Task | undefined;
  /** Another update goes on. */
  isWaiting: boolean;
  onUpdate: () => void;
  onPage: () => void;
}

function statusOf({ project }: InstancePack, known: Known): string {
  if (!project) return say("instance-mods.by-hand");
  if (known === "yes") return say("instance-mods.up-to-date");
  if (known === "no") return say("instance-mods.not-known");
  return known === "asking" ? say("instance-mods.looking") : say("mods.installed");
}

function PackRow({ instance, pack, hasDetails, isNew, isNewer, known, task, isWaiting, onUpdate, onPage }: RowProps) {
  const { file, name, description, fault, stamp, project, version, shownFile, stage } = pack;
  const actions: MenuAction[] = isNewer && !isWaiting ? [{ name: say("instance-packs.update-this"), onChoose: onUpdate }] : [];
  if (project && known !== "no") actions.push({ name: say("instance-mods.open-page"), onChoose: onPage });
  const format = <Format of={pack} />;
  const row = useRef<HTMLTableRowElement>(null);
  useLayoutEffect(() => {
    if (isNew) row.current?.scrollIntoView({ block: "nearest" });
  }, [isNew]);
  return (
    <tr ref={row} aria-label={name}>
      <th scope="row">
        <div className="mods-name">
          <ModPicture of={{ instance, pack: file, stamp }} />
          <div>
            <ModName name={name} stage={stage} />
            {fault ? (
              <span className="mods-line packs-fault">{FAULTS[fault]()}</span>
            ) : (
              description && (
                <span className="mods-line mods-does" title={description}>
                  {description}
                </span>
              )
            )}
            {/* A narrow window has no room for two more columns. */}
            {hasDetails && (
              <span className="mods-line mods-narrow">
                {version && <code>{version}</code>}
                <code>{shownFile}</code>
                <span>
                  {say("instance-packs.format")}: {format}
                </span>
              </span>
            )}
          </div>
        </div>
      </th>
      {hasDetails && (
        <>
          <td className="mods-wide">
            <span className="mods-version">
              {version && <code>{version}</code>}
              <code>{shownFile}</code>
            </span>
          </td>
          <td className="mods-wide mods-quiet">{format}</td>
        </>
      )}
      <td className="mods-quiet">
        <span className={isNewer && !task ? "mods-state mods-newer" : "mods-state"}>
          {task ? inShort(task) : isNewer ? say("instance-mods.newer") : statusOf(pack, known)}
        </span>
      </td>
      <td>{actions.length > 0 && <MoreMenu of={name} groups={[actions]} />}</td>
    </tr>
  );
}
