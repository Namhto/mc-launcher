import { type RefObject, useState } from "react";
import { PacksForAPreset } from "../browse/AddPacks";
import { ModBrowser } from "../browse/ModBrowser";
import { commands, type ContentKind } from "../core/bindings";
import { InstallButton } from "../parts/InstallButton";
import { Problem } from "../parts/Problem";
import { addressOfPreset, type PresetShelf } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { say } from "../text/say";
import { afterChanges, usePresets } from "./usePresets";

interface Props {
  /** The preset that gets them, and the part of it: mods or the packs of one kind. */
  id: string;
  shelf: PresetShelf;
  heading: RefObject<HTMLHeadingElement | null>;
}

const ABOUT: Record<PresetShelf, { kind: ContentKind; title: () => string; line: () => string; note: () => string }> = {
  mods: { kind: "mod", title: () => say("mods.title"), line: () => say("presets.add.line"), note: () => say("presets.add.note") },
  "resource-packs": { kind: "resourcepack", title: () => say("find-packs.title"), line: () => say("presets.add-packs.line"), note: () => say("presets.add-packs.note") },
  "shader-packs": { kind: "shaderpack", title: () => say("find-shaders.title"), line: () => say("presets.add-packs.line"), note: () => say("presets.add-shaders.note") },
};

/** The mods or packs of Modrinth for every version of the game, to be put into a preset. */
export function AddToPreset({ id, shelf, heading }: Props) {
  const { presets, problem, refused: notChanged, look } = usePresets();
  const preset = presets?.all.find((one) => one.id === id);
  const { kind, title, line, note } = ABOUT[shelf];
  /** What went wrong with one, by its project. */
  const [refused, setRefused] = useState<Record<string, string>>({});
  /** Those that the player has added here. */
  const [added, setAdded] = useState<string[]>([]);

  const add = async (project: string) => {
    setRefused((all) => ({ ...all, [project]: "" }));
    const answer = await afterChanges(() => commands.addToPreset(id, project, kind));
    if (answer.status === "ok") setAdded((all) => [...all, project]);
    else setRefused((all) => ({ ...all, [project]: answer.error.message }));
    look();
  };
  // Without an answer from the core `problem` says why.
  const gone = !presets ? problem : preset ? "" : say("presets.gone");
  const inside = preset?.entries.filter((entry) => entry.kind === kind).map(({ project }) => project);
  const there = inside ?? (gone ? [] : undefined);
  const shared = {
    gone,
    there,
    standing: ({ id: project, name }: { id: string; name: string }) => ({
      // What is above the list says it for all of them.
      problem: gone ? "" : (refused[project] ?? ""),
      along: [],
      button: (
        <InstallButton
          name={name}
          install={{ state: !there?.includes(project) ? "none" : added.includes(project) ? "done" : "there", problem: "" }}
          // Until it is known what the preset has, and when it is gone.
          isOff={!preset}
          isForPreset
          onInstall={() => void add(project)}
        />
      ),
    }),
    note: note(),
  };

  return (
    <>
      <ScreenHead name={title()} line={line()} from={{ name: preset?.name ?? say("screen.presets"), address: addressOfPreset(id, shelf) }} heading={heading} />
      {/* A text on the screen before, which was saved while the player left it. */}
      <Problem>{presets && notChanged}</Problem>
      {shelf === "mods" ? <ModBrowser instance={null} {...shared} /> : <PacksForAPreset kind={shelf === "shader-packs" ? "shader" : "resource"} {...shared} />}
    </>
  );
}
