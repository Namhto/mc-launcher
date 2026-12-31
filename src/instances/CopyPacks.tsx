import { useEffect, useId, useState } from "react";
import { commands, type Instance, type InstancePack, type PackKind } from "../core/bindings";
import { Dialog } from "../parts/Dialog";
import { Dropdown } from "../parts/Dropdown";
import { say } from "../text/say";
import "./copyPacks.css";
import { inAnother, PACKS } from "./packKinds";

interface Props {
  /** The instance that gets the packs, and the version of its game. */
  id: string;
  kind: PackKind;
  version: string;
  /** The projects of the packs that it has. */
  there: string[];
  onClose: () => void;
  /** The player has picked files of an instance. */
  onCopy: (from: string, files: string[]) => void;
}

const countOf = (instance: Instance, kind: PackKind) => (kind === "resource" ? instance.resourcePacks : instance.shaderPacks);

/** Asks which packs of which other instance are copied into this one. */
export function CopyPacks({ id, kind, version, there, onClose, onCopy }: Props) {
  const about = PACKS[kind];
  /** The other instances that have some, the one played last first. */
  const [others, setOthers] = useState<Instance[]>();
  const [chosen, setChosen] = useState<string>();
  /** The packs of the chosen one, once they are known, and which of them are ticked. */
  const [found, setFound] = useState<{ from: string; packs: InstancePack[] }>();
  const [ticked, setTicked] = useState<string[]>([]);
  const [problem, setProblem] = useState("");
  const [isMissed, setMissed] = useState(false);
  const label = useId();
  const from = chosen ?? others?.[0]?.id;

  useEffect(() => {
    let active = true;
    void commands.instances().then((answer) => {
      if (!active) return;
      if (answer.status === "error") return setProblem(answer.error.message);
      setOthers(answer.data.all.filter((one) => one.id !== id && countOf(one, kind) > 0));
    });
    return () => {
      active = false;
    };
  }, [id, kind]);

  useEffect(() => {
    if (!from) return;
    let active = true;
    void commands.packsOfAnother(id, kind, from).then((answer) => {
      if (!active) return;
      setProblem(answer.status === "ok" ? "" : answer.error.message);
      setFound({ from, packs: answer.status === "ok" ? answer.data : [] });
      setTicked([]);
    });
    return () => {
      active = false;
    };
  }, [id, kind, from]);

  const packs = found?.from === from ? found?.packs : undefined;
  const whyNot = ({ project, fault }: InstancePack) => {
    if (project && there.includes(project)) return say("copy-packs.there");
    if (fault === "noZip") return say("copy-packs.folder");
    // The game may read it all the same.
    return fault && !(fault === "unclear" && about.hasFormats) ? about.faults[fault]() : "";
  };
  const hasNone = others?.length === 0;
  const copy = () => {
    if (ticked.length === 0) return setMissed(true);
    // In the order of the list, because the first shader pack is the one in use.
    if (from && packs) onCopy(from, packs.map(({ file }) => file).filter((file) => ticked.includes(file)));
  };

  return (
    <Dialog
      title={about.copyTitle()}
      action={hasNone ? undefined : say("copy-packs.do")}
      cancel={hasNone ? say("dialog.close") : undefined}
      problem={problem || (isMissed && ticked.length === 0 ? say("copy-packs.tick") : "")}
      onAction={hasNone ? undefined : copy}
      onClose={onClose}
    >
      {hasNone && <p>{about.copyNone()}</p>}
      {others && from && (
        <div className="dialog-field copy-packs-from">
          <span id={label}>{say("copy-packs.from")}</span>
          <Dropdown
            labelledBy={label}
            options={new Map(others.map((one) => [one.id, one.name]))}
            lines={Object.fromEntries(others.map((one) => [one.id, say("copy-packs.has", { version: one.game.version, count: countOf(one, kind) })]))}
            value={from}
            onChange={(value) => {
              setChosen(value);
              setMissed(false);
            }}
          />
        </div>
      )}
      {packs && packs.length > 0 && (
        <ul className="copy-packs" aria-label={about.title()}>
          {packs.map((pack) => {
            const { file, name, fault, otherVersion, description } = pack;
            const why = whyNot(pack);
            const line = why || (fault ? about.faults[fault]() : otherVersion ? inAnother(kind, otherVersion, version) : description);
            return (
              <li key={file}>
                <label className="dialog-check">
                  <input
                    type="checkbox"
                    checked={ticked.includes(file)}
                    disabled={why !== ""}
                    onChange={({ target }) => setTicked((before) => (target.checked ? [...before, file] : before.filter((one) => one !== file)))}
                  />
                  <span>
                    <span className="copy-packs-name">{name}</span> {line && <span className="copy-packs-line">{line}</span>}
                  </span>
                </label>
              </li>
            );
          })}
        </ul>
      )}
      {!hasNone && <p>{say("copy-packs.line")}</p>}
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status">{!problem && (!others || (from && !packs)) ? say("copy-packs.looking") : ""}</p>
    </Dialog>
  );
}
