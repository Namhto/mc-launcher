import { useId } from "react";
import type { Collector, PresetChange, PresetJava as Java } from "../core/bindings";
import { COLLECTORS } from "../parts/collectors";
import { Dropdown } from "../parts/Dropdown";
import { inWords } from "../parts/Memory";
import { Row } from "../parts/Rows";
import { TextRow } from "../parts/TextRow";
import { say } from "../text/say";

/** The entry for a setting that the preset leaves open. */
const AS_USUAL = "";

/** Enough for a heavy preset. An instance has a slider for everything between. */
const SIZES = [4, 6, 8, 12, 16].map((gb) => gb * 1024);

/** Whether a preset says anything about Java. */
export const hasJava = ({ memoryMb, gc, count }: Java) => memoryMb != null || gc != null || count > 0;

/** What a preset says about Java, in a few words for each setting. */
export function javaInWords({ memoryMb, gc, count }: Java): string {
  const all = [];
  if (memoryMb != null) all.push(say("presets.java.memory", { size: inWords(memoryMb) }));
  if (gc != null) all.push(say("presets.java.gc", { name: COLLECTORS[gc].name() }));
  if (count > 0) all.push(say("java.link.some", { count }));
  return all.join(", ");
}

interface Props {
  java: Java;
  onChange: (change: PresetChange) => void;
}

/** The rows for the Java settings that a preset brings with it. */
export function PresetJava({ java: { memoryMb, gc, options }, onChange }: Props) {
  const [memory, collector] = [useId(), useId()];
  const sizes = new Map([[AS_USUAL, say("presets.java.usual")]]);
  // Another size can be written into the file by hand.
  const all = new Set([...SIZES, ...(memoryMb == null ? [] : [memoryMb])]);
  for (const size of [...all].sort((one, other) => one - other)) sizes.set(String(size), inWords(size));
  const names = new Map([[AS_USUAL, say("presets.java.usual")]]);
  for (const [value, { name }] of Object.entries(COLLECTORS)) names.set(value, name());
  return (
    <>
      <Row name={<span id={memory}>{say("memory.title")}</span>} line={say("presets.java.line")}>
        <Dropdown
          labelledBy={memory}
          options={sizes}
          value={memoryMb == null ? AS_USUAL : String(memoryMb)}
          onChange={(size) => onChange({ type: "memory", data: size === AS_USUAL ? null : Number(size) })}
        />
      </Row>
      <Row name={<span id={collector}>{say("java.gc")}</span>} line={say("java.gc.line")}>
        <Dropdown
          labelledBy={collector}
          options={names}
          lines={Object.fromEntries(Object.entries(COLLECTORS).map(([value, { line }]) => [value, line()]))}
          value={gc ?? AS_USUAL}
          onChange={(chosen) => onChange({ type: "collector", data: chosen === AS_USUAL ? null : (chosen as Collector) })}
        />
      </Row>
      <TextRow name={say("java.extra")} line={say("presets.java.options.line")} value={options} isCode onChange={(data) => onChange({ type: "javaOptions", data })} />
    </>
  );
}
