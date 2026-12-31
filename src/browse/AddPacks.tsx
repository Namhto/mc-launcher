import type { RefObject } from "react";
import { commands, type FoundPack, type PackCategory, type PackKind } from "../core/bindings";
import { PACKS } from "../instances/packKinds";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { useIris } from "../instances/useIris";
import { Button } from "../parts/Button";
import { Ticks } from "../parts/FilterCard";
import { InstallButton } from "../parts/InstallButton";
import { useInstalls } from "../parts/useInstalls";
import type { ComponentProps } from "react";
import { showIris } from "../instances/hiddenIris";
import { openHere } from "../shell/openHere";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { size } from "../tasks/format";
import { say, type TextKey } from "../text/say";
import { Browser, type Shelf } from "./Browser";

interface Props {
  /** The instance that gets the packs, and which ones. */
  id: string;
  kind: PackKind;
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
  "semi-realistic": "pack-category.realistic",
  fantasy: "pack-category.fantasy",
  cartoon: "pack-category.cartoon",
  potato: "pack-category.any-card",
  low: "pack-category.any-card",
  medium: "pack-category.medium-card",
  high: "pack-category.strong-card",
  screenshot: "pack-category.strong-card",
};

/** The boxes for the resolutions and for the graphics cards. Each stands for all that a player would look for there. */
const RESOLUTIONS = {
  upTo16: ["8x-", "16x"],
  of32: ["32x", "48x"],
  of64: ["64x"],
  from128: ["128x", "256x", "512x+"],
} as const satisfies Record<string, PackCategory[]>;
/** What runs on a weak card runs on a stronger one too. So each box has all that somebody with that card can use. */
const CARDS = {
  any: ["potato", "low"],
  medium: ["potato", "low", "medium"],
  strong: ["potato", "low", "medium", "high", "screenshot"],
} as const satisfies Record<string, PackCategory[]>;
/** A shader pack that is half realistic is what somebody looks for who wants a realistic one. */
const STYLES_OF_SHADERS = {
  "vanilla-like": ["vanilla-like"],
  realistic: ["realistic", "semi-realistic"],
  fantasy: ["fantasy"],
  cartoon: ["cartoon"],
} as const satisfies Record<string, PackCategory[]>;

interface Resource {
  styles: Extract<PackCategory, "vanilla-like" | "realistic" | "simplistic" | "themed">[];
  resolutions: (keyof typeof RESOLUTIONS)[];
}
interface Shader {
  styles: (keyof typeof STYLES_OF_SHADERS)[];
  cards: (keyof typeof CARDS)[];
}

/** All that the ticked boxes of a group stand for. */
const all = <Box extends string>(ticked: Box[], group: Record<Box, readonly PackCategory[]>): PackCategory[] => [...new Set(ticked.flatMap((box) => group[box]))];

/** Asks for a page of packs. `categories` are the groups of the filters. */
const asking =
  <Chosen,>(kind: PackKind, categories: (chosen: Chosen) => PackCategory[][]): Shelf<Chosen, FoundPack>["ask"] =>
  async (instance, { chosen, others: older, ...wanted }) => {
    const answer = await commands.findPacks(instance, kind, { ...wanted, categories: categories(chosen), older });
    if (answer.status === "error") return answer;
    const { packs, total, there, older: others } = answer.data;
    return { status: "ok", data: { list: packs, total, there, others } };
  };

