import type { ReactNode, Ref } from "react";
import { day } from "../text/day";
import "./versionRows.css";

interface Row {
  id: string;
  /** What the player reads for it, when that is not the ID. */
  name?: string;
  /** What there is to know about it. */
  about?: ReactNode;
  /** The day it came out, in seconds since 1970. */
  released: number;
}

interface Props {
  /** What a screen reader reads for the list. */
  name: string;
  versions: Row[];
  /** The ID of the chosen one. */
  value: string;
  onChange: (id: string) => void;
  /** The row that is chosen. */
  chosen?: Ref<HTMLInputElement>;
}

/** Versions of something, of which the player chooses one. The caller gives them in their order. */
export const VersionRows = ({ name, versions, value, onChange, chosen }: Props) => (
  <div className="versions-list" role="radiogroup" aria-label={name}>
    {versions.map((version) => (
      <label key={version.id} className="version">
        <input
          type="radio"
          name="version"
          ref={version.id === value ? chosen : undefined}
          checked={version.id === value}
          onChange={() => onChange(version.id)}
        />
        <span className="version-id" title={version.name}>
          {version.name ?? version.id}
        </span> {version.about}{" "}
        <span className="version-day">{day(version.released)}</span>
      </label>
    ))}
  </div>
);
