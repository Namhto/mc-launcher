import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands, type PresetSeen, type UnusablePreset } from "../core/bindings";
import { useInstances } from "../instances/useInstances";
import { Button } from "../parts/Button";
import { Icon } from "../parts/Icon";
import { Problem } from "../parts/Problem";
import { goToPreset, nameThePreset, useShownId } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { say } from "../text/say";
import { DeletePreset, DuplicatePreset, NewPreset } from "./PresetDialogs";
import { PresetPart } from "./PresetPart";
import "./presets.css";
import { usePresets } from "./usePresets";

/** What the player is asked. */
type Asked = { about: "new" } | { about: "copy" | "delete"; preset: { id: string; name: string } };

/** The presets of the player, and beside them the one that is chosen. */
export function PresetsScreen({ heading }: { heading: RefObject<HTMLHeadingElement | null> }) {
  const { presets, problem, change, ask, look } = usePresets();
  const { instances } = useInstances();
  const wanted = useShownId();
  const [asked, setAsked] = useState<Asked>();
  const { name, line, drawing } = ABOUT.presets;
  const all = presets?.all ?? [];
  const unusable = presets?.unusable ?? [];
  const ids = [...all, ...unusable].map(({ id }) => id);
  const shown = ids.includes(wanted) ? wanted : ids[0];
  const preset = all.find(({ id }) => id === shown);
  const broken = unusable.find(({ id }) => id === shown);

  const list = useRef<HTMLDivElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    // After one that was longer than the window, the next one is seen from its beginning.
    if (shown && title.current && title.current.getBoundingClientRect().top < 0) document.documentElement.scrollTop = 0;
  }, [shown]);
  // Another name can move it in the list. The window stays where it is then, because the player may be typing further down.
  const place = shown ? ids.indexOf(shown) : -1;
  useLayoutEffect(() => {
    const entry = list.current?.children[place] as HTMLElement | undefined;
    if (entry) scrollInside(list.current!, entry);
  }, [shown, place]);

  /** The preset that was just made or deleted. The keyboard goes on from the new one, or from the one that is shown then. */
  const moves = useRef<{ made?: string; deleted?: string }>({});
  useLayoutEffect(() => {
    const { made, deleted } = moves.current;
    if (made && shown === made) title.current?.focus();
    else if (!deleted || !presets || ids.includes(deleted)) return;
    else (list.current?.querySelector<HTMLElement>("[aria-pressed=true]") ?? heading.current)?.focus();
    moves.current = {};
  });
  // The address says which one is shown. Else a new name, or another file, would put another one in its place.
  useEffect(() => {
    if (shown && shown !== wanted && moves.current.made !== wanted) nameThePreset(shown, wanted);
  }, [shown, wanted]);

  const isMade = (id: string) => {
    setAsked(undefined);
    moves.current = { made: id };
    goToPreset(id);
    look();
  };
  const isDeleted = (id: string) => {
    setAsked(undefined);
    moves.current = { deleted: id };
    // The one after it is shown, or the one before it.
    const at = ids.indexOf(id);
    const next = ids[at + 1] ?? ids[at - 1];
    if (next) goToPreset(next);
    look();
  };

  const isEmpty = presets !== undefined && ids.length === 0;
  const newPreset = (
    <Button primary={isEmpty} onClick={() => setAsked({ about: "new" })}>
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
      {/* What is said about a preset stands beside the list. A press on another one would miss it if the list moved. */}
      {ids.length === 0 && <Problem>{problem}</Problem>}
      {isEmpty && (
        <div className="not-here-yet">
          <Icon size={26}>{drawing}</Icon>
          <p>{say("presets.none")}</p>
          {newPreset}
        </div>
      )}
      {ids.length > 0 && (
        <div className="presets">
          <div ref={list} role="group" aria-label={say("presets.list")} className="rows presets-list">
            {all.map((one) => (
              <Choice key={one.id} id={one.id} name={one.name} line={whatIsIn(one)} isShown={one.id === shown} />
            ))}
            {unusable.map(({ id }) => (
              <Choice key={id} id={id} name={id} line={say("presets.unusable")} isBroken isShown={id === shown} />
            ))}
          </div>
          <div className="presets-shown">
            <Problem toView>{problem}</Problem>
            {preset && (
              <PresetPart
                key={preset.id}
                preset={preset}
                usedBy={(instances?.all ?? []).filter(({ presets }) => presets.includes(preset.id)).map(({ name }) => name)}
                title={title}
                onChange={(wanted) => change({ preset: preset.id, name: preset.name, change: wanted })}
                // The screen says why it was refused, because the part may be gone by then.
                onAsk={(wanted) => ask({ preset: preset.id, name: preset.name, change: wanted }, () => false)}
                onDuplicate={() => setAsked({ about: "copy", preset })}
                onDelete={() => setAsked({ about: "delete", preset })}
              />
            )}
            {broken && <Broken key={broken.id} preset={broken} onDelete={() => setAsked({ about: "delete", preset: { id: broken.id, name: broken.id } })} />}
          </div>
        </div>
      )}
      {asked?.about === "new" && <NewPreset onClose={() => setAsked(undefined)} onDone={isMade} />}
      {asked?.about === "copy" && <DuplicatePreset preset={asked.preset} onClose={() => setAsked(undefined)} onDone={isMade} />}
      {asked?.about === "delete" && (
        <DeletePreset preset={asked.preset} onClose={() => setAsked(undefined)} onDone={() => isDeleted(asked.preset.id)} />
      )}
    </>
  );
}

