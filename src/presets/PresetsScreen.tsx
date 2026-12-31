import { type RefObject, useState } from "react";
import { commands, type PresetSeen, type UnusablePreset } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { Button, ButtonLink } from "../parts/Button";
import { BrokenEntry, EntryName } from "../parts/EntryRows";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { useGoneRow } from "../parts/useGoneRow";
import { openHere } from "../shell/openHere";
import { addressOfAddToPreset, addressOfApplyPreset, addressOfPreset, goToPreset } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { DeletePreset, NewPreset } from "./PresetDialogs";
import { PresetPicture } from "./PresetPicture";
import { UsedByCell } from "./UsedBy";
import { usePresets } from "./usePresets";
import { inRow, isFilled } from "./whatIsIn";
import { namesOf, type User, whoUses } from "./whoUses";

/** The presets of the player. Each opens on a screen of its own. */
export function PresetsScreen({ heading }: { heading: RefObject<HTMLHeadingElement | null> }) {
  const { presets, problem, look } = usePresets();
  const { instances, problem: noInstances } = useInstances();
  const [isAsked, setAsked] = useState(false);
  const { name, line, drawing } = ABOUT.presets;
  const { all, unusable } = presets ?? { all: [], unusable: [] };
  const isDeleted = useGoneRow(presets?.unusable, heading);

  const isEmpty = presets !== undefined && all.length + unusable.length === 0;
  const newPreset = (
    <Button primary={isEmpty} onClick={() => setAsked(true)}>
      {!isEmpty && (
        <Icon size={16} strokeWidth={2.5}>
          <path d="M12 5v14M5 12h14" />
        </Icon>
      )}
      {say("presets.new")}
    </Button>
  );
  return (
    <>
      <ScreenHead name={say(name)} line={line && say(line)} heading={heading}>
        {!isEmpty && newPreset}
      </ScreenHead>
      <Problem>{problem || noInstances}</Problem>
      {isEmpty ? (
        <div className="not-here-yet">
          <Icon size={26}>{drawing}</Icon>
          <p>{say("presets.none")}</p>
          {newPreset}
        </div>
      ) : (
        presets && (
          <ul className="entry-list" aria-label={say("presets.list")}>
            {all.map((preset) => (
              <One key={preset.id} preset={preset} users={instances && whoUses(preset.id, instances.all)} />
            ))}
            {unusable.map((preset) => (
              <Broken
                key={preset.id}
                preset={preset}
                usedBy={namesOf(whoUses(preset.id, instances?.all))}
                onGone={() => {
                  isDeleted(preset.id);
                  look();
                }}
              />
            ))}
          </ul>
        )
      )}
      {isAsked && <NewPreset onClose={() => setAsked(false)} onDone={goToPreset} />}
    </>
  );
}

/** One preset of the list: what is in it, the instances that it was applied to, and the way to one more. */
function One({ preset, users }: { preset: PresetSeen; users: User[] | undefined }) {
  const { id, name } = preset;
  const tooltip = users?.length ? `${name}\n${say("presets.used-by", { names: namesOf(users).join(", ") })}` : name;
  return (
    <li className="entry-row">
      <PresetPicture preset={preset} />
      <div className="entry-row-words">
        <EntryName name={name} href={addressOfPreset(id)} onClick={openHere} tooltip={tooltip} />
        <p>{inRow(preset)}</p>
      </div>
      <UsedByCell users={users} />
      {isFilled(preset) ? (
        <ButtonLink href={addressOfApplyPreset(id, "list")} aria-label={say("presets.apply-which", { name })} onClick={openHere}>
          {say("presets.apply")}
        </ButtonLink>
      ) : (
        <ButtonLink href={addressOfAddToPreset(id, "mods")} aria-label={say("presets.add-mods-to", { name })} onClick={openHere}>
          {say("mods.title")}
        </ButtonLink>
      )}
    </li>
  );
}

/** A file that cannot be used, and the two things that can be done about it. */
function Broken({ preset: { id, problem }, usedBy, onGone }: { preset: UnusablePreset; usedBy: string[]; onGone: () => void }) {
  const [isAsked, setAsked] = useState(false);
  /** Why its folder did not open. */
  const [refused, setRefused] = useState("");
  const openFolder = async () => {
    const answer = await commands.showPresetsFolder();
    setRefused(answer.status === "ok" ? "" : answer.error.message);
  };
  return (
    <li className="entry-row">
      <BrokenEntry id={id} problem={problem.message} refused={refused}>
        <Button aria-label={say("instances.open-folder-which", { name: id })} onClick={() => void openFolder()}>
          {say("instances.open-folder")}
        </Button>
        <Button danger aria-label={say("instances.delete-which", { name: id })} onClick={() => setAsked(true)}>
          {say("delete.menu")}
        </Button>
      </BrokenEntry>
      {isAsked && (
        <DeletePreset
          preset={{ id, name: id }}
          usedBy={usedBy}
          onClose={() => setAsked(false)}
          onDone={() => {
            // The folder may not be readable now, and then it stays.
            setAsked(false);
            onGone();
          }}
        />
      )}
    </li>
  );
}
