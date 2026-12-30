import { useId } from "react";
import type { PresetChange, PresetSeen, Stage } from "../core/bindings";
import { Dropdown } from "../parts/Dropdown";
import { PresetMemory } from "../parts/Memory";
import { MoreOptions } from "../parts/MoreOptions";
import { Row, Rows } from "../parts/Rows";
import { TextRow } from "../parts/TextRow";
import { say, type TextKey } from "../text/say";
import { PresetJava } from "./PresetJava";

interface Props {
  preset: PresetSeen;
  /** Changes it, which is seen at once. */
  onChange: (change: PresetChange) => void;
}

/** The settings of a preset, in the order of those of an instance. */
export function PresetSettings({ preset: { name, description, builds, java }, onChange }: Props) {
  return (
    <div className="tab-settings as-form">
      <PresetMemory value={java.memoryMb ?? null} onChange={(data) => onChange({ type: "memory", data })} />
      <Rows>
        <TextRow name={say("presets.name")} value={name} onChange={(data) => onChange({ type: "name", data })} />
        <TextRow name={say("presets.description")} value={description} onChange={(data) => onChange({ type: "description", data })} />
        <Builds value={builds} onChange={(data) => onChange({ type: "builds", data })} />
      </Rows>
      <MoreOptions rows hint={say("presets.more")} changed={java.gc != null || java.count > 0}>
        <PresetJava java={java} onChange={onChange} />
      </MoreOptions>
    </div>
  );
}

const BUILDS: Record<Stage, { name: TextKey; line: TextKey }> = {
  release: { name: "presets.builds.release", line: "presets.builds.line" },
  beta: { name: "presets.builds.beta", line: "presets.builds.line-betas" },
  alpha: { name: "presets.builds.alpha", line: "presets.builds.line-alphas" },
};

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
