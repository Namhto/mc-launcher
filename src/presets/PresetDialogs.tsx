import { type ReactNode, useRef, useState } from "react";
import { commands } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { nameOfCopy } from "../parts/nameOfCopy";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";
import { afterChanges } from "./usePresets";

type Of = { id: string; name: string };

interface Asks {
  title: string;
  action: string;
  /** What the field is for. */
  label: string;
  /** The name that is there at first. */
  begin?: string;
  /** Makes the preset with that name. */
  make: (name: string) => ReturnType<typeof commands.createPreset>;
  onClose: () => void;
  /** It is there, and has this ID. */
  onDone: (id: string) => void;
  children?: ReactNode;
}

function NameDialog({ title, action, label, begin = "", make, onClose, onDone, children }: Asks) {
  const [name, setName] = useState(begin);
  const made = useRef("");
  const { problem, run } = useOnce(
    async () => {
      const answer = await afterChanges(() => make(name));
      if (answer.status === "ok") made.current = answer.data.id;
      return answer;
    },
    () => onDone(made.current),
  );
  return (
    <Dialog title={title} action={action} problem={problem} onAction={() => void run()} onClose={onClose}>
      {children}
      <label className="dialog-field">
        {label}
        <input type="text" value={name} spellCheck={false} autoComplete="off" autoFocus onChange={(event) => setName(event.target.value)} />
      </label>
    </Dialog>
  );
}

/** Asks for the name of a new preset. */
export const NewPreset = (events: Pick<Asks, "onClose" | "onDone">) => (
  <NameDialog title={say("presets.new")} action={say("presets.new.do")} label={say("presets.new.name")} make={(name) => commands.createPreset(name)} {...events} />
);

/** Asks for the name of a copy. */
export const DuplicatePreset = ({ preset, ...events }: { preset: Of } & Pick<Asks, "onClose" | "onDone">) => (
  <NameDialog
    title={say("duplicate.title", { name: preset.name })}
    action={say("duplicate.do")}
    label={say("duplicate.name")}
    begin={nameOfCopy(preset.name)}
    make={(name) => commands.duplicatePreset(preset.id, name)}
    {...events}
  >
    <p>{say("presets.duplicate.line")}</p>
  </NameDialog>
);

/** Asks before a preset goes. */
export function DeletePreset({ preset, onClose, onDone }: { preset: Of; onClose: () => void; onDone: () => void }) {
  const { problem, run } = useOnce(() => afterChanges(() => commands.deletePreset(preset.id)), onDone);
  return (
    <Dialog title={say("delete.title", { name: preset.name })} action={say("delete.do")} danger problem={problem} onAction={() => void run()} onClose={onClose}>
      <p>{say("presets.delete.line")}</p>
    </Dialog>
  );
}
