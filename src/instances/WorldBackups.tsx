import type { Task, WorldBackup } from "../core/bindings";
import { MoreMenu } from "../parts/MoreMenu";
import { Group, Row } from "../parts/Rows";
import { UpdateButton } from "../parts/UpdateButton";
import { size } from "../tasks/format";
import { say } from "../text/say";
import { momentOf, reasonOf } from "./worldsInWords";

/** What the player can do with a backup. */
export interface BackupActions {
  /** The backup that a world comes out of now, and the task that does it. */
  restoring: { file: string; task: Task } | undefined;
  onRestore: (backup: WorldBackup) => void;
  onShow: () => void;
  onDelete: (backup: WorldBackup) => void;
}

interface Props extends BackupActions {
  /** The newest first. */
  backups: WorldBackup[];
  /** Whether their worlds were deleted. They are then of several worlds, so each begins with the name of its own. */
  areOfDeleted?: boolean;
}

/** Backups of worlds, each with Restore. */
export function WorldBackups({ backups, areOfDeleted = false, restoring, onRestore, onShow, onDelete }: Props) {
  const total = backups.reduce((sum, backup) => sum + backup.size, 0);
  return (
    <Group title={say(areOfDeleted ? "backups.of-deleted" : "backups.title")} hint={backups.length > 1 ? size(total) : undefined}>
      {backups.length === 0 && <Row name={say("backups.none")} />}
      {backups.map((backup) => {
        const { file, name } = backup;
        const about = [reasonOf(backup), size(backup.size)];
        const called = areOfDeleted ? say("backups.which", { name, when: momentOf(backup) }) : reasonOf(backup);
        return (
          <div key={file} data-row={file} tabIndex={-1} role="group" aria-label={called} className="world-backup">
            <Row
              name={
                <span className="row-name-short" title={areOfDeleted ? name : undefined}>
                  {areOfDeleted ? name : about[0]}
                </span>
              }
              line={areOfDeleted ? about.join(" · ") : about[1]}
            >
              <UpdateButton
                words={say("backups.restore")}
                label={say("backups.restore-which", { name: called })}
                name={name}
                task={restoring?.file === file ? restoring.task : undefined}
                isWaiting={false}
                onUpdate={() => onRestore(backup)}
              />
              <MoreMenu
                of={called}
                groups={[[{ name: say("instance-worlds.show"), onChoose: onShow }]]}
                danger={[{ name: say("delete.menu"), onChoose: () => onDelete(backup) }]}
              />
            </Row>
          </div>
        );
      })}
    </Group>
  );
}
