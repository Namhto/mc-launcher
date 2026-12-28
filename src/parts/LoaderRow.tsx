import { type ComponentProps, useId } from "react";
import type { LoaderVersions } from "../core/bindings";
import { say } from "../text/say";
import { Button } from "./Button";
import { Dropdown } from "./Dropdown";
import { Row } from "./Rows";

interface Props extends Pick<ComponentProps<typeof Row>, "line" | "problem"> {
  value: string;
  /** Without them there is the chosen one alone. */
  versions?: LoaderVersions;
  onChange: (version: string) => void;
  /** Asks Fabric again. It is there only when there was no answer. */
  askAgain?: () => void;
}

/** The version of Fabric's loader, the same on New instance and in the settings of an instance. */
export function LoaderRow({ value, versions, onChange, askAgain, ...row }: Props) {
  const id = useId();
  const known = versions?.all.map(({ version }) => version) ?? [];
  // Fabric may have taken the version away.
  const all = known.includes(value) ? known : [value, ...known];
  const inWords = (version: string) => (version === versions?.usual ? say("loader.recommended", { version }) : version);
  return (
    <Row name={<span id={id}>{say("loader.name")}</span>} {...row}>
      {askAgain && <Button onClick={askAgain}>{say("versions.try-again")}</Button>}
      <Dropdown
        labelledBy={id}
        options={Object.fromEntries(all.map((version) => [version, inWords(version)]))}
        value={value}
        onChange={onChange}
      />
    </Row>
  );
}
