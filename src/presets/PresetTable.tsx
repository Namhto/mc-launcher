import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import type { Cell, EntrySeen, PresetGames } from "../core/bindings";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { ModPicture, StageTag } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { Pages } from "../parts/Pages";
import { PlaceInOrder } from "../parts/PlaceInOrder";
import { Problem } from "../parts/Problem";
import { Table } from "../parts/Table";
import type { PresetShelf } from "../shell/route";
import { number } from "../text/number";
import { say } from "../text/say";
import "./presetTable.css";
import { ABOUT_SHELF, keyOf } from "./shelves";

/** How many versions of the game have room beside each other in the smallest window. The order of the packs takes some. */
const GAMES_AT_ONCE = { mods: 4, packs: 3 };

interface Props {
  shelf: PresetShelf;
  entries: EntrySeen[];
  nameOf: (entry: EntrySeen) => string;
  /** For which versions of the player's instances it is ready, as far as that is known. */
  games?: PresetGames;
  /** Modrinth is being asked about it. */
  isAsking: boolean;
  /** Why Modrinth did not say it all the last time. */
  silent: string;
  /** Why there was no answer at all. */
  failed: string;
  onAgain: () => void;
  /** The menu of the list, and the button that leads to more of them. They stand beside the line about the columns. */
  tools: ReactNode;
  /** Whether the numbers of the builds are shown. */
  hasNumbers: boolean;
  onPage: (project: string) => void;
  onRemove: (entry: EntrySeen) => void;
  /** Only the order of packs says something. */
  onMove: (entry: EntrySeen, isUp: boolean) => void;
}

