import { useLayoutEffect, useRef, useState } from "react";
import { commands, type EntrySeen, type PresetChange, type PresetSeen } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOfAddToPreset, type PresetShelf } from "../shell/route";
import { say } from "../text/say";
import { PresetTable } from "./PresetTable";
import { ABOUT_SHELF, entriesOn, keyOf, unnamed } from "./shelves";
import type { useGames } from "./useGames";
import { useModNames } from "./useModNames";

interface Props {
  preset: PresetSeen;
  /** Which part of it: the mods, or the packs of one kind. */
  shelf: PresetShelf;
  /** For which versions of the player's instances it is ready. */
  answer: ReturnType<typeof useGames>;
  /** Whether the numbers of the builds are shown. */
  hasNumbers: boolean;
  onNumbers: (hasNumbers: boolean) => void;
  /** Changes it, and says why that was refused, or nothing. It is seen when it is saved. */
  onAsk: (change: PresetChange) => Promise<string>;
  /** Changes it, which is seen at once. */
  onChange: (change: PresetChange) => void;
}

/** What is in one part of a preset. */
export function PresetEntries({ preset, shelf, answer: { tries, ...answer }, hasNumbers, onNumbers, onAsk, onChange }: Props) {
  const { id } = preset;
  const about = ABOUT_SHELF[shelf];
  const entries = entriesOn(shelf, preset);
  const known = useModNames(entries.map(({ project }) => project), tries);
  const nameOf = ({ project, kind, short }: EntrySeen) => known(project) ?? short ?? unnamed(kind);
  const [notOpened, setNotOpened] = useState("");
  const [removed, setRemoved] = useState("");
  /** The pack that the player has moved last. */
  const [placed, setPlaced] = useState<string>();
  const place = about.packs ? entries.findIndex((entry) => keyOf(entry) === placed) + 1 : 0;

  /** The rows that get the keyboard when one is gone: those after it, then those before. */
  const around = useRef<string[]>([]);
  const part = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (around.current.length === 0 || document.activeElement !== document.body) return;
    const rows = [...(part.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
    const next = around.current.map((key) => rows.find((row) => row.dataset.row === key)).find(Boolean);
    around.current = [];
    (next ?? part.current)?.focus();
  });

  const remove = async (entry: EntrySeen) => {
    const keys = entries.map(keyOf);
    const at = keys.indexOf(keyOf(entry));
    const { project, kind } = entry;
    setRemoved("");
    setPlaced(undefined);
    around.current = [...keys.slice(at + 1), ...keys.slice(0, at).reverse(), "none"];
    const refused = await onAsk({ type: "remove", data: { project, kind } });
    if (refused) around.current = [];
    else setRemoved(say("remove-mod.done", { names: nameOf(entry) }));
  };
  // A row takes the keyboard along to its new place.
  const isToBeSeen = useRef(false);
  useLayoutEffect(() => {
    if (isToBeSeen.current) document.activeElement?.closest("[data-row]")?.scrollIntoView({ block: "nearest" });
    isToBeSeen.current = false;
  });
  const move = ({ project, kind }: EntrySeen, isUp: boolean) => {
    isToBeSeen.current = true;
    setPlaced(keyOf({ project, kind }));
    onChange({ type: "move", data: { project, kind, isUp } });
  };
  const openPage = async (project: string) => {
    const answer = await commands.openModPage(project);
    setNotOpened(answer.status === "ok" ? "" : answer.error.message);
  };
  const isEmpty = entries.length === 0;
  const add = (
    <ButtonLink primary={isEmpty} href={addressOfAddToPreset(id, shelf)} onClick={openHere}>
      {!isEmpty && (
        <Icon size={16} strokeWidth={2.5}>
          <path d="M12 5v14M5 12h14" />
        </Icon>
      )}
      {about.add()}
    </ButtonLink>
  );

  return (
    <section ref={part} tabIndex={-1} aria-label={about.title()} className="preset-mods">
      <Problem toView>{notOpened}</Problem>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="preset-news">
        {removed}
      </p>
      {isEmpty ? (
        <div className="not-here-yet">
          <p>{about.none()}</p>
          {add}
        </div>
      ) : (
        <PresetTable
          shelf={shelf}
          entries={entries}
          nameOf={nameOf}
          {...answer}
          tools={
            <>
              {answer.games && (about.packs || answer.games.mods > 0) && answer.games.games.length > 0 && (
                <MoreMenu list={about.title()} groups={[[{ name: say("presets.games.numbers"), on: hasNumbers, onChange: onNumbers }]]} />
              )}
              {add}
            </>
          }
          hasNumbers={hasNumbers}
          onPage={(project) => void openPage(project)}
          onRemove={(entry) => void remove(entry)}
          onMove={move}
        />
      )}
      {about.packs && !isEmpty && (
        <div className="preset-notes">
          {about.packs === "shader" ? <p>{say("presets.shaders.iris")}</p> : entries.length > 1 && <p>{say("instance-packs.which-wins")}</p>}
          <p>{say("presets.packs.builds")}</p>
        </div>
      )}
      <p role="status" className="only-heard">
        {place > 0 && say("instance-packs.place", { name: nameOf(entries[place - 1]!), place, count: entries.length })}
      </p>
    </section>
  );
}
