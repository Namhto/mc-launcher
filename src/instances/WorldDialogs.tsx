import { useRef, useState } from "react";
import { type Begun, commands, type CoreError, type RestoreTo, type World, type WorldBackup } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { Tile, Tiles } from "../parts/Tile";
import { useOnce } from "../parts/useOnce";
import { whyNotBegun } from "../tasks/going";
import { say } from "../text/say";
import { momentOf } from "./worldsInWords";

interface Props {
  /** The instance. */
  id: string;
  /** The player changed their mind. */
  onClose: () => void;
}

interface OfATask extends Props {
  /** The task with this number does it. */
  onBegun: (task: number) => void;
}

/** Asks for a task. That something else is in the way is a reason why it did not begin, as every other one. */
function useBegin(ask: () => Promise<{ status: "ok"; data: Begun } | { status: "error"; error: CoreError }>, onBegun: (task: number) => void) {
  const task = useRef<number>(undefined);
  const begin = async () => {
    const answer = await ask();
    if (answer.status === "ok" && answer.data.type === "task") {
      task.current = answer.data.data;
      return { status: "ok" as const };
    }
    return { status: "error" as const, error: { message: whyNotBegun(answer) } };
  };
  return useOnce(begin, () => onBegun(task.current!));
}

/** Asks before a world goes. */
export function DeleteWorld({ id, world, onClose, onBegun }: OfATask & { world: World }) {
  const { problem, run } = useBegin(() => commands.deleteWorld(id, world.folder), onBegun);
  return (
    <Dialog title={say("delete.title", { name: world.name })} action={say("delete.do")} danger problem={problem} onAction={() => void run()} onClose={onClose}>
      <p>{say("instance-worlds.delete-line")}</p>
    </Dialog>
  );
}

/** Asks where a backup goes whose world is still there. */
export function RestoreBackup({ id, backup, onClose, onBegun }: OfATask & { backup: WorldBackup }) {
  const [to, setTo] = useState<RestoreTo>("new");
  const { problem, run } = useBegin(() => commands.restoreWorld(id, backup.file, to), onBegun);
  return (
    <Dialog
      title={say("backups.restore-title", { name: backup.name })}
      action={say("backups.restore")}
      problem={problem}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say("backups.restore-line", { when: momentOf(backup) })}</p>
      <Tiles>
        <Tile group="restore-to" name={say("backups.as-new")} checked={to === "new"} onChange={() => setTo("new")}>
          {say("backups.as-new.line")}
        </Tile>
        <Tile group="restore-to" name={say("backups.in-place")} checked={to === "replace"} onChange={() => setTo("replace")}>
          {say("backups.in-place.line")}
        </Tile>
      </Tiles>
    </Dialog>
  );
}

/** Asks before a backup goes. */
export function DeleteBackup({ id, backup, onClose, onDone }: Props & { backup: WorldBackup; onDone: () => void }) {
  const { problem, isBusy, run } = useOnce(() => commands.deleteWorldBackup(id, backup.file), onDone);
  return (
    <Dialog
      title={say("backups.delete-title")}
      action={say("delete.do")}
      danger
      problem={problem}
      busy={isBusy ? say("remove-mod.busy") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say("backups.delete-line", { name: backup.name, when: momentOf(backup) })}</p>
    </Dialog>
  );
}
