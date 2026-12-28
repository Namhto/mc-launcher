import type { InstanceMod } from "../core/bindings";
import { Detail } from "../parts/Detail";
import { Dialog } from "../parts/Dialog";
import { Row, Rows } from "../parts/Rows";
import { say } from "../text/say";
import { type Known, sourceOf, versionOf, whyOf } from "./ModRow";

interface Props {
  mod: InstanceMod;
  known: Known;
  onClose: () => void;
}

/** All that is known about one mod of an instance. */
export function ModDetails({ mod, known, onClose }: Props) {
  const { name, project, description, shownFile, says } = mod;
  const why = whyOf(mod, known);
  return (
    <Dialog title={name} cancel={say("dialog.close")} problem="" onClose={onClose}>
      {description && <p>{description}</p>}
      <Rows>
        <Detail name={say("mod-details.version")} value={versionOf(mod, known)} />
        <Detail name={say("mod-details.file")} value={shownFile} />
        <Row name={say("mod-details.source")} line={project && known === "no" ? say("instance-mods.unknown", { name }) : sourceOf(mod, known)} />
        {why && (
          <Row name={say("mod-details.why")} line={why.type === "needed" ? say("mod-details.needed", { name: why.data }) : say("mod-details.player")} />
        )}
        <Detail name={say("mod-details.id")} value={says.id} />
      </Rows>
    </Dialog>
  );
}
