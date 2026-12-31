import type { InstanceWork, PackFault, PackKind } from "../core/bindings";
import { ADD_PACKS, ADD_SHADERS, type InstancePart } from "../shell/route";
import { say } from "../text/say";

interface AboutPacks {
  /** Its tab at the instance, and the screen with those of Modrinth. */
  part: InstancePart;
  browse: typeof ADD_PACKS | typeof ADD_SHADERS;
  /** What the tasks are called that add packs and update them. */
  adding: "packs" | "shaders";
  updating: InstanceWork;
  /** Whether a pack says for which formats it is made. */
  hasFormats: boolean;
  title: () => string;
  /** What an empty tab says. */
  none: () => string;
  filter: () => string;
  noMatch: () => string;
  showAll: () => string;
  details: () => string;
  openFolder: () => string;
  drop: () => string;
  dropLine: () => string;
  /** Below the packs, when the player chooses one of them in the game. */
  inGame: () => string;
  /** Why a pack that is there may not be in the game. The core looks for the first two only while a file comes in. */
  faults: Record<PackFault, () => string>;
  /** Why a file was not added. */
  refused: Record<PackFault, (name: string) => string>;
}

const damaged = () => say("instance-packs.damaged");
const isDamaged = (name: string) => say("instance-packs.refused.damaged", { name });

/** What differs between the packs that the game reads and those that Iris reads. Everything else is the same for both. */
export const PACKS: Record<PackKind, AboutPacks> = {
  resource: {
    part: "resource-packs",
    browse: ADD_PACKS,
    adding: "packs",
    updating: "updatePacks",
    hasFormats: true,
    title: () => say("instance-packs.title"),
    none: () => say("instance-packs.none"),
    filter: () => say("instance-packs.filter"),
    noMatch: () => say("instance-packs.no-match"),
    showAll: () => say("instance-packs.show-all"),
    details: () => say("instance-packs.show-details"),
    openFolder: () => say("instance-packs.open-folder"),
    drop: () => say("instance-packs.drop"),
    dropLine: () => say("instance-packs.drop.line"),
    inGame: () => say("instance-packs.in-game"),
    faults: {
      noZip: () => say("instance-packs.no-pack"),
      unsafe: () => say("instance-packs.no-pack"),
      noPack: () => say("instance-packs.no-pack"),
      damaged,
      unclear: () => say("instance-packs.unclear"),
    },
    refused: {
      noZip: (name) => say("instance-packs.refused.no-zip", { name }),
      damaged: isDamaged,
      unsafe: (name) => say("instance-packs.refused.unsafe", { name }),
      noPack: (name) => say("instance-packs.refused.no-pack", { name }),
      // The core adds such a pack.
      unclear: isDamaged,
    },
  },
  shader: {
    part: "shader-packs",
    browse: ADD_SHADERS,
    adding: "shaders",
    updating: "updateShaders",
    hasFormats: false,
    title: () => say("instance-shaders.title"),
    none: () => say("instance-shaders.none"),
    filter: () => say("instance-shaders.filter"),
    noMatch: () => say("instance-shaders.no-match"),
    showAll: () => say("instance-shaders.show-all"),
    details: () => say("instance-shaders.show-details"),
    openFolder: () => say("instance-shaders.open-folder"),
    drop: () => say("instance-shaders.drop"),
    dropLine: () => say("instance-packs.drop.line"),
    inGame: () => say("instance-shaders.in-game"),
    faults: {
      noZip: () => say("instance-shaders.no-pack"),
      unsafe: () => say("instance-shaders.no-pack"),
      noPack: () => say("instance-shaders.no-pack"),
      damaged,
      unclear: damaged,
    },
    refused: {
      noZip: (name) => say("instance-shaders.refused.no-zip", { name }),
      damaged: isDamaged,
      unsafe: (name) => say("instance-shaders.refused.unsafe", { name }),
      noPack: (name) => say("instance-shaders.refused.no-pack", { name }),
      unclear: isDamaged,
    },
  },
};
