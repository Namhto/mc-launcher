import { type RefObject, useState } from "react";
import type { PresetChange, PresetSeen } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { ButtonLink } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { RenameDialog } from "../parts/RenameDialog";
import { Tab, Tabs } from "../parts/Tabs";
import { openHere } from "../shell/openHere";
import { addressOf, addressOfApplyPreset, addressOfNewWith, addressOfPreset, goInstead, goToPreset, type PresetPart, usePresetPart } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { DeletePreset, DuplicatePreset } from "./PresetDialogs";
import { PresetEntries } from "./PresetEntries";
import "./presets.css";
import { PresetSettings } from "./PresetSettings";
import { ABOUT_SHELF, entriesOn, SHELVES } from "./shelves";
import { useGames } from "./useGames";
import { usePresets } from "./usePresets";
import { UsedByLine } from "./UsedBy";
import { isFilled, partFor } from "./whatIsIn";
import { namesOf, type User, whoUses } from "./whoUses";

interface Props {
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** One preset, on a screen like the one of an instance. The tab for data packs comes with E23-1. */
export function PresetScreen({ id, heading }: Props) {
  const { presets, problem, change, ask } = usePresets();
  const { instances, problem: noInstances, lookAgain } = useInstances();
  const users = instances && whoUses(id, instances.all);
  const preset = presets?.all.find((one) => one.id === id);
  const broken = presets?.unusable.find((one) => one.id === id);
  // Without an answer from the core `problem` says why.
  const gone = !presets || preset ? "" : (broken?.problem.message ?? say("presets.gone"));
  /** The name goes along, because another preset may be on the screen by the time a change is refused. */
  const edit = (change: PresetChange) => ({ preset: id, name: preset?.name ?? id, change });
  const named = usePresetPart();
  /** Where it opens when the address names no part. It stays there when the last entry goes. */
  const [suits, setSuits] = useState<PresetPart>();
  // One with packs or Java settings alone has nothing to show among its mods.
  if (preset && !suits) setSuits(isFilled(preset) ? partFor(preset) : "mods");
  const part = named ?? suits ?? "mods";
  /** There the filled button is the one that adds something. */
  const isEmptyShelf = preset !== undefined && part !== "settings" && entriesOn(part, preset).length === 0;
  /** Which question is open. */
  const [asked, setAsked] = useState<"rename" | "duplicate" | "delete">();

  return (
    <>
      <ScreenHead
        name={preset?.name ?? id}
        from={{ name: say(ABOUT.presets.name), address: addressOf("presets") }}
        heading={heading}
        // Its place is there from the start. An instance can use one whose file is damaged, and none that is gone.
        below={<UsedByLine users={gone && !broken ? undefined : users} />}
      >
        {preset && isFilled(preset) && (
          <>
            <ButtonLink href={addressOfNewWith(id)} onClick={openHere}>
              <Icon size={16} strokeWidth={2.5}>
                <path d="M12 5v14M5 12h14" />
              </Icon>
              {say("new-instance.title")}
            </ButtonLink>
            <ButtonLink primary={!isEmptyShelf} href={addressOfApplyPreset(id)} onClick={openHere}>
              {say("apply.to-an-instance")}
            </ButtonLink>
          </>
        )}
        {preset && (
          <MoreMenu
            groups={[
              [
                { name: say("rename.menu"), onChoose: () => setAsked("rename") },
                { name: say("duplicate.menu"), onChoose: () => setAsked("duplicate") },
              ],
            ]}
            danger={[{ name: say("delete.menu"), onChoose: () => setAsked("delete") }]}
          />
        )}
      </ScreenHead>
      {!preset && <Problem>{problem || gone || noInstances}</Problem>}
      {preset && asked === "rename" && (
        <RenameDialog name={preset.name} rename={(data) => ask(edit({ type: "name", data }), () => true)} onClose={() => setAsked(undefined)} />
      )}
      {preset && (
        <PresetParts
          preset={preset}
          users={users ?? []}
          part={part}
          asked={asked}
          onClose={() => setAsked(undefined)}
          problem={problem}
          noInstances={noInstances}
          hasTable={part !== "settings" && !isEmptyShelf}
          onAgain={lookAgain}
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
  /** The instances that it was applied to. */
  users: User[];
  /** The question that is open, and its end. */
  asked: "rename" | "duplicate" | "delete" | undefined;
  onClose: () => void;
  /** The tab that is open. */
  part: PresetPart;
  /** What was refused, or why the presets cannot be read now. */
  problem: string;
  /** Why the instances cannot be read, and what asks for them again. The table of a tab asks for them too. */
  noInstances: string;
  hasTable: boolean;
  onAgain: () => void;
  /** Changes it, which is seen at once. */
  onChange: (change: PresetChange) => void;
  /** Changes it, and says why that was refused, or nothing. It is seen when it is saved. */
  onAsk: (change: PresetChange) => Promise<string>;
}

/** The tabs, and below them the one that is open. */
export function PresetParts({ preset, users, part, asked, onClose, problem, noInstances, hasTable, onAgain, onChange, onAsk }: OfThePreset) {
  const { id, name } = preset;
  // Here, so that the way from one tab to the other and back asks nobody again.
  const games = useGames(preset);
  const answer = {
    ...games,
    onAgain: () => {
      games.onAgain();
      onAgain();
    },
  };
  /** The table says it then, with a button to try again, or is about to. */
  const isSaidBelow = hasTable && (games.failed !== "" || games.isAsking);
  const [hasNumbers, setHasNumbers] = useState(false);
  const linkTo = (to: PresetPart) => ({ href: addressOfPreset(id, to), isOpen: part === to, onClick: openHere });

  return (
    <>
      <Tabs label={say("presets.parts")}>
        {SHELVES.map((shelf) => (
          <Tab key={shelf} {...linkTo(shelf)} name={ABOUT_SHELF[shelf].title()} count={entriesOn(shelf, preset).length} />
        ))}
        <Tab {...linkTo("settings")} name={say("instance.settings")} />
      </Tabs>
      {/* Below the tabs: a press on one of them ends the typing, and would miss it if the tabs moved. */}
      <Problem toView>{problem || (isSaidBelow ? "" : noInstances)}</Problem>
      {part === "settings" ? (
        <PresetSettings preset={preset} onChange={onChange} />
      ) : (
        <PresetEntries key={part} preset={preset} shelf={part} answer={answer} hasNumbers={hasNumbers} onNumbers={setHasNumbers} onAsk={onAsk} onChange={onChange} />
      )}
      {asked === "duplicate" && <DuplicatePreset preset={{ id, name }} onClose={onClose} onDone={goToPreset} />}
      {/* The list takes the place of this screen, which has nothing to show any more. */}
      {asked === "delete" && <DeletePreset preset={preset} usedBy={namesOf(users)} onClose={onClose} onDone={() => goInstead("presets")} />}
    </>
  );
}
