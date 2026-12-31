import { useLayoutEffect, useRef } from "react";
import type { Task, World, WorldBackup } from "../core/bindings";
import { Icon } from "../parts/Icon";
import { ModPicture } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { UpdateButton } from "../parts/UpdateButton";
import { openHere } from "../shell/openHere";
import { addressOfInstance } from "../shell/route";
import { say } from "../text/say";
import { type BackupActions, WorldBackups } from "./WorldBackups";
import { WorldLines } from "./WorldLines";

interface Props extends BackupActions {
  instance: string;
  world: World;
  /** Another world has the same name. */
  isShared: boolean;
  /** Its backups, once they are known. */
  backups: WorldBackup[] | undefined;
  /** What goes on for the world. */
  task: Task | undefined;
  onBackUp: () => void;
  onShowWorld: () => void;
  onDeleteWorld: () => void;
}

/** One world, in the place of the list of the worlds. */
export function WorldDetails({ instance, world, isShared, backups, task, onBackUp, onShowWorld, onDeleteWorld, ...actions }: Props) {
  const { folder, name, picture } = world;
  const title = useRef<HTMLHeadingElement>(null);
  // The row that led here is gone, and the screen begins at its top.
  useLayoutEffect(() => {
    document.documentElement.scrollTop = 0;
    title.current?.focus({ preventScroll: true });
  }, []);
  return (
    <>
      <div className="world-head">
        <a className="screen-back" href={addressOfInstance(instance, "worlds")} onClick={openHere}>
          <Icon size={14}>
            <path d="M19 12H5M11 18l-6-6 6-6" />
          </Icon>
          <span>{say("instance-worlds.title")}</span>
        </a>
        <div className="mods-name">
          <ModPicture of={picture != null ? { instance, world: folder, stamp: picture } : undefined} />
          <div>
            <h2 ref={title} tabIndex={-1}>
              {name}
            </h2>
            <WorldLines world={world} isShared={isShared} />
          </div>
        </div>
        <div className="world-tools">
          <UpdateButton
            words={say("instance-worlds.back-up")}
            label={say("instance-worlds.back-up-which", { name })}
            name={name}
            task={task}
            isWaiting={false}
            onUpdate={onBackUp}
          />
          <MoreMenu
            list={name}
            groups={[[{ name: say("instance-worlds.show"), onChoose: onShowWorld }]]}
            danger={[{ name: say("delete.menu"), onChoose: onDeleteWorld }]}
          />
        </div>
      </div>
      {backups && <WorldBackups backups={backups} {...actions} />}
    </>
  );
}
