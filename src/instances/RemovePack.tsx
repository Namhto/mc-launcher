import { commands, type InstancePack } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";

interface Props {
  /** The instance. */
  id: string;
  pack: Pick<InstancePack, "file" | "name">;
  /** Whether its game runs. The pack goes when that has ended. */
  isRunning: boolean;
  onClose: () => void;
  onDone: () => void;
}

/** Asks before a resource pack goes. Unlike a mod, nothing else needs it. */
export function RemovePack({ id, pack: { file, name }, isRunning, onClose, onDone }: Props) {
  const { problem, isBusy, run } = useOnce(() => commands.changePack(id, file, "remove"), onDone);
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
    </Dialog>
  );
}
