import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Begun, commands, type CoreError, type InstanceWork, type Task, type World, type WorldBackup, type WorldMode } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { ModPicture } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Table } from "../parts/Table";
import { UpdateButton } from "../parts/UpdateButton";
import { openHere } from "../shell/openHere";
import { addressOfInstance, addressOfWorld, goBackToInstance, goToWorld } from "../shell/route";
import { size } from "../tasks/format";
import { isGoing, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { day } from "../text/day";
import { say } from "../text/say";
import "./instanceMods.css";
import "./instanceWorlds.css";
import { useWorlds } from "./useWorlds";
import { WorldBackups } from "./WorldBackups";
import { WorldDetails } from "./WorldDetails";
import { DeleteBackup, DeleteWorld, RestoreBackup } from "./WorldDialogs";
import { WorldLines } from "./WorldLines";
import { calledOf } from "./worldsInWords";

interface Props {
  id: string;
  tasks: Task[];
  /** When its game began to run, while it does. */
  since: number | undefined;
  /** How many worlds it has, as far as the screen knows. */
  count: number;
  /** The folder of the world whose details are open. */
  folder: string | undefined;
}

/** What there is to say about the last thing that the player did here. */
interface Told {
  /** Where they did it: the folder of the world whose details were open, or nothing for the list. */
  at: string | undefined;
  /** The same words can come twice, and are news each time. */
  number: number;
  refused?: string;
  news?: string;
  /** The number of the task that it began. */
  task?: number;
}

type Asked = { type: "deleteWorld"; world: World } | { type: "restore" | "deleteBackup"; backup: WorldBackup };

const MODES: Record<WorldMode, () => string> = {
  survival: () => say("instance-worlds.survival"),
  creative: () => say("instance-worlds.creative"),
  adventure: () => say("instance-worlds.adventure"),
  spectator: () => say("instance-worlds.spectator"),
  hardcore: () => say("instance-worlds.hardcore"),
};

/** What the button of a world shows. That a world comes back stands beside its backup. */
const OF_A_WORLD: InstanceWork[] = ["backUpWorld", "deleteWorld"];
const ALL_WORK: InstanceWork[] = [...OF_A_WORLD, "restoreWorld"];

const columns = () => [
  { name: say("instance-worlds.world") },
  { name: say("instance-worlds.mode"), width: "worlds-of-mode" },
  { name: say("instance-worlds.last-played"), width: "worlds-of-day" },
  { name: say("instance-worlds.size"), width: "worlds-of-size" },
  { name: say("more-menu.title"), width: "worlds-of-actions", isQuiet: true },
];

/** The worlds of an instance with the backups of those that were deleted, or one of the worlds with its own backups. */
export function InstanceWorlds({ id, tasks, since, count, folder }: Props) {
  const { worlds, backups, problem, areUnknown, lookAgain } = useWorlds(id, `${lastEnding(tasks)} ${since}`);
  const part = useRef<HTMLElement>(null);
  const [told, setTold] = useState<Told>();
  const [asked, setAsked] = useState<Asked>();
  const tell = (more: Omit<Told, "number" | "at"> & { at?: string | undefined }) => setTold((before) => ({ at: folder, number: (before?.number ?? 0) + 1, ...more }));

  const last = told?.at === folder ? told : undefined;
  const task = tasks.find((one) => one.id === last?.task);
  const going = tasks.find((one) => isGoing(one) && one.instance?.id === id && ALL_WORK.includes(one.instance.work));
  // The player left the tab and is back, and wants to know how it ends as well.
  if (going && !told) tell({ task: going.id });

  // What was said is old news when the player comes back, because the list is new then. What goes on is none yet,
  // and why something failed they may not have seen.
  const begun = tasks.find((one) => one.id === told?.task);
  const isKept = begun !== undefined && (isGoing(begun) || begun.state.type === "failed");
  useEffect(() => {
    const forget = () => setTold((before) => before && { at: before.at, number: before.number, ...(isKept && { task: before.task! }) });
    window.addEventListener("focus", forget);
    return () => window.removeEventListener("focus", forget);
  }, [isKept]);

  /** The row that is about to go, and those that get the keyboard then: the ones after it, then the ones before. */
  const leaving = useRef<{ row: string; next: string[] }>(undefined);
  /** What has the keyboard only because its row went. */
  const heir = useRef<HTMLElement | null>(null);
  const rows = () => [...(part.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
  const holdTheKeyboard = (row: string) => {
    const keys = rows().map((one) => one.dataset.row!);
    const at = keys.indexOf(row);
    leaving.current = { row, next: [...keys.slice(at + 1), ...keys.slice(0, Math.max(at, 0)).reverse()] };
  };
  useLayoutEffect(() => {
    const left = leaving.current;
    if (!left || rows().some((row) => row.dataset.row === left.row)) return;
    leaving.current = undefined;
    if (document.activeElement !== document.body) return;
    const next = left.next.map((key) => rows().find((row) => row.dataset.row === key)).find(Boolean);
    heir.current = next ?? part.current;
    heir.current?.focus({ preventScroll: !next });
  }, [worlds, backups, folder]);

  // The world that has come back is what the player wants to see next, wherever it stands in the list.
  const [brought, setBrought] = useState<{ task: number; folder: string }>();
  const worldsBefore = useRef(worlds);
  useLayoutEffect(() => {
    const were = worldsBefore.current;
    worldsBefore.current = worlds;
    if (!were || !worlds || task?.instance?.work !== "restoreWorld" || task.state.type !== "finished") return;
    const [one, ...others] = worlds.filter((now) => !were.some((was) => was.folder === now.folder));
    if (!one || others.length > 0) return;
    setBrought({ task: task.id, folder: one.folder });
    const at = document.activeElement;
    // Whoever does something else meanwhile stays there.
    if (folder !== undefined || !(at === document.body || at === heir.current || at?.closest(".world-backup"))) return;
    leaving.current = undefined;
    const row = rows().find((row) => row.dataset.row === one.folder);
    row?.scrollIntoView({ block: "nearest" });
    row?.querySelector("a")?.focus({ preventScroll: true });
  }, [worlds, task, folder]);

  const world = worlds?.find((one) => one.folder === folder);
  const isGone = folder !== undefined && worlds !== undefined && !world;
  // Such as one that the player deleted in the folder meanwhile.
  useEffect(() => {
    if (isGone) goBackToInstance(id, "worlds");
  }, [isGone, id]);
  // Whoever comes back from the details is at the world again.
  const before = useRef(folder);
  useLayoutEffect(() => {
    const was = before.current;
    before.current = folder;
    if (was === undefined || folder !== undefined || document.activeElement !== document.body) return;
    const row = rows().find((one) => one.dataset.row === was);
    (row?.querySelector("a") ?? part.current)?.focus();
  }, [folder]);

  const begin = (ask: Promise<{ status: "ok"; data: Begun } | { status: "error"; error: CoreError }>) =>
    void ask.then((answer) => {
      const task = answer.status === "ok" && answer.data.type === "task" ? answer.data.data : undefined;
      tell({ refused: whyNotBegun(answer), ...(task !== undefined && { task }) });
    });
  const show = async (which: string, ask: Promise<{ status: "ok" } | { status: "error"; error: CoreError }>) => {
    const answer = await ask;
    tell(answer.status === "ok" ? {} : { refused: answer.error.message });
    if (answer.status === "ok") return;
    // It may not be there any more.
    holdTheKeyboard(which);
    lookAgain();
  };
  const workOn = (one: World) =>
    tasks.find((task) => isGoing(task) && task.instance?.id === id && task.instance.project === one.folder && OF_A_WORLD.includes(task.instance.work));

  const failed = task?.state.type === "failed" ? lineOf(task) : "";
  const news = last?.news || (task && !isGoing(task) && !failed ? lineOf(task) : "");
  const isEmpty = !areUnknown && (worlds ? worlds.length === 0 : count === 0);
  const isShared = ({ name }: World) => worlds!.filter((one) => one.name === name).length > 1;
  const ofDeleted = backups?.filter((backup) => backup.world == null) ?? [];
  const actions = {
    restoring: going?.instance?.work === "restoreWorld" ? going : undefined,
    onRestore: (backup: WorldBackup) => {
      if (backup.world != null) return setAsked({ type: "restore", backup });
      holdTheKeyboard(backup.file);
      begin(commands.restoreWorld(id, backup.file, "new"));
    },
    onShow: () => void show("", commands.showBackupsFolder(id)),
    onDelete: (backup: WorldBackup) => setAsked({ type: "deleteBackup", backup }),
  };
  const close = () => setAsked(undefined);

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-worlds.title")} className="instance-mods">
      <Problem key={last?.number} toView>
        {last?.refused || failed}
      </Problem>
      <div className="problem-and-button">
        <Problem>{problem}</Problem>
        {problem && (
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
      {/* It has its place from the beginning, so that no button moves with the news. */}
      <div className={news ? "worlds-bar worlds-bar-told" : "worlds-bar"}>
        {world && (
          <a className="screen-back" href={addressOfInstance(id, "worlds")} onClick={openHere}>
            <Icon size={14}>
              <path d="M19 12H5M11 18l-6-6 6-6" />
            </Icon>
            <span>{say("instance-worlds.title")}</span>
          </a>
        )}
        {/* Both stay, so that a screen reader hears what appears in them. The size of large worlds takes a moment. */}
        <p role="status" className="worlds-looking">
          {!worlds && !areUnknown && count > 0 && <span>{say("instance-worlds.looking")}</span>}
        </p>
        <p role="status" className="instance-mods-news worlds-news">
          {news && <span>{news}</span>}
        </p>
        {news && world && brought && brought.task === task?.id && (
          <a className="worlds-brought" href={addressOfWorld(id, brought.folder)} onClick={openHere}>
            {say("instance-worlds.brought")}
          </a>
        )}
      </div>
      {world && (
        <WorldDetails
          key={world.folder}
          instance={id}
          world={world}
          isShared={isShared(world)}
          backups={backups?.filter((backup) => backup.world === world.folder)}
          task={workOn(world)}
          onBackUp={() => begin(commands.backUpWorld(id, world.folder))}
          onShowWorld={() => void show(world.folder, commands.showWorldFolder(id, world.folder))}
          onDeleteWorld={() => setAsked({ type: "deleteWorld", world })}
          {...actions}
        />
      )}
      {folder === undefined && isEmpty && (
        <div className="not-here-yet">
          <p>{say("instance-worlds.none")}</p>
        </div>
      )}
      {folder === undefined && worlds && worlds.length > 0 && (
        <>
          <Table label={say("instance-worlds.title")} columns={columns()}>
            {worlds.map((one) => (
              <WorldRow
                key={one.folder}
                instance={id}
                world={one}
                isShared={isShared(one)}
                task={workOn(one)}
                onBackUp={() => begin(commands.backUpWorld(id, one.folder))}
                onShow={() => void show(one.folder, commands.showWorldFolder(id, one.folder))}
                onDelete={() => setAsked({ type: "deleteWorld", world: one })}
              />
            ))}
          </Table>
          <p className="packs-order">{say("instance-worlds.stay")}</p>
        </>
      )}
      {folder === undefined && ofDeleted.length > 0 && <WorldBackups backups={ofDeleted} areOfDeleted {...actions} />}
      {asked?.type === "deleteWorld" && (
        <DeleteWorld
          id={id}
          world={asked.world}
          onClose={close}
          onBegun={(begun) => {
            close();
            holdTheKeyboard(asked.world.folder);
            // The list shows how far it is, and its backup when it is done.
            tell({ at: undefined, task: begun });
            if (folder !== undefined) goBackToInstance(id, "worlds");
          }}
        />
      )}
      {asked?.type === "restore" && (
        <RestoreBackup
          id={id}
          backup={asked.backup}
          onClose={close}
          onBegun={(begun) => {
            close();
            tell({ task: begun });
          }}
        />
      )}
      {asked?.type === "deleteBackup" && (
        <DeleteBackup
          id={id}
          backup={asked.backup}
          onClose={close}
          onDone={() => {
            holdTheKeyboard(asked.backup.file);
            close();
            tell({ news: say("backups.deleted") });
            lookAgain();
          }}
        />
      )}
    </section>
  );
}

interface OfARow {
  instance: string;
  world: World;
  /** Another world has the same name. */
  isShared: boolean;
  /** What goes on for it. */
  task: Task | undefined;
  onBackUp: () => void;
  onShow: () => void;
  onDelete: () => void;
}

function WorldRow({ instance, world, isShared, task, onBackUp, onShow, onDelete }: OfARow) {
  const { folder, name, mode, lastPlayed, picture } = world;
  const called = calledOf(world, isShared);
  return (
    <tr aria-label={called} data-row={folder} tabIndex={-1}>
      <th scope="row">
        <div className="mods-name">
          <ModPicture of={picture != null ? { instance, world: folder, stamp: picture } : undefined} />
          <div>
            <a className="row-name-short world-link" title={name} href={addressOfWorld(instance, folder)} onClick={openHere}>
              {name}
            </a>
            <WorldLines world={world} isShared={isShared} />
          </div>
        </div>
      </th>
      <td>{mode && MODES[mode]()}</td>
      <td className="mods-quiet">{lastPlayed != null && day(lastPlayed)}</td>
      <td className="mods-quiet">{size(world.size)}</td>
      <td className="world-actions">
        <UpdateButton
          words={say("instance-worlds.back-up")}
          label={say("instance-worlds.back-up-which", { name: called })}
          name={called}
          task={task}
          isWaiting={false}
          onUpdate={onBackUp}
        />
        <MoreMenu
          of={called}
          groups={[[{ name: say("instance-worlds.details"), onChoose: () => goToWorld(instance, folder) }, { name: say("instance-worlds.show"), onChoose: onShow }]]}
          danger={[{ name: say("delete.menu"), onChoose: onDelete }]}
        />
      </td>
    </tr>
  );
}
