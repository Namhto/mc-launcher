import { ButtonLink } from "../parts/Button";
import { openHere } from "../shell/openHere";
import { addressOfApplyTo } from "../shell/route";
import { say } from "../text/say";
import { usePresets } from "./usePresets";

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
