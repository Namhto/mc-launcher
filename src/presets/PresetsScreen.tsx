import { type RefObject, useState } from "react";
import { commands, type PresetSeen, type UnusablePreset } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { Button } from "../parts/Button";
import { BrokenEntry, EntryName } from "../parts/EntryRows";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { someOf } from "../parts/someOf";
import { useGoneRow } from "../parts/useGoneRow";
import { openHere } from "../shell/openHere";
import { addressOfPreset, goToPreset } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { DeletePreset, NewPreset } from "./PresetDialogs";
import "./presets.css";
import { usePresets } from "./usePresets";
import { kindsIn } from "./whatIsIn";
import { whoUses } from "./whoUses";

/** The presets of the player. Each opens on a screen of its own. */
export function PresetsScreen({ heading }: { heading: RefObject<HTMLHeadingElement | null> }) {
  const { presets, problem, look } = usePresets();
  const { instances } = useInstances();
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
      <Problem>{problem}</Problem>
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
              <One key={preset.id} preset={preset} usedBy={whoUses(preset.id, instances?.all)} />
            ))}
            {unusable.map((preset) => (
              <Broken
                key={preset.id}
                preset={preset}
                usedBy={whoUses(preset.id, instances?.all)}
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

/** One preset of the list, and the names of the instances that it was applied to. */
function One({ preset, usedBy }: { preset: PresetSeen; usedBy: string[] }) {
  const { id, name } = preset;
  const used = (names: string) => say("presets.used-by", { names });
  const users = usedBy.length > 0 && used(someOf(usedBy));
  return (
    <li className="entry-row">
      <div className="entry-row-words">
        <EntryName name={name} href={addressOfPreset(id)} onClick={openHere} tooltip={usedBy.length > 0 ? `${name}\n${used(usedBy.join(", "))}` : name} />
        <p>
          {kindsIn(preset).join(" · ")}
          {users && <span className="entry-row-below"> · {users}</span>}
        </p>
      </div>
      {/* The same words once more, and a style shows one of the two. */}
      {users && <div className="entry-row-state">{users}</div>}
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
