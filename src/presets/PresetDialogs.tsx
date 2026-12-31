import { type ReactNode, useRef, useState } from "react";
import { commands, type Portable, type PresetSeen } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { nameOfCopy } from "../parts/nameOfCopy";
import { someOf } from "../parts/someOf";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";
import { hasJava } from "./PresetJava";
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
  /** What there is to know beside it, which can be long. */
  below?: ReactNode;
}

function NameDialog({ title, action, label, begin = "", make, onClose, onDone, children, below }: Asks) {
  const [name, setName] = useState(begin);
  const made = useRef("");
  const { problem, isBusy, run } = useOnce(
    async () => {
      const answer = await afterChanges(() => make(name));
      if (answer.status === "ok") made.current = answer.data.id;
      return answer;
    },
    () => onDone(made.current),
  );
  return (
    <Dialog title={title} action={action} problem={problem} busy={isBusy ? say("presets.busy") : ""} onAction={() => void run()} onClose={onClose}>
      {children}
      <label className="dialog-field">
        {label}
        <input type="text" value={name} spellCheck={false} autoComplete="off" autoFocus onChange={(event) => setName(event.target.value)} />
      </label>
      {below}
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

interface OfASave {
  instance: Of;
  portable: Portable;
  /** The player was at the packs of the instance, and wants those alone. */
  isForPacks?: boolean;
}

/** Asks for the name of a preset with the mods of an instance, and says which of them it gets. The packs come along when the player wants them. */
export function SaveAsPreset({ instance, portable, isForPacks = false, ...events }: OfASave & Pick<Asks, "onClose" | "onDone">) {
  const told = isForPacks ? { ...portable, mods: [], pinned: [], local: [], off: [], libraries: false, strays: [] } : portable;
  const { mods, pinned, off, libraries, strays } = told;
  const packs = portable.packs.flatMap(({ known }) => known);
  const [isTicked, setTicked] = useState(false);
  const hasMods = [mods, told.local, off, strays].some((some) => some.length > 0);
  // Without mods the packs are all there is.
  const isWithPacks = packs.length > 0 && (isTicked || mods.length === 0);
  const local = [...told.local, ...(isWithPacks || !hasMods ? portable.packs.flatMap(({ local }) => local) : [])];
  const isOff = [...off, ...(isWithPacks || !hasMods ? portable.packs.flatMap((packs) => packs.off) : [])];
  const title = hasMods ? say("presets.save") : say("presets.save-packs");
  const lines = (
    <>
      {mods.length > 0 ? (
        <p>
          <strong>{say("presets.save.mods", { count: mods.length })}</strong> {someOf(mods)}
        </p>
      ) : (
        (hasMods || packs.length === 0) && <p>{say(hasMods ? "presets.save.none" : "presets.save.none-packs")}</p>
      )}
      {libraries && <p>{say("presets.save.libraries")}</p>}
      {packs.length > 0 &&
        (mods.length === 0 ? (
          <p>
            <strong>{say("presets.save.packs-too", { count: packs.length })}</strong> {someOf(packs)}
          </p>
        ) : (
          <label className="dialog-check">
            <input type="checkbox" checked={isTicked} onChange={(event) => setTicked(event.target.checked)} />
            <span>
              {say("presets.save.packs", { count: packs.length })} {someOf(packs)}
            </span>
          </label>
        ))}
      {pinned.length > 0 && <p>{say("presets.save.pinned", { names: pinned.join(", ") })}</p>}
      {local.length > 0 && <p>{say("presets.save.local", { names: local.join(", ") })}</p>}
      {isOff.length > 0 && <p>{say("presets.save.off", { names: isOff.join(", ") })}</p>}
      {strays.length > 0 && <p>{say("presets.save.strays", { names: strays.join(", ") })}</p>}
    </>
  );
  if (mods.length + packs.length === 0) {
    return (
      <Dialog title={title} cancel={say("dialog.close")} problem="" onClose={events.onClose}>
        {lines}
      </Dialog>
    );
  }
  return (
    <NameDialog
      title={title}
      action={say("presets.save.do")}
      label={say("presets.save.name")}
      begin={instance.name}
      make={(name) => commands.saveAsPreset(instance.id, name, isForPacks ? "packs" : isWithPacks ? "modsAndPacks" : "mods")}
      below={lines}
      {...events}
    />
  );
}

interface OfADelete {
  preset: Of & Partial<Pick<PresetSeen, "java">>;
  /** The names of the instances that it was applied to. The question has all of them. */
  usedBy: string[];
  onClose: () => void;
  onDone: () => void;
}

/** Asks before a preset goes. Nobody knows what one that cannot be read says about Java. */
export function DeletePreset({ preset, usedBy, onClose, onDone }: OfADelete) {
  const { problem, run } = useOnce(() => afterChanges(() => commands.deletePreset(preset.id)), onDone);
  return (
    <Dialog title={say("delete.title", { name: preset.name })} action={say("delete.do")} danger problem={problem} onAction={() => void run()} onClose={onClose}>
      <p>{preset.java && hasJava(preset.java) ? say("presets.delete.line-java") : say("presets.delete.line")}</p>
      {usedBy.length > 0 && <p>{say("presets.delete.used", { count: usedBy.length, names: usedBy.join(", ") })}</p>}
    </Dialog>
  );
}
