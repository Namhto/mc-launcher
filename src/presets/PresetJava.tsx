import { useId } from "react";
import type { Collector, Followed, PresetChange, PresetJava as Java } from "../core/bindings";
import { COLLECTORS } from "../parts/collectors";
import { Dropdown } from "../parts/Dropdown";
import { inWords } from "../parts/Memory";
import { Row } from "../parts/Rows";
import { TextRow } from "../parts/TextRow";
import { say } from "../text/say";

/** The entry for a setting that the preset leaves open. */
const AS_USUAL = "";

/** Whether a preset says anything about Java. */
export const hasJava = ({ memoryMb, gc, count }: Java) => memoryMb != null || gc != null || count > 0;

/** What an instance will follow of a preset, and what it will not. */
export function followedInWords({ memoryMb, gc, count, off }: Followed): string {
  const all = [];
  if (memoryMb != null) all.push(say("presets.java.memory", { size: inWords(memoryMb) }));
  if (gc != null) all.push(say("presets.java.gc", { name: COLLECTORS[gc].name() }));
  if (count > 0) all.push(say("java.link.some", { count }));
  const lines = [all.length > 0 ? say("apply.java.line", { parts: all.join(", ") }) : say("apply.java.none")];
  if (off > 0) lines.push(say("apply.java.off", { count: off }));
  return lines.join(" ");
}

interface Props {
  java: Java;
  onChange: (change: PresetChange) => void;
}

/** The rows for what a preset says about Java besides the memory. */
export function PresetJava({ java: { gc, options, off }, onChange }: Props) {
  const collector = useId();
  const names = new Map([[AS_USUAL, say("presets.java.usual")]]);
  for (const [value, { name }] of Object.entries(COLLECTORS)) names.set(value, name());
  return (
    <>
      <Row name={<span id={collector}>{say("java.gc")}</span>} line={say("java.gc.line")}>
        <Dropdown
          labelledBy={collector}
          options={names}
          lines={Object.fromEntries(Object.entries(COLLECTORS).map(([value, { line }]) => [value, line()]))}
          value={gc ?? AS_USUAL}
          onChange={(chosen) => onChange({ type: "collector", data: chosen === AS_USUAL ? null : (chosen as Collector) })}
        />
      </Row>
      <TextRow name={say("java.extra")} line={off > 0 ? say("presets.java.options.off", { count: off }) : say("presets.java.options.line")} value={options} isCode onChange={(data) => onChange({ type: "javaOptions", data })} />
    </>
  );
}
