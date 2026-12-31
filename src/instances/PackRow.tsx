import { type KeyboardEvent, useLayoutEffect, useRef } from "react";
import type { InstancePack, OtherVersion, PackAge, PackKind, Task } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { ModName, ModPicture } from "../parts/ModLooks";
import { type MenuAction, MoreMenu } from "../parts/MoreMenu";
import { Switch } from "../parts/Switch";
import { inShort } from "../tasks/going";
import { say } from "../text/say";
import { type Known, whatWaits } from "./ModRow";
import { PACKS } from "./packKinds";

const HINTS: Record<PackAge, () => string> = {
  older: () => say("instance-packs.may-miss"),
  newer: () => say("instance-packs.may-miss"),
  tooOld: () => say("instance-packs.too-old"),
};

/** What it means for the player that a pack is made for other versions of the game. */
function lineFor({ age, game: version }: OtherVersion, isOn: boolean, isLeaving: boolean): string {
  if (age === "older") return version ? say("instance-packs.older.for", { version }) : say("instance-packs.older.unnamed");
  if (age === "newer") return version ? say("instance-packs.newer.for", { version }) : say("instance-packs.newer.unnamed");
  const madeFor = version ? say("instance-packs.too-old.for", { version }) : say("instance-packs.too-old.unnamed");
  return isLeaving ? madeFor : `${madeFor} ${say(isOn ? "instance-packs.too-old.on" : "instance-packs.too-old.off")}`;
}

/** The one format that a pack is made for, or the first and the last. */
function Format({ of: { formats } }: { of: InstancePack }) {
  if (!formats) return say("instance-packs.no-format");
  const { from, to } = formats;
  return <code>{from === to ? from : `${from}–${to}`}</code>;
}

interface Props {
  instance: string;
  kind: PackKind;
  pack: InstancePack;
  /** What tells its row from the others. */
  row: string;
  /** Its place among the packs that are on, beginning with 1, and how many there are. Nothing while it is off. */
  place: number | undefined;
  of: number;
  /** What its switch says. */
  isOn: boolean;
  /** Whether it has a place, and whether it has a switch. Without one the player chooses the pack in the game. */
  isOrdered: boolean;
  hasSwitch: boolean;
  isRunning: boolean;
  /** Whether it is a shader pack that the game ignores, because Iris is not there. */
  waitsForIris: boolean;
  /** What the switch and the order have to wait for, while something goes on. */
  waitsFor: string | undefined;
  isSwitching: boolean;
  onTurn: (isOn: boolean) => void;
  onMove: (isUp: boolean) => void;
  onRemove: () => void;
  onKeep: () => void;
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

/** One pack in the table of the Resource packs tab or the Shader packs tab. */
export function PackRow(props: Props) {
  const { instance, kind, pack, row, place, of, isOn, isOrdered, hasSwitch, isRunning, waitsForIris, waitsFor, isSwitching, onTurn, onMove, onRemove, onKeep } = props;
  const { hasDetails, isNew, isNewer, known, task, isWaiting, onUpdate, onPage } = props;
  const { file, name, description, fault, stamp, project, version, shownFile, stage, waiting, otherVersion } = pack;
  const isLeaving = waiting === "remove";
  const isOffered = isNewer && !isLeaving;
  const off = whatWaits(waiting, isRunning) || (pack.isOn || !hasSwitch ? "" : say("instance-mods.off"));
  const actions: MenuAction[] = isOffered && !isWaiting ? [{ name: say("instance-packs.update-this"), onChoose: onUpdate }] : [];
  if (project && known !== "no") actions.push({ name: say("instance-mods.open-page"), onChoose: onPage });
  const format = <Format of={pack} />;
  const own = useRef<HTMLTableRowElement>(null);
  useLayoutEffect(() => {
    if (isNew) own.current?.scrollIntoView({ block: "nearest" });
  }, [isNew]);
  const whyNot = waitsFor ?? (isRunning ? say("instance-packs.order-later") : undefined);
  const move = (isUp: boolean) => {
    if (!whyNot && place && place !== (isUp ? 1 : of)) onMove(isUp);
  };
  const moveByKey = (event: KeyboardEvent) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    // Else the page moves as well.
    event.preventDefault();
    move(event.key === "ArrowUp");
  };
  const arrow = (isUp: boolean) => (
    <Button
      square
      aria-label={say(isUp ? "instance-packs.up" : "instance-packs.down", { name })}
      title={whyNot ?? say(isUp ? "instance-packs.up.short" : "instance-packs.down.short")}
      // It keeps the keyboard at the end of the list.
      aria-disabled={!!whyNot || place === (isUp ? 1 : of) || undefined}
      onKeyDown={moveByKey}
      onClick={() => move(isUp)}
    >
      <Icon size={16} strokeWidth={2.5}>
        <path d={isUp ? "m6 15 6-6 6 6" : "m6 9 6 6 6-6"} />
      </Icon>
    </Button>
  );
  return (
    <tr ref={own} aria-label={name} data-row={row} tabIndex={-1}>
      {isOrdered && (
        <td className="packs-place">
          {place && (
            <span>
              <span>{place}</span>
              {arrow(true)}
              {arrow(false)}
            </span>
          )}
        </td>
      )}
      <th scope="row">
        <div className="mods-name">
          {/* A shader pack has no picture of its own. */}
          <ModPicture of={kind === "resource" ? { instance, pack: file, stamp } : project ? { project } : undefined} />
          <div>
            <ModName name={name} stage={stage} />
            {fault ? (
              <span className="mods-line packs-fault">{PACKS[kind].faults[fault]()}</span>
            ) : otherVersion ? (
              <span className="mods-line">{lineFor(otherVersion, isOn, isLeaving)}</span>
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
                {PACKS[kind].hasFormats && (
                  <span>
                    {say("instance-packs.format")}: {format}
                  </span>
                )}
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
          {PACKS[kind].hasFormats && <td className="mods-wide mods-quiet">{format}</td>}
        </>
      )}
      <td className="mods-quiet">
        {off && <span className="mods-state">{off}</span>}
        {waitsForIris && isOn && !isLeaving && !fault && <span className="mods-state mods-newer">{say("needs-iris.waits")}</span>}
        {task && !isLeaving ? (
          <span className="mods-state">{inShort(task)}</span>
        ) : isOffered ? (
          <span className="mods-state mods-newer">{say("instance-mods.newer")}</span>
        ) : (
          <>
            {otherVersion && !isLeaving && <span className="mods-state mods-newer">{HINTS[otherVersion.age]()}</span>}
            {/* That nobody knows the file is said also while it is off. */}
            {((!off && !otherVersion && !waitsForIris) || (project && known === "no")) && <span className="mods-state">{statusOf(pack, known)}</span>}
          </>
        )}
      </td>
      {isLeaving ? (
        <td colSpan={hasSwitch ? 2 : 1} className="mods-keep">
          <Button aria-label={say("instance-mods.keep-which", { name })} onClick={onKeep}>
            {say("instance-mods.keep")}
          </Button>
        </td>
      ) : (
        <>
          {hasSwitch && (
            <td>
              <Switch label={name} isOn={isOn} isWaiting={!!waitsFor || isSwitching} why={waitsFor} onChange={onTurn} />
            </td>
          )}
          <td>
            <MoreMenu of={name} groups={actions.length > 0 ? [actions] : []} danger={[{ name: say("remove-mod.do"), onChoose: onRemove }]} />
          </td>
        </>
      )}
    </tr>
  );
}
