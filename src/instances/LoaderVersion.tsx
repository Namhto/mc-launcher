import { useEffect, useRef, useState } from "react";
import { commands, type Instance, type Loader, type LoaderTooOld } from "../core/bindings";
import { LoaderRow } from "../parts/LoaderRow";
import { useFabric } from "../parts/useFabric";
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
  const { versions, asking, problem, askAgain } = useFabric(instance.game.version);
  const tooOld = useTooOld(instance, loader.version);
  const news = useRef<HTMLSpanElement>(null);
  return (
    <LoaderRow
      value={loader.version}
      versions={versions}
      onChange={(version) => onChange({ ...loader, version })}
      line={
        // It stays, so that a screen reader hears what appears in it.
        <span role="status" ref={news} tabIndex={-1}>
          {asking ? say("loader.asking") : problem?.message}
        </span>
      }
      problem={tooOld ? whoAsks(tooOld) : ""}
      askAgain={
        problem &&
        (() => {
          // The button goes away, and the answer comes in the line.
          news.current?.focus();
          askAgain();
        })
      }
    />
  );
}

function whoAsks({ mods, needed }: LoaderTooOld) {
  const [name = "", ...others] = mods;
  if (others.length === 0) return say("loader.too-old", { name, version: needed });
  const key = mods.length > NAMED ? "loader.too-old-for-many" : "loader.too-old-for-several";
  return say(key, { count: mods.length, version: needed, names: mods.slice(0, NAMED).join(", ") });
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
