import { useLayoutEffect, useRef, useState } from "react";
import { commands, type EntrySeen, type PresetChange, type PresetSeen } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { openHere } from "../shell/openHere";
import { addressOfAddToPreset } from "../shell/route";
import { say } from "../text/say";
import { keyOf, PresetTable } from "./PresetTable";
import type { useGames } from "./useGames";
import { useModNames } from "./useModNames";

interface Props {
  preset: PresetSeen;
  /** For which versions of the player's instances it is ready. */
  answer: ReturnType<typeof useGames>;
  /** Whether the numbers of the builds are shown. */
  hasNumbers: boolean;
  onNumbers: (hasNumbers: boolean) => void;
  /** Changes it, and says why that was refused, or nothing. It is seen when it is saved. */
  onAsk: (change: PresetChange) => Promise<string>;
}

/** What is in a preset. */
export function PresetMods({ preset: { id, entries }, answer: { tries, ...answer }, hasNumbers, onNumbers, onAsk }: Props) {
  const known = useModNames(entries.map(({ project }) => project), tries);
  const nameOf = ({ project, kind, short }: EntrySeen) => known(project) ?? short ?? say(kind === "datapack" ? "presets.unknown-pack" : "presets.unknown-mod");
  const [notOpened, setNotOpened] = useState("");
  const [removed, setRemoved] = useState("");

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
    around.current = [...keys.slice(at + 1), ...keys.slice(0, at).reverse(), "none"];
    const refused = await onAsk({ type: "remove", data: { project, kind } });
    if (refused) around.current = [];
    else setRemoved(say("remove-mod.done", { names: nameOf(entry) }));
  };
  const openPage = async (project: string) => {
    const answer = await commands.openModPage(project);
    setNotOpened(answer.status === "ok" ? "" : answer.error.message);
  };
  const isEmpty = entries.length === 0;
  const addMods = (
    <ButtonLink primary={isEmpty} href={addressOfAddToPreset(id)} onClick={openHere}>
      {!isEmpty && (
        <Icon size={16} strokeWidth={2.5}>
          <path d="M12 5v14M5 12h14" />
        </Icon>
      )}
      {say("mods.title")}
    </ButtonLink>
  );

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-mods.title")} className="preset-mods">
      <Problem toView>{notOpened}</Problem>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="preset-news">
        {removed}
      </p>
      {isEmpty ? (
        <div className="not-here-yet">
          <p>{say("presets.empty")}</p>
          {addMods}
        </div>
      ) : (
        <PresetTable
          entries={entries}
          nameOf={nameOf}
          {...answer}
          tools={
            <>
              {answer.games && answer.games.mods > 0 && answer.games.games.length > 0 && (
                <MoreMenu list={say("instance-mods.title")} groups={[[{ name: say("presets.games.numbers"), on: hasNumbers, onChange: onNumbers }]]} />
              )}
              {addMods}
            </>
          }
          hasNumbers={hasNumbers}
          onPage={(project) => void openPage(project)}
          onRemove={(entry) => void remove(entry)}
        />
      )}
    </section>
  );
}
