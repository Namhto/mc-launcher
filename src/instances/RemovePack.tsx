import { commands, type InstancePack, type PackKind } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useOnce } from "../parts/useOnce";
import { say } from "../text/say";

interface Props {
  /** The instance. */
  id: string;
  kind: PackKind;
  pack: Pick<InstancePack, "file" | "name">;
  /** Whether its game runs. The pack goes when that has ended. */
  isRunning: boolean;
  /** Whether it is the shader pack in use. No other one takes its place. */
  isInUse: boolean;
  onClose: () => void;
  onDone: () => void;
}

/** Asks before a pack goes. Unlike a mod, nothing else needs it. */
export function RemovePack({ id, kind, pack: { file, name }, isRunning, isInUse, onClose, onDone }: Props) {
  const { problem, isBusy, run } = useOnce(() => commands.changePack(id, kind, file, "remove"), onDone);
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
      {isInUse && <p>{say("instance-shaders.remove-in-use")}</p>}
    </Dialog>
  );
}
