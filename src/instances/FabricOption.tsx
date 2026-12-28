import { useState } from "react";
import { commands, type Instance, type Loader } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useFabric } from "../parts/useFabric";
import { say } from "../text/say";

interface Props {
  instance: Instance;
  /** Saves the loader, and says why it was refused, or nothing. */
  ask: (loader: Loader | null) => Promise<string>;
}

/** Adds Fabric to an instance, or removes it. It is one button, so that the keyboard stays on it after either. */
export function FabricOption({ instance, ask }: Props) {
  const { game, loader, mods } = instance;
  const { versions, asking, problem } = useFabric(game.version);
  const isNotFor = !loader && !versions && !asking && !problem;
  const [isAsked, setAsked] = useState(false);
  const [news, setNews] = useState("");
  const [refused, setRefused] = useState("");
  const [isBusy, setBusy] = useState(false);
  const { version } = game;

  /** Does one of the two, and says that it is done only when it was saved. */
  const run = async (work: () => Promise<string>, done: string) => {
    if (isBusy) return;
    setBusy(true);
    setNews("");
    setRefused("");
    const why = await work().finally(() => setBusy(false));
    if (why) return setRefused(why);
    setAsked(false);
    setNews(done);
  };
  const add = () =>
    run(async () => {
      // Fabric is asked again when there was no answer, and otherwise the core still knows it.
      const answer = await commands.fabricVersions(version);
      if (answer.status === "error") return answer.error.message;
      const { support, problem } = answer.data;
      if (support.type === "supported") return ask({ kind: "fabric", version: support.data.usual });
      // What Fabric said some time ago is no reason to give up.
      return problem?.message ?? say("new-instance.modded.not-for", { version });
    }, say("fabric.added"));
  const remove = () => run(() => ask(null), say("fabric.removed"));
  const leave = () => {
    setAsked(false);
    setRefused("");
  };

  const press = () => {
    if (isNotFor) return;
    if (!loader) return void add();
    // Without mods nothing is lost.
    if (mods) setAsked(true);
    else void remove();
  };
  const line = () => {
    if (loader) return say(mods ? "fabric.remove.line.mods" : "fabric.remove.line");
    if (isNotFor) return say("new-instance.modded.not-for", { version });
    if (isBusy) return say("new-instance.modded.asking", { version });
    return mods ? say("fabric.add.mods", { count: mods }) : say("fabric.add.line");
  };
  return (
    <>
      <button type="button" className="option" aria-disabled={isNotFor} onClick={press}>
        <span className="option-name">{say(loader ? "fabric.remove" : "fabric.add")}</span>
        <span>{line()}</span>
      </button>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p className={refused && !isAsked ? "option-news option-failed" : "option-news"} role="status">
        {isAsked ? "" : refused || news}
      </p>
      {isAsked && (
        <RemoveDialog
          instance={instance}
          problem={refused}
          isBusy={isBusy}
          onRemove={() => void remove()}
          onClose={leave}
        />
      )}
    </>
  );
}

interface OfTheQuestion {
  instance: Instance;
  /** Why it was not saved. */
  problem: string;
  isBusy: boolean;
  onRemove: () => void;
  onClose: () => void;
}

/** Asks before the mods of an instance stop to work. */
function RemoveDialog({ instance, problem, isBusy, onRemove, onClose }: OfTheQuestion) {
  const { name, mods, worlds } = instance;
  return (
    <Dialog
      title={say("fabric.remove.title", { name })}
      action={say("fabric.remove")}
      danger
      problem={problem}
      busy={isBusy ? say("fabric.removing") : ""}
      onAction={onRemove}
      onClose={onClose}
    >
      <p>{say("fabric.remove.mods", { count: mods })}</p>
      {worlds > 0 && <p>{say("fabric.remove.worlds")}</p>}
    </Dialog>
  );
}
