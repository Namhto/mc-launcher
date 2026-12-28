import type { ReactNode } from "react";
import type { InstanceMod, ModChange, Task } from "../core/bindings";
import { Button } from "../parts/Button";
import { ModName, ModPicture } from "../parts/ModLooks";
import { type MenuAction, MoreMenu } from "../parts/MoreMenu";
import { Switch } from "../parts/Switch";
import { inShort } from "../tasks/going";
import { say } from "../text/say";

/** What Modrinth has said about the file of a mod. Nothing, and why it is not known: it is asked, or it did not answer. */
export type Known = "yes" | "no" | "asking" | "notAsked";

interface Props {
  mod: InstanceMod;
  /** What its switch says. */
  isOn: boolean;
  isRunning: boolean;
  /** Something goes on that the switch has to wait for, and whether that is other work with the mods. */
  isBusy: boolean;
  isSwitching: boolean;
  onTurn: (isOn: boolean) => void;
  onRemove: () => void;
  onKeep: () => void;
  isNewer: boolean;
  /** Its newer build did not fit the other mods. */
  isLeft: boolean;
  known: Known;
  /** The update of this mod alone, while it goes on. */
  task: Task | undefined;
  /** Another update goes on. */
  isWaiting: boolean;
  onUpdate: () => void;
  onDetails: () => void;
  onPage: () => void;
  /** Whether the versions and sources are shown. */
  hasDetails: boolean;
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

/** Where a mod is from, as far as somebody has said so. The lockfile alone can come from anybody. */
export function sourceOf({ project }: InstanceMod, known: Known): string {
  if (!project) return say("instance-mods.by-hand");
  if (known === "yes") return say("instance-mods.modrinth");
  return known === "no" ? say("instance-mods.not-known") : say("instance-mods.not-checked");
}

function statusOf(mod: InstanceMod, known: Known): string {
  if (!mod.project) return say("instance-mods.by-hand");
  if (known === "yes") return say("instance-mods.up-to-date");
  if (known === "no") return say("instance-mods.not-known");
  return known === "asking" ? say("instance-mods.looking") : say("mods.installed");
}

/** The line below the name: what the player has to know about it, else why it is there, else what it does. */
function lineOf({ name, project, says, why, description }: InstanceMod, known: Known, isLeft: boolean): ReactNode {
  if (project && known === "no") {
    const itself = [says.id, says.version].filter(Boolean).join(" ");
    return (
      <>
        {say("instance-mods.unknown", { name })}
        {itself && (
          <>
            {" · "}
            <code>{itself}</code>
          </>
        )}
      </>
    );
  }
  if (isLeft) return say("instance-mods.left");
  return why?.type === "needed" ? say("instance-mods.needed", { name: why.data }) : description;
}

/** One mod in the table of the Mods tab. */
export function ModRow(props: Props) {
  const { mod, isOn, isRunning, isBusy, isSwitching, onTurn, onRemove, onKeep, isNewer, isLeft, known } = props;
  const { task, isWaiting, onUpdate, onDetails, onPage, hasDetails } = props;
  const { name, base, project, stage, waiting, version } = mod;
  const isLeaving = waiting === "remove";
  const isOffered = isNewer && !isLeaving;
  const later = waiting && (isRunning ? LATER : NEXT)[waiting]();
  const off = later || (mod.isOn ? "" : say("instance-mods.off"));
  const line = lineOf(mod, known, isLeft && !isLeaving);
  const source = sourceOf(mod, known);
  const update: MenuAction[] = isOffered && !isWaiting ? [{ name: say("instance-mods.update-this"), onChoose: onUpdate }] : [];
  const page: MenuAction[] = project && known === "yes" ? [{ name: say("instance-mods.open-page"), onChoose: onPage }] : [];
  return (
    <tr aria-label={name} data-row={base} tabIndex={-1}>
      <th scope="row">
        <div className="mods-name">
          <ModPicture />
          <div>
            <ModName name={name} stage={stage} />
            {line && <span className="mods-line">{line}</span>}
            {/* A narrow window has no room for two more columns. */}
            {hasDetails && (
              <span className="mods-line mods-narrow">
                {version && <code>{version}</code>}
                <code>{mod.file}</code>
                <span>{source}</span>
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
              <code>{mod.file}</code>
            </span>
          </td>
          <td className="mods-wide mods-quiet">{source}</td>
        </>
      )}
      <td className="mods-quiet">
        {off && <span className="mods-state">{off}</span>}
        {task && isOffered ? (
          <span className="mods-state">{inShort(task)}</span>
        ) : isOffered ? (
          <span className={isLeft ? "mods-state" : "mods-state mods-newer"}>{say("instance-mods.newer")}</span>
        ) : (
          !off && <span className="mods-state">{statusOf(mod, known)}</span>
        )}
      </td>
      {isLeaving ? (
        <td colSpan={2} className="mods-keep">
          <Button aria-label={say("instance-mods.keep-which", { name })} onClick={onKeep}>
            {say("instance-mods.keep")}
          </Button>
        </td>
      ) : (
        <>
          <td>
            <Switch label={name} isOn={isOn} isWaiting={isBusy || isSwitching} why={isBusy ? say("instance-mods.wait") : undefined} onChange={onTurn} />
          </td>
          <td>
            <MoreMenu
              of={name}
              groups={[[...update, { name: say("instance-mods.details"), onChoose: onDetails }, ...page]]}
              danger={[{ name: say("remove-mod.do"), onChoose: onRemove }]}
            />
          </td>
        </>
      )}
    </tr>
  );
}
