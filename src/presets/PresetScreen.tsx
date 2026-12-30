import { type RefObject, useState } from "react";
import type { PresetChange, PresetSeen } from "../core/bindings";
import { ButtonLink } from "../parts/Button";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Tab, Tabs } from "../parts/Tabs";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfApplyPreset, addressOfPreset, goInstead, goToPreset, type PresetPart, usePresetPart } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { DeletePreset, DuplicatePreset } from "./PresetDialogs";
import { hasJava } from "./PresetJava";
import { PresetMods } from "./PresetMods";
import "./presets.css";
import { PresetSettings } from "./PresetSettings";
import { useGames } from "./useGames";
import { usePresets } from "./usePresets";

interface Props {
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** One preset, on a screen like the one of an instance. The tabs for packs come with their stories (E11-9, E23-1). */
export function PresetScreen({ id, heading }: Props) {
  const { presets, problem, change, ask } = usePresets();
  const preset = presets?.all.find((one) => one.id === id);
  const broken = presets?.unusable.find((one) => one.id === id);
  // Without an answer from the core `problem` says why.
  const gone = !presets || preset ? "" : (broken?.problem.message ?? say("presets.gone"));
  /** The name goes along, because another preset may be on the screen by the time a change is refused. */
  const edit = (change: PresetChange) => ({ preset: id, name: preset?.name ?? id, change });
  const hasMods = preset !== undefined && preset.entries.length > 0;

  return (
    <>
      <ScreenHead
        name={preset?.name ?? id}
        line={preset?.description || undefined}
        from={{ name: say(ABOUT.presets.name), address: addressOf("presets") }}
        heading={heading}
      >
        {preset && (hasMods || hasJava(preset.java)) && (
          // Without mods the filled button is the one that adds them.
          <ButtonLink primary={hasMods} href={addressOfApplyPreset(id)} onClick={openHere}>
            {say("apply.to-an-instance")}
          </ButtonLink>
        )}
      </ScreenHead>
      <Problem toView>{problem || gone}</Problem>
      {preset && (
        <PresetParts
          preset={preset}
          onChange={(wanted) => change(edit(wanted))}
          // The screen says why it was refused, because the tab may be gone by then.
          onAsk={(wanted) => ask(edit(wanted), () => false)}
        />
      )}
    </>
  );
}

interface OfThePreset {
  preset: PresetSeen;
  /** Changes it, which is seen at once. */
  onChange: (change: PresetChange) => void;
  /** Changes it, and says why that was refused, or nothing. It is seen when it is saved. */
  onAsk: (change: PresetChange) => Promise<string>;
}

/** The tabs, and below them the one that is open. */
export function PresetParts({ preset, onChange, onAsk }: OfThePreset) {
  const { id, name, entries } = preset;
  const part = usePresetPart();
  // Here, so that the way from one tab to the other and back asks nobody again.
  const answer = useGames(preset);
  const { games } = answer;
  const [hasNumbers, setHasNumbers] = useState(false);
  /** Which question is open. */
  const [asked, setAsked] = useState<"duplicate" | "delete">();
  const onClose = () => setAsked(undefined);
  const linkTo = (to: PresetPart) => ({ href: addressOfPreset(id, to), isOpen: part === to, onClick: openHere });

  return (
    <>
      <Tabs label={say("presets.parts")}>
        <Tab {...linkTo("mods")} name={say("instance-mods.title")} count={entries.length} />
        <Tab {...linkTo("settings")} name={say("instance.settings")} />
        <MoreMenu
          tab
          groups={[
            part === "mods" && games && games.mods > 0 && games.games.length > 0
              ? [{ name: say("presets.games.numbers"), on: hasNumbers, onChange: setHasNumbers }]
              : [],
            [{ name: say("duplicate.menu"), onChoose: () => setAsked("duplicate") }],
          ]}
          danger={[{ name: say("delete.menu"), onChoose: () => setAsked("delete") }]}
        />
      </Tabs>
      {part === "settings" ? (
        <PresetSettings preset={preset} onChange={onChange} />
      ) : (
        <PresetMods preset={preset} answer={answer} hasNumbers={hasNumbers} onAsk={onAsk} />
      )}
      {asked === "duplicate" && <DuplicatePreset preset={{ id, name }} onClose={onClose} onDone={goToPreset} />}
      {/* Back does not lead to one that is gone. */}
      {asked === "delete" && <DeletePreset preset={preset} onClose={onClose} onDone={() => goInstead("presets")} />}
    </>
  );
}
