import { type RefObject, useState } from "react";
import { ModBrowser } from "../browse/ModBrowser";
import { commands } from "../core/bindings";
import { InstallButton } from "../parts/InstallButton";
import { Problem } from "../parts/Problem";
import { addressOfPreset } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { say } from "../text/say";
import { afterChanges, usePresets } from "./usePresets";

interface Props {
  /** The preset that gets the mods. */
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** The mods of Modrinth for every version of the game, to be put into a preset. */
export function AddToPreset({ id, heading }: Props) {
  const { presets, problem, refused: notChanged, look } = usePresets();
  const preset = presets?.all.find((one) => one.id === id);
  /** What went wrong with a mod, by its project. */
  const [refused, setRefused] = useState<Record<string, string>>({});
  /** Those that the player has added here. */
  const [added, setAdded] = useState<string[]>([]);

  const add = async (project: string) => {
    setRefused((all) => ({ ...all, [project]: "" }));
    const answer = await afterChanges(() => commands.addToPreset(id, project));
    if (answer.status === "ok") setAdded((all) => [...all, project]);
    else setRefused((all) => ({ ...all, [project]: answer.error.message }));
    look();
  };
  // Without an answer from the core `problem` says why.
  const gone = !presets ? problem : preset ? "" : say("presets.gone");
  const mods = preset?.entries.filter(({ kind }) => kind === "mod").map(({ project }) => project);
  const there = mods ?? (gone ? [] : undefined);

  return (
    <>
      <ScreenHead
        name={say("mods.title")}
        line={say("presets.add.line")}
        from={{ name: preset?.name ?? say("screen.presets"), address: addressOfPreset(id, "mods") }}
        heading={heading}
      />
      {/* A text on the screen before, which was saved while the player left it. */}
      <Problem>{presets && notChanged}</Problem>
      <ModBrowser
        instance={null}
        gone={gone}
        there={there}
        standing={({ id: project, name }) => ({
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
        })}
        note={say("presets.add.note")}
      />
    </>
  );
}
