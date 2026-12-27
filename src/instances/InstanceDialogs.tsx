import { useState } from "react";
import { commands, type Instance } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";

interface Props<Of> {
  instance: Of;
  /** The player changed their mind. */
  onClose: () => void;
  /** It is done, or has begun. */
  onDone: () => void;
}

/** The most signs in a name, as in `instance.rs` of the core. */
const LONGEST_NAME = 60;

/** A name for a copy that the core takes, also when the one of the original is long. */
function nameOfCopy(name: string): string {
  const room = LONGEST_NAME - [...say("duplicate.name-of-copy", { name: "" })].length;
  return say("duplicate.name-of-copy", { name: [...name].slice(0, room).join("").trimEnd() });
}

/** Asks for the name of a copy, and whether the worlds come along. */
export function DuplicateDialog({ instance, onClose, onDone }: Props<Pick<Instance, "id" | "name" | "worlds">>) {
  const [name, setName] = useState(nameOfCopy(instance.name));
  const [worlds, setWorlds] = useState(true);
  const { problem, isBusy, run } = useOnce(() => commands.duplicateInstance(instance.id, { name, worlds }), onDone);
  return (
    <Dialog
      title={say("duplicate.title", { name: instance.name })}
      action={say("duplicate.do")}
      problem={problem}
      busy={isBusy ? say("duplicate.busy") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say("duplicate.line")}</p>
      <label className="dialog-field">
        {say("duplicate.name")}
        <input
          type="text"
          value={name}
          spellCheck={false}
          autoComplete="off"
          autoFocus
          onChange={(event) => setName(event.target.value)}
        />
      </label>
      {instance.worlds > 0 && (
        <label className="dialog-check">
          <input type="checkbox" checked={worlds} onChange={(event) => setWorlds(event.target.checked)} />
          {say("duplicate.worlds", { count: instance.worlds })}
        </label>
      )}
    </Dialog>
  );
}

/** Asks before an instance goes. With worlds in it, the player types its name. */
export function DeleteDialog({ instance, onClose, onDone }: Props<Pick<Instance, "id" | "name" | "worlds">>) {
  const { id, name, worlds } = instance;
  const [typed, setTyped] = useState("");
  const { problem, isBusy, run } = useOnce(() => commands.deleteInstance(id, typed), onDone);
  return (
    <Dialog
      title={say("delete.title", { name })}
      action={say("delete.do")}
      danger
      problem={problem}
      busy={isBusy ? say("delete.busy") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      <p>{say("delete.line")}</p>
      {worlds > 0 && (
        <label className="dialog-field">
          {say("delete.type-name", { count: worlds })}
          <input
            type="text"
            value={typed}
            spellCheck={false}
            autoComplete="off"
            autoFocus
            onChange={(event) => setTyped(event.target.value)}
          />
        </label>
      )}
    </Dialog>
  );
}
