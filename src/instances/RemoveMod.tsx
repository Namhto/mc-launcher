import { useEffect, useState } from "react";
import { commands, type InstanceMod, type ModRemoval } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";
import { someOf } from "./someOf";

interface Props {
  /** The instance. */
  id: string;
  mod: InstanceMod;
  /** Whether its game runs. The mod goes when that has ended. */
  isRunning: boolean;
  onClose: () => void;
  /** The names of the mods that are gone, or that go later. */
  onDone: (names: string[]) => void;
}

/** Asks before a mod goes, and offers to take away what only it needed. */
export function RemoveMod({ id, mod: { file, name }, isRunning, onClose, onDone }: Props) {
  const [removal, setRemoval] = useState<ModRemoval>();
  /** What the player says about the libraries, once they have. */
  const [chosen, setChosen] = useState<boolean>();

  useEffect(() => {
    let active = true;
    void commands.modRemoval(id, file).then((answer) => {
      // Without an answer the libraries stay, which does no harm.
      if (active) setRemoval(answer.status === "ok" ? answer.data : { libraries: [], unknown: [] });
    });
    return () => {
      active = false;
    };
  }, [id, file]);

  const libraries = removal?.libraries ?? [];
  const unknown = libraries.length > 0 ? (removal?.unknown ?? []) : [];
  const isWithLibraries = chosen ?? unknown.length === 0;
  const others = isWithLibraries ? libraries : [];
  const { problem, isBusy, run } = useOnce(
    () => commands.changeMods(id, [file, ...others.map((one) => one.file)], "remove"),
    () => onDone([name, ...others.map((one) => one.name)]),
  );

  return (
    <Dialog
      title={say("remove-mod.title", { name })}
      action={say("remove-mod.do")}
      danger
      problem={problem}
      busy={isBusy ? say("remove-mod.busy") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say(isRunning ? "remove-mod.line-later" : "remove-mod.line")}</p>
      {!removal && <p className="remove-mod-looking">{say("remove-mod.looking")}</p>}
      {libraries.length > 0 && (
        <label className="dialog-check">
          <input type="checkbox" checked={isWithLibraries} onChange={(event) => setChosen(event.target.checked)} />
          <span>{say("remove-mod.libraries", { names: someOf(libraries.map((one) => one.name)) })}</span>
        </label>
      )}
      {unknown.length > 0 && <p>{say("remove-mod.unknown", { names: someOf(unknown) })}</p>}
    </Dialog>
  );
}
