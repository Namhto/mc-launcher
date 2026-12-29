import { type RefObject, useState } from "react";
import { ModBrowser } from "../browse/ModBrowser";
import { commands } from "../core/bindings";
import { InstallButton } from "../parts/InstallButton";
import { addressOfPreset } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { say } from "../text/say";
import { savePreset, usePresets } from "./usePresets";

interface Props {
  /** The preset that gets the mods. */
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** The mods of Modrinth for every version of the game, to be put into a preset. */
export function AddToPreset({ id, heading }: Props) {
  const { presets, problem, look } = usePresets();
  const preset = presets?.all.find((one) => one.id === id);
  /** What went wrong with a mod, by its project. */
  const [refused, setRefused] = useState<Record<string, string>>({});
  /** Those that the player has added here. */
  const [added, setAdded] = useState<string[]>([]);

  const add = async (project: string) => {
    setRefused((all) => ({ ...all, [project]: "" }));
    const answer = await savePreset(() => commands.addToPreset(id, project));
    if (answer.status === "ok") setAdded((all) => [...all, project]);
    else setRefused((all) => ({ ...all, [project]: answer.error.message }));
    await look();
  };
  const isThere = (project: string) => preset?.entries.some((one) => one.kind === "mod" && one.project === project) ?? false;

  return (
    <>
      <ScreenHead
        name={say("mods.title")}
        line={say("presets.add.line")}
        from={{ name: preset?.name ?? say("screen.presets"), address: addressOfPreset(id) }}
        heading={heading}
      />
      <ModBrowser
        instance={null}
        gone={problem || (presets && !preset ? say("presets.gone") : "")}
        standing={({ id: project, name }) => ({
          problem: refused[project] ?? "",
          along: [],
          button: (
            <InstallButton
              name={name}
              install={{ state: !isThere(project) ? "none" : added.includes(project) ? "done" : "there", problem: "" }}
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
