import { useMemo, useRef, useState } from "react";
import type { GameVersion, GameVersions, Kind } from "../core/bindings";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { day } from "../text/day";
import { say } from "../text/say";
import { fits } from "./search";

interface Props {
  versions: GameVersions;
  /** The ID of the version that the player chose, or nothing for the latest release, whichever that is. */
  value: string | undefined;
  onChange: (id: string | undefined) => void;
}

/** The version and the day it came out. */
function About({ version }: { version: GameVersion }) {
  return (
    <>
      <span className="version-id">{version.id}</span> · {day(version.released)}
    </>
  );
}

/** The game version of an instance: the latest release, unless the player asks for another one. */
export function VersionChoice({ versions, value, onChange }: Props) {
  const [another, setAnother] = useState(value !== undefined);
  const find = (id: string) => versions.versions.find((version) => version.id === id);
  const latest = find(versions.latest);
  const chosen = value === undefined ? undefined : find(value);

  return (
    <fieldset className="versions">
      <legend>{say("versions.title")}</legend>
      <div className="versions-ways">
        <label className="versions-way">
          <span className="versions-way-name">
            <input
              type="radio"
              name="way"
              checked={!another}
              onChange={() => {
                setAnother(false);
                onChange(undefined);
              }}
            />
            {say("versions.latest")}
          </span>{" "}
          <span className="versions-way-line">{latest && <About version={latest} />}</span>
        </label>
        <label className="versions-way">
          <span className="versions-way-name">
            <input type="radio" name="way" checked={another} onChange={() => setAnother(true)} />
            {say("versions.another")}
          </span>{" "}
          <span className="versions-way-line">
            {chosen ? <About version={chosen} /> : say("versions.another.line")}
          </span>
        </label>
      </div>
      {another && <VersionList versions={versions.versions} value={value ?? versions.latest} onChange={onChange} />}
    </fieldset>
  );
}

type Shown = Kind | "all";

/** Every version, by its sort and by what the player types. */
function VersionList({ versions, value, onChange }: Omit<Props, "versions"> & { versions: GameVersion[] }) {
  const [shown, setShown] = useState<Shown>("release");
  const [typed, setTyped] = useState("");
  const search = useRef<HTMLInputElement>(null);

  const found = useMemo(() => versions.filter(({ id }) => fits(id, typed)), [versions, typed]);
  const list = shown === "all" ? found : found.filter(({ kind }) => kind === shown);

  return (
    <>
      <div className="versions-filter">
        <label className="versions-search">
          {say("versions.search")}
          <input
            type="search"
            ref={search}
            value={typed}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => setTyped(event.target.value)}
          />
        </label>
        <Choice<Shown>
          name={say("versions.show")}
          options={{
            release: say("versions.show.releases"),
            snapshot: say("versions.show.snapshots"),
            old: say("versions.show.old"),
            all: say("versions.show.all"),
          }}
          value={shown}
          onChange={setShown}
        />
      </div>
      <div className="versions-found">
        <p role="status">{say("versions.found", { count: list.length })}</p>
        {list.length === 0 && found.length > 0 && (
          <Button
            onClick={() => {
              setShown("all");
              // The button goes away.
              search.current?.focus();
            }}
          >
            {say("versions.search-all", { count: found.length })}
          </Button>
        )}
      </div>
      {list.length > 0 && (
        <div className="versions-list" role="radiogroup" aria-label={say("versions.list")}>
          {list.map((version) => (
            <label key={version.id} className="version">
              <input
                type="radio"
                name="version"
                checked={version.id === value}
                onChange={() => onChange(version.id)}
              />
              <span className="version-id">{version.id}</span>{" "}
              {version.kind !== "release" && (
                <span className="version-kind">
                  {say(version.kind === "old" ? "versions.kind.old" : "versions.kind.snapshot")}
                </span>
              )}{" "}
              <span className="version-day">{day(version.released)}</span>
            </label>
          ))}
        </div>
      )}
    </>
  );
}