/** Scrolls a list so far that all of an entry can be seen in it, and nothing around the list. */
function scrollInside(list: HTMLElement, entry: HTMLElement) {
  const [room, place] = [list.getBoundingClientRect(), entry.getBoundingClientRect()];
  if (place.top < room.top) list.scrollTop -= room.top - place.top;
  else if (place.bottom > room.bottom) list.scrollTop += place.bottom - room.bottom;
}

/** How many of each it has. */
function whatIsIn({ entries }: PresetSeen): string {
  const packs = entries.filter(({ kind }) => kind === "datapack").length;
  const mods = entries.length - packs;
  const counted = [...(mods ? [say("presets.mods", { count: mods })] : []), ...(packs ? [say("presets.packs", { count: packs })] : [])];
  return counted.join(", ") || say("presets.no-entries");
}

interface OfAChoice {
  id: string;
  name: string;
  line: string;
  isShown: boolean;
  isBroken?: boolean;
}

/** One preset of the list. */
const Choice = ({ id, name, line, isShown, isBroken = false }: OfAChoice) => (
  <button type="button" className="presets-choice" aria-pressed={isShown} onClick={() => goToPreset(id)}>
    <span className="row-name-short" title={name}>
      {name}
    </span>{" "}
    <span className={isBroken ? "presets-line presets-broken" : "presets-line"}>{line}</span>
  </button>
);

/** A file that cannot be used, and the two things that can be done about it. */
function Broken({ preset: { id, problem }, onDelete }: { preset: UnusablePreset; onDelete: () => void }) {
  const [notShown, setNotShown] = useState("");
  const openFolder = async () => {
    const answer = await commands.showPresetsFolder();
    setNotShown(answer.status === "ok" ? "" : answer.error.message);
  };
  return (
    <section className="preset" aria-label={id}>
      <h2 className="preset-name" title={id}>
        {id}
      </h2>
      <Problem>{problem.message}</Problem>
      <div className="preset-actions">
        <Button onClick={() => void openFolder()}>{say("instances.open-folder")}</Button>
        <Button danger onClick={onDelete}>
          {say("delete.do")}
        </Button>
      </div>
      <Problem>{notShown}</Problem>
    </section>
  );
}
