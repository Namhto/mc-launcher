import { useState } from "react";
import { say } from "../text/say";
import { Dialog } from "./Dialog";
import { useOnce } from "./useOnce";

interface Props {
  name: string;
  /** Gives it that name, and says why that was refused, or nothing. */
  rename: (name: string) => Promise<string>;
  onClose: () => void;
}

/** Asks for another name of an instance or a preset. */
export function RenameDialog({ name, rename, onClose }: Props) {
  const [typed, setTyped] = useState(name);
  const save = async () => {
    const message = await rename(typed.trim());
    return message ? { status: "error" as const, error: { message } } : { status: "ok" as const };
  };
  const { problem, run } = useOnce(save, onClose);
  return (
    <Dialog title={say("rename.title", { name })} action={say("rename.do")} problem={problem} onAction={() => void run()} onClose={onClose}>
      <label className="dialog-field">
        {say("instance.name")}
        <input type="text" value={typed} spellCheck={false} autoComplete="off" autoFocus onFocus={(event) => event.target.select()} onChange={(event) => setTyped(event.target.value)} />
      </label>
    </Dialog>
  );
}
