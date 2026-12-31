import type { RefObject } from "react";
import { commands, type FoundPack, type PackCategory } from "../core/bindings";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { Button } from "../parts/Button";
import { Ticks } from "../parts/FilterCard";
import { InstallButton } from "../parts/InstallButton";
import { useInstalls } from "../parts/useInstalls";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { size } from "../tasks/format";
import { say, type TextKey } from "../text/say";
import { Browser, type Shelf } from "./Browser";

interface Props {
  /** The instance that gets the packs. */
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

const NAMES: Record<PackCategory, TextKey> = {
  "vanilla-like": "pack-category.vanilla-like",
  realistic: "pack-category.realistic",
  simplistic: "pack-category.simplistic",
  themed: "pack-category.themed",
  "8x-": "pack-category.8x",
  "16x": "pack-category.16x",
  "32x": "pack-category.32x",
  "48x": "pack-category.48x",
  "64x": "pack-category.64x",
  "128x": "pack-category.128x",
  "256x": "pack-category.256x",
  "512x+": "pack-category.512x",
};

type Style = Extract<PackCategory, "vanilla-like" | "realistic" | "simplistic" | "themed">;
const STYLES: Style[] = ["vanilla-like", "realistic", "simplistic", "themed"];

/** The boxes for the resolutions. Each stands for all that a player would look for there. */
const RESOLUTIONS = {
  upTo16: ["8x-", "16x"],
  of32: ["32x", "48x"],
  of64: ["64x"],
  from128: ["128x", "256x", "512x+"],
} as const satisfies Record<string, PackCategory[]>;
type Resolution = keyof typeof RESOLUTIONS;

interface Chosen {
  styles: Style[];
  resolutions: Resolution[];
}

const PACKS: Shelf<Chosen, FoundPack> = {
  ask: async (instance, { chosen: { styles, resolutions }, others: older, ...wanted }) => {
    const all = resolutions.flatMap((resolution) => RESOLUTIONS[resolution]);
    const answer = await commands.findPacks(instance!, { ...wanted, styles, resolutions: all, older });
    if (answer.status === "error") return answer;
    const { packs, total, there, older: others } = answer.data;
    return { status: "ok", data: { list: packs, total, there, others } };
  },
  unfiltered: { styles: [], resolutions: [] },
  isFiltered: ({ styles, resolutions }) => styles.length + resolutions.length > 0,
  filters: (chosen, onChange) => (
    <>
      <Ticks
        name={say("find-packs.style")}
        choices={STYLES.map((style) => [style, say(NAMES[style])])}
        ticked={chosen.styles}
        onChange={(styles) => onChange({ ...chosen, styles })}
      />
      <Ticks<Resolution>
        name={say("find-packs.resolution")}
        choices={[
          ["upTo16", say("find-packs.up-to-16")],
          ["of32", say(NAMES["32x"])],
          ["of64", say(NAMES["64x"])],
          ["from128", say("find-packs.from-128")],
        ]}
        ticked={chosen.resolutions}
        onChange={(resolutions) => onChange({ ...chosen, resolutions })}
      />
    </>
  ),
  warning: ({ newestFor, isTooOld }) => (newestFor ? say(isTooOld ? "find-packs.too-old" : "find-packs.newest-for", { version: newestFor }) : null),
  about: ({ categories, size: bytes }) => [
    ...categories.map((category) => say(NAMES[category])),
    size(bytes),
  ],
  hasOthersOnPage: false,
  words: {
    list: () => say("instance-packs.title"),
    search: () => say("find-packs.search"),
    searchAll: (count) => say("find-packs.search-all", { count }),
    asking: () => say("find-packs.asking"),
    noMatch: () => say("find-packs.no-match"),
    none: () => say("find-packs.none"),
    noneHere: () => say("find-packs.none-here"),
    showAll: () => say("instance-packs.show-all"),
    there: {
      box: () => say("mods.show.new"),
      line: (count) => say("find-packs.there", { count }),
      show: () => say("find-packs.show-there"),
    },
    others: {
      box: () => say("find-packs.show.older"),
      line: (count) => say("find-packs.older", { count }),
      alone: (count) => say("find-packs.only-older", { count }),
      show: () => say("find-packs.show-older"),
    },
  },
};

/** The resource packs of Modrinth that an instance can have. */
export function AddPacks({ id, heading }: Props) {
  const { instance, problem: gone } = useInstance(id, "");
  const installs = useInstalls(id, "packs");
  const tab = addressOfInstance(id, "resource-packs");
  return (
    <>
      <ScreenHead
        name={say("find-packs.title")}
        line={say("find-packs.line")}
        from={{ name: instance?.name ?? id, address: tab }}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      />
      <Browser
        shelf={PACKS}
        instance={id}
        gone={gone}
        there={installs.there}
        standing={({ id: project, name }) => {
          const install = installs.of(project);
          return {
            problem: install.problem,
            along: [],
            button: <InstallButton name={name} install={install} onInstall={() => installs.install(project)} />,
          };
        }}
        none={<Button onClick={() => (window.location.hash = tab)}>{say("mods.to-instance")}</Button>}
        note={instance ? say(instance.packInGame ? "find-packs.about-install.in-game" : "find-packs.about-install") : ""}
      />
    </>
  );
}
