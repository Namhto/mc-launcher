import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { commands, type InstanceMod, type ModRemoval } from "../core/bindings";
import { Dialog } from "./Dialog";
import { useOnce } from "./useOnce";
import { say } from "../text/say";
import { someOf } from "./someOf";

interface Props {
  /** The instance. */
  id: string;
  mod: Pick<InstanceMod, "file" | "name">;
  /** What else there is to say before it goes. */
  line?: string;
  /** Whether its game runs. The mod goes when that has ended. */
  isRunning: boolean;
  onClose: () => void;
  /** The names of the mods that are gone, or that go later. */
  onDone: (names: string[]) => void;
  /** Not all of them could go. */
  onFailed: () => void;
}

/** Asks before a mod goes, says which others need it, and offers to take away what only it needed. */
export function RemoveMod({ id, mod: { file, name }, line, isRunning, onClose, onDone, onFailed }: Props) {
  /** Nothing until it is known, and "unknown" when nobody says. */
  const [removal, setRemoval] = useState<ModRemoval | "unknown">();
  /** What the player says about the libraries, once they have. */
  const [chosen, setChosen] = useState<boolean>();
  const box = useRef<HTMLInputElement>(null);
  const unknownLine = useId();

  useEffect(() => {
    let active = true;
    void commands.modRemoval(id, file).then((answer) => {
      if (active) setRemoval(answer.status === "ok" ? answer.data : "unknown");
    });
    return () => {
      active = false;
    };
  }, [id, file]);

  const { libraries, unknown: others, neededBy } = removal && removal !== "unknown" ? removal : { libraries: [], unknown: [], neededBy: [] };
  const news = () => {
    if (!removal) return say("remove-mod.looking");
    if (removal === "unknown") return say("remove-mod.not-known");
    if (neededBy.length > 1) return say("remove-mod.needed-by-more", { names: someOf(neededBy) });
    return neededBy[0] && say("remove-mod.needed-by-one", { name: neededBy[0] });
  };
  const unknown = libraries.length > 0 ? others : [];
  const isOffered = libraries.length > 0;
  // A question begins at its first field, and this one comes a moment later. Whoever has moved on is left alone.
  useLayoutEffect(() => {
    const first = box.current?.form?.querySelector(".dialog-actions button");
    if (isOffered && first === document.activeElement) box.current?.focus();
  }, [isOffered]);
  const isWithLibraries = chosen ?? unknown.length === 0;
  const along = isWithLibraries ? libraries : [];
  const { problem, isBusy, run } = useOnce(
    async () => {
      const answer = await commands.changeMods(id, [file, ...along.map((one) => one.file)], "remove");
      if (answer.status === "error") onFailed();
      return answer;
    },
    () => onDone([name, ...along.map((one) => one.name)]),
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
      {line && <p>{line}</p>}
      <p>{say(isRunning ? "remove-mod.line-later" : "remove-mod.line")}</p>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status">{news()}</p>
      {isOffered && (
        <label className="dialog-check">
          <input ref={box} type="checkbox" aria-describedby={unknownLine} checked={isWithLibraries} onChange={(event) => setChosen(event.target.checked)}
            // It gets the keyboard a moment after Cancel had it, and Enter would remove the mod from there.
            onKeyDown={(event) => event.key === "Enter" && event.preventDefault()}
          />
          <span>{say("remove-mod.libraries", { names: someOf(libraries.map((one) => one.name)) })}</span>
        </label>
      )}
      {unknown.length > 0 && <p id={unknownLine}>{say("remove-mod.unknown", { names: someOf(unknown) })}</p>}
    </Dialog>
  );
}
