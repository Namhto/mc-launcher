import { useEffect, useId, useState } from "react";
import { commands, type Instance, type Loader, type LoaderTooOld, type LoaderVersions } from "../core/bindings";
import { Dropdown } from "../parts/Dropdown";
import { Row } from "../parts/Rows";
import { say } from "../text/say";

interface Props {
  instance: Instance;
  loader: Loader;
  onChange: (loader: Loader) => void;
}

/** How many mods are named when several ask for a newer loader. */
const NAMED = 3;

/** The version of Fabric's loader. An instance keeps the one it has, also when there is a newer one. */
export function LoaderVersion({ instance, loader, onChange }: Props) {
  const { versions, problem } = useVersionsOfFabric(instance);
  const tooOld = useTooOld(instance, loader.version);
  const id = useId();
  // Fabric may have taken the version away, and without a list there is this one alone.
  const known = versions?.all.map(({ version }) => version) ?? [];
  const all = known.includes(loader.version) ? known : [loader.version, ...known];
  const inWords = (version: string) =>
    version === versions?.usual ? say("instance.loader.recommended", { version }) : version;
  return (
    <Row
      name={<span id={id}>{say("instance.loader")}</span>}
      line={problem}
      problem={tooOld ? whoAsks(tooOld) : ""}
    >
      <Dropdown
        labelledBy={id}
        options={Object.fromEntries(all.map((version) => [version, inWords(version)]))}
        value={loader.version}
        onChange={(version) => onChange({ ...loader, version })}
      />
    </Row>
  );
}

function whoAsks({ mods, needed }: LoaderTooOld) {
  const [name = "", ...others] = mods;
  if (others.length === 0) return say("instance.loader.too-old", { name, version: needed });
  const key = mods.length > NAMED ? "instance.loader.too-old-for-many" : "instance.loader.too-old-for-several";
  return say(key, { count: mods.length, version: needed, names: mods.slice(0, NAMED).join(", ") });
}

/** The versions there are. Fabric is asked again when the instance is looked at again, and the core keeps the
 * answer for a while. */
function useVersionsOfFabric(instance: Instance) {
  const [versions, setVersions] = useState<LoaderVersions>();
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    void commands.fabricVersions(instance.game.version).then((answer) => {
      if (!active) return;
      setProblem(answer.status === "error" ? answer.error.message : "");
      if (answer.status === "error") return;
      const { support } = answer.data;
      setVersions(support.type === "supported" ? support.data : undefined);
    });
    return () => {
      active = false;
    };
  }, [instance]);
  return { versions, problem };
}

/** The mods that ask for a newer loader than this one. The mods can be others when the instance is looked at
 * again. */
function useTooOld(instance: Instance, version: string) {
  const [found, setFound] = useState<{ version: string; tooOld: LoaderTooOld | null }>();
  useEffect(() => {
    let active = true;
    void commands.loaderTooOld(instance.id, version).then((answer) => {
      if (active) setFound({ version, tooOld: answer.status === "ok" ? answer.data : null });
    });
    return () => {
      active = false;
    };
  }, [instance, version]);
  return found?.version === version ? found.tooOld : null;
}
