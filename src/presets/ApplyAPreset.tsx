import { ButtonLink } from "../parts/Button";
import { openHere } from "../shell/openHere";
import { addressOfApplyTo } from "../shell/route";
import { say } from "../text/say";
import { usePresets } from "./usePresets";

/** What stands in place of an empty list of mods while a preset is on its way. The head of the instance says how far it is. */
export const PresetComes = () => (
  <div className="not-here-yet">
    <p>{say("instance-mods.applying")}</p>
  </div>
);

/** The way from an instance without mods to the presets, as soon as there is one. */
export function ApplyAPreset({ instance }: { instance: string }) {
  const { presets } = usePresets();
  if (!presets?.all.length) return null;
  return (
    <ButtonLink href={addressOfApplyTo(instance)} onClick={openHere}>
      {say("apply.title.any")}
    </ButtonLink>
  );
}