const RESOURCES: Shelf<Resource, FoundPack> = {
  ask: asking("resource", ({ styles, resolutions }) => [styles, all(resolutions, RESOLUTIONS)]),
  unfiltered: { styles: [], resolutions: [] },
  isFiltered: ({ styles, resolutions }) => styles.length + resolutions.length > 0,
  filters: (chosen, onChange) => (
    <>
      <Ticks
        name={say("find-packs.style")}
        choices={(["vanilla-like", "realistic", "simplistic", "themed"] as const).map((style) => [style, say(NAMES[style])])}
        ticked={chosen.styles}
        onChange={(styles) => onChange({ ...chosen, styles })}
      />
      <Ticks<Resource["resolutions"][number]>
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
  warning,
  about: ({ categories, size: bytes }) => [...categories.map((category) => say(NAMES[category])), size(bytes)],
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

const SHADERS: Shelf<Shader, FoundPack> = {
  ask: asking("shader", ({ styles, cards }) => [all(styles, STYLES_OF_SHADERS), all(cards, CARDS)]),
  unfiltered: { styles: [], cards: [] },
  isFiltered: ({ styles, cards }) => styles.length + cards.length > 0,
  filters: (chosen, onChange) => (
    <>
      <Ticks<Shader["styles"][number]>
        name={say("find-packs.style")}
        choices={(["vanilla-like", "realistic", "fantasy", "cartoon"] as const).map((style) => [style, say(NAMES[style])])}
        ticked={chosen.styles}
        onChange={(styles) => onChange({ ...chosen, styles })}
      />
      <Ticks<Shader["cards"][number]>
        name={say("find-shaders.card")}
        choices={[
          ["any", say("find-shaders.card.any")],
          ["medium", say("find-shaders.card.medium")],
          ["strong", say("find-shaders.card.strong")],
        ]}
        ticked={chosen.cards}
        onChange={(cards) => onChange({ ...chosen, cards })}
      />
    </>
  ),
  warning,
  about: ({ categories, size: bytes }) => {
    // Many packs suit several cards. The weakest one says what the player needs.
    const card = CARDS.strong.find((one) => categories.includes(one));
    const styles = Object.values(STYLES_OF_SHADERS).flat().filter((one) => categories.includes(one));
    const names = [...styles, ...(card ? [card] : [])].map((category) => say(NAMES[category]));
    return [...new Set(names), size(bytes)];
  },
  hasOthersOnPage: false,
  words: {
    list: () => say("instance-shaders.title"),
    search: () => say("find-shaders.search"),
    searchAll: (count) => say("find-shaders.search-all", { count }),
    asking: () => say("find-shaders.asking"),
    noMatch: () => say("find-shaders.no-match"),
    none: () => say("find-shaders.none"),
    noneHere: () => say("find-shaders.none-here"),
    showAll: () => say("instance-shaders.show-all"),
    there: {
      box: () => say("mods.show.new"),
      line: (count) => say("find-shaders.there", { count }),
      show: () => say("find-packs.show-there"),
    },
    others: {
      box: () => say("find-packs.show.older"),
      line: (count) => say("find-shaders.older", { count }),
      alone: (count) => say("find-shaders.only-older", { count }),
      show: () => say("find-packs.show-older"),
    },
  },
};

/** What is said first of a pack that has no build for the version of the instance. */
function warning({ newestFor, isTooOld }: FoundPack) {
  return newestFor ? say(isTooOld ? "find-packs.too-old" : "find-packs.newest-for", { version: newestFor }) : null;
}

/** Without an instance no pack is made for another version. */
const forAPreset = <Chosen,>(shelf: Shelf<Chosen, FoundPack>, there: (count: number) => string): Shelf<Chosen, FoundPack> => ({
  ...shelf,
  words: {
    ...shelf.words,
    there: { box: () => say("presets.show.new"), line: there, show: () => say("presets.show-there.packs") },
    others: undefined,
  },
});
const RESOURCES_FOR_A_PRESET = forAPreset(RESOURCES, (count) => say("presets.there.resource", { count }));
const SHADERS_FOR_A_PRESET = forAPreset(SHADERS, (count) => say("presets.there.shader", { count }));

/** The packs of Modrinth for every version of the game, for a preset. */
export const PacksForAPreset = ({ kind, ...props }: { kind: PackKind } & Omit<ComponentProps<typeof Browser<Resource, FoundPack>>, "shelf" | "instance">) =>
  kind === "shader" ? <Browser shelf={SHADERS_FOR_A_PRESET} instance={null} {...props} /> : <Browser shelf={RESOURCES_FOR_A_PRESET} instance={null} {...props} />;

/** The packs of Modrinth that an instance can have: resource packs, or shader packs for Iris. */
export function AddPacks({ id, kind, heading }: Props) {
  const { instance, problem: gone } = useInstance(id, "");
  const installs = useInstalls(id, PACKS[kind].adding);
  const tab = addressOfInstance(id, PACKS[kind].part);
  const isShader = kind === "shader";
  const { isThere: hasIris } = useIris(isShader ? id : undefined, false, "");
  const inGame = !isShader
    ? say("find-packs.about-install.in-game")
    : hasIris === undefined
      ? ""
      : hasIris
        ? say("find-shaders.about-install")
        : (
            <>
              {say("find-shaders.about-install.without")}{" "}
              {/* Whoever has put the notice away wants to see it now. */}
              <a
                href={tab}
                onClick={(event) => {
                  showIris(id);
                  openHere(event);
                }}
              >
                {say("find-shaders.what-is-needed")}
              </a>
            </>
          );
  const isInGame = isShader || instance?.packInGame;
  const shared = {
    instance: id,
    gone,
    there: installs.there,
    standing: ({ id: project, name }: FoundPack) => {
      const install = installs.of(project);
      return {
        problem: install.problem,
        along: [],
        button: <InstallButton name={name} install={install} onInstall={() => installs.install(project)} />,
      };
    },
    none: <Button onClick={() => (window.location.hash = tab)}>{say("mods.to-instance")}</Button>,
    note: !instance ? "" : isInGame ? inGame : say("find-packs.about-install"),
  };
  return (
    <>
      <ScreenHead
        name={say(isShader ? "find-shaders.title" : "find-packs.title")}
        line={say(hasIris === undefined ? "find-packs.line" : hasIris ? "find-shaders.line" : "find-shaders.line.without")}
        from={{ name: instance?.name ?? id, address: tab }}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      />
      {isShader ? <Browser shelf={SHADERS} {...shared} /> : <Browser shelf={RESOURCES} {...shared} />}
    </>
  );
}
