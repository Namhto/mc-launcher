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
  /** The ID of the instance. */
  instance: string;
  mod: InstanceMod;
  /** What its switch says. */
  isOn: boolean;
  isRunning: boolean;
  /** What the switch has to wait for, while something goes on. */
  waitsFor: string | undefined;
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
  /** Opens the choice of a version, and lets the mod be updated again. */
  onChoose: () => void;
  onLetUpdate: () => void;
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

/** What happens to a mod or a resource pack later, and nothing when it stays as it is. */
export const whatWaits = (waiting: ModChange | null | undefined, isRunning: boolean) => (waiting ? (isRunning ? LATER : NEXT)[waiting]() : "");

/** Where a mod is from, as far as somebody has said so. The lockfile alone can come from anybody. */
export function sourceOf({ project }: InstanceMod, known: Known): string {
  if (!project) return say("instance-mods.by-hand");
  if (known === "yes") return say("instance-mods.modrinth");
  return known === "no" ? say("instance-mods.not-known") : say("instance-mods.not-checked");
}

function statusOf(mod: InstanceMod, known: Known): string {
  if (!mod.project) return say("instance-mods.by-hand");
  if (known === "yes") return say(mod.isPinned ? "instance-mods.not-updated" : "instance-mods.up-to-date");
  if (known === "no") return say("instance-mods.not-known");
  return known === "asking" ? say("instance-mods.looking") : say("mods.installed");
}

/** Its version. When its file is another one than the lockfile says, only the file can tell. */
export const versionOf = ({ project, version, says }: InstanceMod, known: Known) => (project && known === "no" ? says.version : version);

/** Why it is there, unless its file is another one than the lockfile says. */
export const whyOf = ({ project, why }: InstanceMod, known: Known) => (project && known === "no" ? null : why);

/** One mod in the table of the Mods tab. */
export function ModRow(props: Props) {
  const { instance, mod, isOn, isRunning, waitsFor, isSwitching, onTurn, onRemove, onKeep, isNewer, isLeft, known } = props;
  const { task, isWaiting, onUpdate, onChoose, onLetUpdate, onDetails, onPage, hasDetails } = props;
  const { name, base, project, stage, waiting, description, shownFile, isReplaced } = mod;
  const version = versionOf(mod, known);
  const why = whyOf(mod, known);
  const isLeaving = waiting === "remove";
  const isOffered = isNewer && !isLeaving;
  const off = whatWaits(waiting, isRunning) || (mod.isOn ? "" : say("instance-mods.off"));
  // What the player has to know about it, else why it is there, else what it does.
  const isPinned = mod.isPinned && known !== "no";
  const line =
    isLeft && !isLeaving
      ? say("instance-mods.left")
      : isPinned
        ? say("instance-mods.pinned")
        : isReplaced
          ? say("instance-mods.replaced")
          : why?.type === "needed"
            ? say("instance-mods.needed", { name: why.data })
            : "";
  const source = sourceOf(mod, known);
  const update: MenuAction[] = isOffered && !isWaiting ? [{ name: say("instance-mods.update-this"), onChoose: onUpdate }] : [];
  if (isPinned) update.push({ name: say("instance-mods.let-update"), onChoose: onLetUpdate });
  const isKnown = project && known === "yes";
  const page: MenuAction[] = isKnown ? [{ name: say("instance-mods.open-page"), onChoose: onPage }] : [];
  if (isKnown && !isWaiting) page.unshift({ name: say("instance-mods.choose"), onChoose });
  return (
    <tr aria-label={name} data-row={base} tabIndex={-1}>
      <th scope="row">
        <div className="mods-name">
          {/* The project of the lockfile is not that of another file in its place. */}
          <ModPicture of={project && known !== "no" ? { project } : { instance, file: mod.file, sha512: mod.sha512 }} />
          <div>
            <ModName name={name} stage={stage} />
            {line && <span className="mods-line">{line}</span>}
            {!line && description && (
              <span className="mods-line mods-does" title={description}>
                {description}
              </span>
            )}
            {/* A narrow window has no room for two more columns. */}
            {hasDetails && (
              <span className="mods-line mods-narrow">
                {version && <code>{version}</code>}
                <code>{shownFile}</code>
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
              <code>{shownFile}</code>
            </span>
          </td>
          <td className="mods-wide mods-quiet">{source}</td>
        </>
      )}
      <td className="mods-quiet">
        {off && <span className="mods-state">{off}</span>}
        {task && !isLeaving ? (
          <span className="mods-state">{inShort(task)}</span>
        ) : isOffered ? (
          <span className={isLeft ? "mods-state" : "mods-state mods-newer"}>{say("instance-mods.newer")}</span>
        ) : (
          // That nobody knows the file is said also while it is off.
          (!off || (project && known === "no")) && <span className="mods-state">{statusOf(mod, known)}</span>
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
            <Switch label={name} isOn={isOn} isWaiting={!!waitsFor || isSwitching} why={waitsFor} onChange={onTurn} />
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
