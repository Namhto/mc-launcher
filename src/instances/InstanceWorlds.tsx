import { useState } from "react";
import { commands, type SavedIn, type World, type WorldMode } from "../core/bindings";
import { Button } from "../parts/Button";
import { ModPicture } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Table } from "../parts/Table";
import { size } from "../tasks/format";
import { day } from "../text/day";
import { say } from "../text/say";
import "./instanceMods.css";
import "./instanceWorlds.css";
import { useWorlds } from "./useWorlds";

interface Props {
  id: string;
  /** Another one whenever a game or a task has ended here. */
  ending: string;
  /** How many worlds it has, as far as the screen knows. */
  count: number;
}

const MODES: Record<WorldMode, () => string> = {
  survival: () => say("instance-worlds.survival"),
  creative: () => say("instance-worlds.creative"),
  adventure: () => say("instance-worlds.adventure"),
  spectator: () => say("instance-worlds.spectator"),
  hardcore: () => say("instance-worlds.hardcore"),
};

const columns = () => [
  { name: say("instance-worlds.world") },
  { name: say("instance-worlds.mode"), width: "worlds-of-mode" },
  { name: say("instance-worlds.last-played"), width: "worlds-of-day" },
  { name: say("instance-worlds.size"), width: "worlds-of-size" },
  { name: say("more-menu.title"), width: "mods-of-menu", isQuiet: true },
];

/** The worlds of an instance, with the version each was saved in when that is another one. */
export function InstanceWorlds({ id, ending, count }: Props) {
  const { worlds, problem, lookAgain } = useWorlds(id, ending);
  const [notShown, setNotShown] = useState("");
  const isEmpty = !problem && (worlds ? worlds.length === 0 : count === 0);
  const isShared = ({ name }: World) => worlds!.filter((world) => world.name === name).length > 1;
  return (
    <section aria-label={say("instance-worlds.title")} className="instance-mods">
      <Problem toView>{notShown}</Problem>
      <div className="problem-and-button">
        <Problem>{problem}</Problem>
        {problem && <Button onClick={lookAgain}>{say("browse.try-again")}</Button>}
      </div>
      {isEmpty && (
        <div className="not-here-yet">
          <p>{say("instance-worlds.none")}</p>
        </div>
      )}
      {worlds && worlds.length > 0 && (
        <>
          <Table label={say("instance-worlds.title")} columns={columns()}>
            {worlds.map((world) => (
              <WorldRow
                key={world.folder}
                instance={id}
                world={world}
                isShared={isShared(world)}
                onShow={() => void commands.showWorldFolder(id, world.folder).then((answer) => setNotShown(answer.status === "ok" ? "" : answer.error.message))}
              />
            ))}
          </Table>
          <p className="packs-order">{say("instance-worlds.stay")}</p>
        </>
      )}
    </section>
  );
}

interface OfARow {
  instance: string;
  world: World;
  /** Another world has the same name. */
  isShared: boolean;
  onShow: () => void;
}

function WorldRow({ instance, world, isShared, onShow }: OfARow) {
  const { folder, name, mode, lastPlayed, savedIn, fault, picture } = world;
  return (
    <tr aria-label={name}>
      <th scope="row">
        <div className="mods-name">
          <ModPicture of={picture != null ? { instance, world: folder, stamp: picture } : undefined} />
          <div>
            <span className="row-name-short" title={name}>
              {name}
            </span>
            {isShared && <span className="mods-line">{say("instance-worlds.folder", { name: folder })}</span>}
            {savedIn && <span className={savedIn.age === "newer" ? "mods-line packs-fault" : "mods-line"}>{savedInWords(savedIn)}</span>}
            {fault && <span className="mods-line packs-fault">{say(fault === "damaged" ? "instance-worlds.damaged" : "instance-worlds.closed")}</span>}
          </div>
        </div>
      </th>
      <td>{mode && MODES[mode]()}</td>
      <td className="mods-quiet">{lastPlayed != null && day(lastPlayed)}</td>
      <td className="mods-quiet">{size(world.size)}</td>
      <td>
        <MoreMenu of={name} groups={[[{ name: say("instance-worlds.show"), onChoose: onShow }]]} />
      </td>
    </tr>
  );
}

/** Which version saved the world, and what that means for it here. */
function savedInWords({ version, age }: SavedIn): string {
  const saved = version ? say("instance-worlds.saved-in", { version }) : say(age === "newer" ? "instance-worlds.saved-newer" : "instance-worlds.saved-older");
  if (!age) return saved;
  return `${saved} ${say(age === "newer" ? "instance-worlds.newer" : "instance-worlds.older")}`;
}
