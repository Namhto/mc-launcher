import { useState } from "react";
import { commands, type Instance, type Loader } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { useFabric } from "../parts/useFabric";
import { say } from "../text/say";

interface Props {
  instance: Instance;
  onChange: (loader: Loader | null) => void;
}

/** Adds Fabric to an instance, or removes it. It is one button, so that the keyboard stays on it after either. */
export function FabricOption({ instance, onChange }: Props) {
  const { game, loader, mods } = instance;
  const { versions, asking, problem } = useFabric(game.version);
  const isNotFor = !loader && !versions && !asking && !problem;
  const [isAsked, setAsked] = useState(false);
  const [news, setNews] = useState("");
  const [refused, setRefused] = useState("");
  const [isBusy, setBusy] = useState(false);
  const { version } = game;

  // Fabric is asked again when there was no answer, and otherwise the core still knows it.
  const add = async () => {
    if (isBusy) return;
    setBusy(true);
    setNews("");
    setRefused("");
    const answer = await commands.fabricVersions(version);
    setBusy(false);
    if (answer.status === "error") return setRefused(answer.error.message);
    const { support } = answer.data;
    if (support.type !== "supported") return setRefused(say("new-instance.modded.not-for", { version }));
    onChange({ kind: "fabric", version: support.data.usual });
    setNews(say("fabric.added"));
  };
  const remove = () => {
    setAsked(false);
    setNews(say("fabric.removed"));
    onChange(null);
  };

  const press = () => {
    if (isNotFor) return;
    if (!loader) return void add();
    // Without mods nothing is lost.
    if (mods) setAsked(true);
    else remove();
  };
  const line = () => {
    if (loader) return say("fabric.remove.line");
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
      <p className={refused ? "option-news option-failed" : "option-news"} role="status">
        {refused || news}
      </p>
      {isAsked && <RemoveDialog instance={instance} onRemove={remove} onClose={() => setAsked(false)} />}
    </>
  );
}

interface OfTheQuestion {
  instance: Instance;
  onRemove: () => void;
  onClose: () => void;
}

/** Asks before the mods of an instance stop to work. */
function RemoveDialog({ instance: { name, mods, worlds }, onRemove, onClose }: OfTheQuestion) {
  return (
    <Dialog
      title={say("fabric.remove.title", { name })}
      action={say("fabric.remove")}
      danger
      problem=""
      onAction={onRemove}
      onClose={onClose}
    >
      <p>{say("fabric.remove.mods", { count: mods })}</p>
      {worlds > 0 && <p>{say("fabric.remove.worlds")}</p>}
    </Dialog>
  );
}
