import { type ReactNode, useState } from "react";
import type { Cell, EntrySeen, PresetGames } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { ModPicture, StageTag } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Table } from "../parts/Table";
import { number } from "../text/number";
import { say } from "../text/say";
import "./presetTable.css";

/** How many versions of the game have room beside each other in the smallest window. */
const GAMES_AT_ONCE = 4;

interface Props {
  entries: EntrySeen[];
  nameOf: (entry: EntrySeen) => string;
  /** For which versions of the player's instances it is ready, as far as that is known. */
  games?: PresetGames;
  /** Modrinth is being asked about it. */
  isAsking: boolean;
  /** Why Modrinth did not say it all. */
  problem: string;
  onAgain: () => void;
  /** Whether the numbers of the builds are shown. */
  hasNumbers: boolean;
  onPage: (project: string) => void;
  onRemove: (entry: EntrySeen) => void;
}

/** One project can be there as a mod and as a data pack. */
export const keyOf = ({ kind, project }: Pick<EntrySeen, "kind" | "project">) => `${kind} ${project}`;

/** What is in a preset, and for which versions of the game each mod has a build. */
export function PresetTable({ entries, nameOf, games: known, isAsking, problem, onAgain, hasNumbers, onPage, onRemove }: Props) {
  const [page, setPage] = useState(0);
  const all = known && known.mods > 0 ? known.games : [];
  // An instance can be gone meanwhile, and its version with it.
  const shown = Math.min(page, Math.max(0, Math.ceil(all.length / GAMES_AT_ONCE) - 1));
  const from = shown * GAMES_AT_ONCE;
  const games = all.slice(from, from + GAMES_AT_ONCE);
  const cells = new Map(known?.entries.map((entry) => [keyOf(entry), entry.cells.slice(from, from + GAMES_AT_ONCE)]));
  const isKnown = all.every(({ ready }) => ready != null);
  const notKnown = isKnown ? "" : problem;
  const columns = [
    { name: say("presets.mod"), width: games.length > 0 ? "preset-of-mod" : undefined },
    ...games.map(({ id }) => ({ name: id })),
    { name: say("more-menu.title"), width: "preset-of-menu", isQuiet: true },
  ];

  return (
    <>
      <div className="problem-and-button">
        <Problem>{notKnown}</Problem>
        {notKnown && <Button onClick={onAgain}>{say("browse.try-again")}</Button>}
      </div>
      <Table label={say("presets.entries")} columns={columns}>
        {entries.map((entry) => {
          const { project, kind } = entry;
          const called = nameOf(entry);
          // A project can be there as both.
          const inFull = kind === "datapack" ? say("presets.data-pack-named", { name: called }) : called;
          const found = cells.get(keyOf(entry));
          return (
            <tr key={keyOf(entry)} data-row={keyOf(entry)} tabIndex={-1} aria-label={inFull}>
              <th scope="row">
                <div className="preset-entry">
                  <ModPicture of={{ project }} />
                  <div>
                    <span className="row-name-short" title={called}>
                      {called}
                    </span>
                    {kind === "datapack" && <span className="presets-line">{say("presets.data-pack")}</span>}
                  </div>
                </div>
              </th>
              {games.map(({ id }, at) => (
                <td key={id}>
                  <InACell cell={found?.[at] ?? { type: "notKnown" }} isAsking={isAsking} hasNumber={hasNumbers} />
                </td>
              ))}
              <td>
                <MoreMenu
                  of={inFull}
                  groups={[[{ name: say("instance-mods.open-page"), onChoose: () => onPage(project) }]]}
                  danger={[{ name: say("remove-mod.do"), onChoose: () => onRemove(entry) }]}
                />
              </td>
            </tr>
          );
        })}
        {known && games.length > 0 && (
          <tr>
            <th scope="row" className="preset-ready">
              {say("presets.games.ready")}
            </th>
            {games.map(({ id, ready }) => (
              <td key={id} className={ready != null && ready < known.mods ? "preset-count preset-to-read" : "preset-count"}>
                {ready != null && say("presets.games.count", { count: number(ready), total: number(known.mods) })}
              </td>
            ))}
            <td />
          </tr>
        )}
      </Table>
      {all.length > 0 && (
        <div className="preset-about-games">
          <p role="status">{isAsking && !isKnown ? say("presets.games.asking") : problem && isKnown ? say("presets.games.old") : say("presets.games.line")}</p>
          {all.length > GAMES_AT_ONCE && <Pages page={shown} size={GAMES_AT_ONCE} total={all.length} onPage={setPage} />}
        </div>
      )}
    </>
  );
}

/** What a mod has for a version of the game. */
function InACell({ cell, isAsking, hasNumber }: { cell: Cell; isAsking: boolean; hasNumber: boolean }): ReactNode {
  switch (cell.type) {
    case "ready":
    case "unfinished": {
      const { version, stage } = cell.data;
      return (
        <div className="preset-cell">
          {stage === "release" ? (
            <span className="preset-tick" role="img" aria-label={say("apply.result.ready")}>
              <Icon size={16} strokeWidth={3}>
                <path d="m5 12 5 5 9-10" />
              </Icon>
            </span>
          ) : (
            <StageTag stage={stage} />
          )}
          {hasNumber && <span className="preset-number">{version}</span>}
        </div>
      );
    }
    case "missing":
      return <span className="preset-to-read">{say("presets.games.missing")}</span>;
    case "gone":
      return <span className="preset-to-read">{say("presets.games.gone")}</span>;
    case "notAMod":
      return <span className="preset-quiet">{say("apply.result.out")}</span>;
    case "notKnown":
      return !isAsking && <span className="preset-quiet">{say("instance-mods.not-checked")}</span>;
  }
}
