import { type Ref, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type EntrySeen, type PresetChange, type PresetSeen, type Stage } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { Dropdown } from "../parts/Dropdown";
import { MoreMenu } from "../parts/MoreMenu";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { Row } from "../parts/Rows";
import { TextRow } from "../parts/TextRow";
import { openHere } from "../shell/openHere";
import { addressOfAddToPreset, addressOfApplyPreset } from "../shell/route";
import { say, type TextKey } from "../text/say";
import { keyOf, PresetTable } from "./PresetTable";
import { useGames } from "./useGames";
import { useModNames } from "./useModNames";

interface Props {
  preset: PresetSeen;
  /** The names of the instances that it was applied to. */
  usedBy: string[];
  /** Gets the keyboard when the preset was just made. */
  title: Ref<HTMLHeadingElement>;
  /** Changes it, which is seen at once. */
  onChange: (change: PresetChange) => void;
  /** Changes it, and says why that was refused, or nothing. It is seen when it is saved. */
  onAsk: (change: PresetChange) => Promise<string>;
  onDuplicate: () => void;
  onDelete: () => void;
}

const BUILDS: Record<Stage, { name: TextKey; line: TextKey }> = {
  release: { name: "presets.builds.release", line: "presets.builds.line" },
  beta: { name: "presets.builds.beta", line: "presets.builds.line-betas" },
  alpha: { name: "presets.builds.alpha", line: "presets.builds.line-alphas" },
};

/** One preset: what is in it, and what can be done with it. */
export function PresetPart({ preset, usedBy, title, onChange, onAsk, onDuplicate, onDelete }: Props) {
  const { id, name, description, builds, entries } = preset;
  const known = useModNames(entries.map(({ project }) => project));
  const nameOf = ({ project, kind, short }: EntrySeen) => known(project) ?? short ?? say(kind === "datapack" ? "presets.unknown-pack" : "presets.unknown-mod");
  const { games, isAsking, problem: notAnswered, again } = useGames(preset);
  const [hasNumbers, setHasNumbers] = useState(false);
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
  const addMods = say("mods.title");
  const openAddMods = () => (window.location.hash = addressOfAddToPreset(id));

  return (
    <section ref={part} tabIndex={-1} aria-label={name} className="preset">
      <div className="preset-head">
        <div>
          <h2 ref={title} tabIndex={-1} className="preset-name" title={name}>
            {name}
          </h2>
          {description && <p>{description}</p>}
        </div>
        <MoreMenu
          list={name}
          groups={[
            entries.length > 0 ? [{ name: addMods, onChoose: openAddMods }] : [],
            games && games.mods > 0 && games.games.length > 0 ? [{ name: say("presets.games.numbers"), on: hasNumbers, onChange: setHasNumbers }] : [],
            [{ name: say("duplicate.menu"), onChoose: onDuplicate }],
          ]}
          danger={[{ name: say("delete.menu"), onChoose: onDelete }]}
        />
        {entries.length > 0 && (
          <ButtonLink primary href={addressOfApplyPreset(id)} onClick={openHere}>
            {say("apply.to-an-instance")}
          </ButtonLink>
        )}
      </div>
      <Problem toView>{notOpened}</Problem>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="preset-news">
        {removed}
      </p>
      {entries.length === 0 ? (
        <div className="not-here-yet">
          <p>{say("presets.empty")}</p>
          <ButtonLink primary href={addressOfAddToPreset(id)} onClick={openHere}>
            {addMods}
          </ButtonLink>
        </div>
      ) : (
        <PresetTable
          entries={entries}
          nameOf={nameOf}
          games={games}
          isAsking={isAsking}
          problem={notAnswered}
          onAgain={() => {
            // The button goes away with the problem.
            part.current?.focus();
            again();
          }}
          hasNumbers={hasNumbers}
          onPage={(project) => void openPage(project)}
          onRemove={(entry) => void remove(entry)}
        />
      )}
      <MoreOptions rows hint={say(usedBy.length > 0 ? "presets.more-and-use" : "presets.more")} changed={builds !== "release"}>
        <TextRow name={say("presets.name")} value={name} onChange={(data) => onChange({ type: "name", data })} />
        <TextRow name={say("presets.description")} value={description} onChange={(data) => onChange({ type: "description", data })} />
        <Builds value={builds} onChange={(data) => onChange({ type: "builds", data })} />
        {usedBy.length > 0 && <Row name={say("presets.used-by")} line={usedBy.join(", ")} />}
      </MoreOptions>
    </section>
  );
}

/** The least finished builds that are taken without a question. */
function Builds({ value, onChange }: { value: Stage; onChange: (value: Stage) => void }) {
  const id = useId();
  // Alphas can be written into the file by hand.
  const stages: Stage[] = value === "alpha" ? ["release", "beta", "alpha"] : ["release", "beta"];
  return (
    <Row name={<span id={id}>{say("presets.builds")}</span>} line={say(BUILDS[value].line)}>
      <Dropdown
        labelledBy={id}
        options={Object.fromEntries(stages.map((stage) => [stage, say(BUILDS[stage].name)])) as Record<Stage, string>}
        value={value}
        onChange={onChange}
      />
    </Row>
  );
}
