import { useRef, useState } from "react";
import { commands, type Instance } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { say } from "../text/say";

interface Props<Of> {
  instance: Of;
  /** The player changed their mind. */
  onClose: () => void;
  /** It is done, or has begun. */
  onDone: () => void;
}

type Answer = Awaited<ReturnType<typeof commands.duplicateInstance | typeof commands.deleteInstance>>;

/** Asks the core once, however often the button is pressed, and keeps why it refused. */
function useOnce(ask: () => Promise<Answer>, onDone: () => void) {
  const [problem, setProblem] = useState("");
  /** Not a state, because a second press can come before the next drawing. */
  const isAsking = useRef(false);
  const run = async () => {
    if (isAsking.current) return;
    isAsking.current = true;
    const answer = await ask();
    isAsking.current = false;
    if (answer.status === "ok") onDone();
    else setProblem(answer.error.message);
  };
  return { problem, run };
}

/** Asks for the name of a copy, and whether the worlds come along. */
export function DuplicateDialog({ instance, onClose, onDone }: Props<Pick<Instance, "id" | "name" | "worlds">>) {
  const [name, setName] = useState(say("duplicate.name-of-copy", { name: instance.name }));
  const [worlds, setWorlds] = useState(true);
  const { problem, run } = useOnce(() => commands.duplicateInstance(instance.id, { name, worlds }), onDone);
  return (
    <Dialog
      title={say("duplicate.title", { name: instance.name })}
      action={say("duplicate.do")}
      problem={problem}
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
  const { problem, run } = useOnce(() => commands.deleteInstance(id, typed), onDone);
  return (
    <Dialog
      title={say("delete.title", { name })}
      action={say("delete.do")}
      danger
      problem={problem}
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
