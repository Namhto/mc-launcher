import { useState } from "react";
import { commands, type Instance } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { nameOfCopy } from "../parts/nameOfCopy";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";
import { setLastCopy } from "./lastCopy";

interface Props<Of> {
  instance: Of;
  /** The player changed their mind. */
  onClose: () => void;
  /** It is done, or has begun. */
  onDone: () => void;
}

/** Asks for the name of a copy, and whether the worlds come along. */
export function DuplicateDialog({ instance, onClose, onDone }: Props<Pick<Instance, "id" | "name" | "worlds">>) {
  const [name, setName] = useState(nameOfCopy(instance.name));
  const [worlds, setWorlds] = useState(true);
  const duplicate = async () => {
    const answer = await commands.duplicateInstance(instance.id, { name, worlds });
    if (answer.status === "ok") setLastCopy(answer.data);
    return answer;
  };
  const { problem, isBusy, run } = useOnce(duplicate, onDone);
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
