import { type Ref, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type CoreError, type EntrySeen, type PresetChange, type PresetSeen, type Stage } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { Dropdown } from "../parts/Dropdown";
import { ModPicture } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { Row } from "../parts/Rows";
import { Table } from "../parts/Table";
import { TextRow } from "../parts/TextRow";
import { openHere } from "../shell/openHere";
import { addressOfAddToPreset } from "../shell/route";
import { say, type TextKey } from "../text/say";
import { useModNames } from "./useModNames";
import { savePreset } from "./usePresets";

interface Props {
  preset: PresetSeen;
  /** Gets the keyboard when the preset was just made. */
  title: Ref<HTMLHeadingElement>;
  /** Something about it is different now. */
  onChanged: () => Promise<void>;
  onDuplicate: () => void;
  onDelete: () => void;
}

const BUILDS: Record<Stage, { name: TextKey; line: TextKey }> = {
  release: { name: "presets.builds.release", line: "presets.builds.line" },
  beta: { name: "presets.builds.beta", line: "presets.builds.line-betas" },
  alpha: { name: "presets.builds.alpha", line: "presets.builds.line-alphas" },
};

/** One preset: what is in it, and what can be done with it. */
export function PresetPart({ preset, title, onChanged, onDuplicate, onDelete }: Props) {
  const { id, name, description, builds, entries } = preset;
  const nameOf = useModNames(entries.map(({ project }) => project));
  const [refused, setRefused] = useState("");
  const [removed, setRemoved] = useState("");
  const sayHow = (answer: { status: "ok" } | { status: "error"; error: CoreError }) => setRefused(answer.status === "ok" ? "" : answer.error.message);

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

  const change = async (wanted: PresetChange) => {
    const answer = await savePreset(() => commands.changePreset(id, wanted));
    sayHow(answer);
    await onChanged();
    return answer.status === "ok";
  };
  const remove = async (entry: EntrySeen) => {
    const keys = entries.map(keyOf);
    const at = keys.indexOf(keyOf(entry));
    const { project, kind } = entry;
    setRemoved("");
    around.current = [...keys.slice(at + 1), ...keys.slice(0, at).reverse(), "none"];
    const isGone = await change({ type: "remove", data: { project, kind } });
    if (isGone) setRemoved(say("remove-mod.done", { names: nameOf(project) ?? entry.short }));
    else around.current = [];
  };
  const addMods = say("mods.title");
  const openAddMods = () => (window.location.hash = addressOfAddToPreset(id));

  return (
    <section ref={part} tabIndex={-1} aria-label={name} className="preset">
      <div className="preset-head">
        <div>
          <h2 ref={title} tabIndex={-1} className="preset-name">
            {name}
          </h2>
          {description && <p>{description}</p>}
        </div>
        <MoreMenu
          list={name}
          groups={[entries.length > 0 ? [{ name: addMods, onChoose: openAddMods }] : [], [{ name: say("duplicate.menu"), onChoose: onDuplicate }]]}
          danger={[{ name: say("delete.menu"), onChoose: onDelete }]}
        />
      </div>
      <Problem toView>{refused}</Problem>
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
        <Table label={say("presets.entries")} columns={[{ name: say("presets.mod") }, { name: say("more-menu.title"), width: "preset-of-menu", isQuiet: true }]}>
          {entries.map((entry) => {
            const { project, kind, short } = entry;
            const called = nameOf(project) ?? short;
            return (
              <tr key={keyOf(entry)} data-row={keyOf(entry)} tabIndex={-1} aria-label={called}>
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
                <td>
                  <MoreMenu
                    of={called}
                    groups={[[{ name: say("instance-mods.open-page"), onChoose: () => void commands.openModPage(project).then(sayHow) }]]}
                    danger={[{ name: say("remove-mod.do"), onChoose: () => void remove(entry) }]}
                  />
                </td>
              </tr>
            );
          })}
        </Table>
      )}
      <MoreOptions rows hint={say("presets.more")} changed={builds !== "release"}>
        <TextRow name={say("presets.name")} value={name} onChange={(data) => void change({ type: "name", data })} />
        <TextRow name={say("presets.description")} value={description} onChange={(data) => void change({ type: "description", data })} />
        <Builds value={builds} onChange={(data) => void change({ type: "builds", data })} />
      </MoreOptions>
    </section>
  );
}

/** One project can be there as a mod and as a data pack. */
const keyOf = ({ kind, project }: EntrySeen) => `${kind} ${project}`;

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