/** What is in one part of a preset, and for which versions of the game each mod or pack has a build. */
export function PresetTable({ shelf, entries, nameOf, games: known, isAsking, silent, failed, onAgain, tools, hasNumbers, onPage, onRemove, onMove }: Props) {
  const about = ABOUT_SHELF[shelf];
  const atOnce = about.packs ? GAMES_AT_ONCE.packs : GAMES_AT_ONCE.mods;
  const [page, setPage] = useState(0);
  // Data packs alone have nothing to be ready for.
  const all = known && (about.packs || known.mods > 0) ? known.games : [];
  // An instance can be gone meanwhile, and its version with it.
  const shown = Math.min(page, Math.max(0, Math.ceil(all.length / atOnce) - 1));
  const from = shown * atOnce;
  const games = all.slice(from, from + atOnce);
  const cells = new Map(known?.entries.map((entry) => [keyOf(entry), entry.cells]));

  // An answer from before is good enough without a new one from Modrinth, and the line says that it is old.
  const isKnown = about.packs
    ? entries.every((entry) => cells.get(keyOf(entry))?.every(({ type }) => type !== "notKnown"))
    : all.every(({ ready, hasLoader }) => ready != null || !hasLoader);
  const problem = failed || (isKnown ? "" : silent);
  const isOld = !problem && silent !== "";
  const line = useRef<HTMLParagraphElement>(null);
  const wasPressed = useRef(false);
  useLayoutEffect(() => {
    if (!wasPressed.current || problem || isOld) return;
    wasPressed.current = false;
    // The button is gone, and the answer is in the table below the line.
    if (document.activeElement === document.body) line.current?.focus({ preventScroll: true });
  }, [problem, isOld]);
  const tryAgain = (
    <Button
      onClick={() => {
        wasPressed.current = true;
        onAgain();
      }}
    >
      {say("browse.try-again")}
    </Button>
  );

  const columns = [
    ...(about.packs ? [{ name: say("instance-packs.order"), width: "packs-of-place" }] : []),
    { name: about.column(), width: games.length > 0 ? "preset-of-mod" : undefined },
    ...games.map(({ id }) => ({ name: id })),
    { name: say("more-menu.title"), width: "preset-of-menu", isQuiet: true },
  ];
  return (
    <>
      <div className="problem-and-button">
        <Problem>{problem}</Problem>
        {problem && tryAgain}
      </div>
      <div className="preset-about-games">
        {/* Without an instance there are no columns. */}
        <p role="status" ref={line} tabIndex={-1}>
          {all.length > 0 && (isAsking && (!isKnown || silent) ? say("presets.games.asking") : isOld ? say("presets.games.old") : say("presets.games.line"))}
        </p>
        {all.length > 0 && isOld && tryAgain}
        {tools}
      </div>
      {/* Right above the table, because the heads of the columns are what its pages change. */}
      {all.length > atOnce && (
        <Pages page={shown} size={atOnce} total={all.length} onPage={setPage} shown={(values) => say("presets.games.shown", values)} />
      )}
      <Table label={about.list()} columns={columns}>
        {entries.map((entry, place) => {
          const { project, kind } = entry;
          const called = nameOf(entry);
          // A project can be there as both.
          const inFull = kind === "datapack" ? say("presets.data-pack-named", { name: called }) : called;
          const found = cells.get(keyOf(entry));
          return (
            <tr key={keyOf(entry)} data-row={keyOf(entry)} tabIndex={-1} aria-label={inFull}>
              {about.packs && (
                <td className="packs-place">
                  <PlaceInOrder name={called} place={place + 1} of={entries.length} onMove={(isUp) => onMove(entry, isUp)} />
                </td>
              )}
              <th scope="row">
                <div className="preset-entry">
                  <ModPicture of={{ project }} />
                  <div>
                    <span className="row-name-short" title={called}>
                      {called}
                    </span>
                    {kind === "datapack" && <span className="preset-kind">{say("presets.data-pack")}</span>}
                    {about.packs === "shader" && place === 0 && <span className="preset-kind">{say("presets.shaders.first")}</span>}
                  </div>
                </div>
              </th>
              {games.map(({ id }, at) => (
                <td key={id}>
                  <InACell cell={found?.[from + at] ?? { type: "notKnown" }} isAsking={isAsking} hasNumber={hasNumbers} />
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
        {!about.packs && known && games.length > 0 && (
          <tr>
            <th scope="row" className="preset-ready">
              {say("presets.games.ready")}
            </th>
            {games.map(({ id, ready }) => (
              <td key={id}>
                {ready != null && (
                  <span className={ready < known.mods ? "preset-count preset-to-read" : "preset-count"}>
                    {say("presets.games.count", { count: number(ready), total: number(known.mods) })}
                  </span>
                )}
              </td>
            ))}
            <td />
          </tr>
        )}
      </Table>
    </>
  );
}

/** What a mod or a pack has for a version of the game. */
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
          {hasNumber && <BuildNumber>{version}</BuildNumber>}
        </div>
      );
    }
    case "forAnother": {
      const { version, stage, game } = cell.data;
      return (
        <div className="preset-cell">
          <span className="preset-quiet">{game ? say("presets.games.for", { version: game }) : say("presets.games.for-another")}</span>
          {stage !== "release" && <StageTag stage={stage} />}
          {hasNumber && <BuildNumber>{version}</BuildNumber>}
        </div>
      );
    }
    case "missing":
      return <span className="preset-to-read">{say("presets.games.missing")}</span>;
    case "gone":
      return <span className="preset-to-read">{say("presets.games.gone")}</span>;
    case "noLoader":
      return <span className="preset-quiet">{say("presets.games.no-fabric")}</span>;
    case "notAMod":
      return <span className="preset-quiet">{say("apply.result.out")}</span>;
    case "notKnown":
      return isAsking ? (
        // The line above the table says it.
        <span className="preset-quiet" aria-hidden="true">
          …
        </span>
      ) : (
        <span className="preset-quiet">{say("instance-mods.not-checked")}</span>
      );
  }
}

/** The number of a build. One that is too long for its column goes on after a "+" or a "-", as in "0.9.1+mc26.4.1". */
const BuildNumber = ({ children }: { children: string }) => (
  <span className="preset-number">
    {children.split(/(?<=[+-])/).map((part, at) => (
      <span key={at}>
        {at > 0 && <wbr />}
        {part}
      </span>
    ))}
  </span>
);
