import type { ComponentProps } from "react";
import { commands, type FoundMod, type ModCategory } from "../core/bindings";
import { Ticks } from "../parts/FilterCard";
import { inShort } from "../text/number";
import { say, type TextKey } from "../text/say";
import { Browser, type Shelf } from "./Browser";

/** The categories to choose from, in the order that the user has settled. Modrinth has more. */
const CATEGORIES: ModCategory[] = ["optimization", "utility", "adventure", "worldgen", "technology", "magic", "decoration"];

const NAMES: Record<ModCategory, TextKey> = {
  adventure: "category.adventure",
  cursed: "category.cursed",
  decoration: "category.decoration",
  economy: "category.economy",
  equipment: "category.equipment",
  food: "category.food",
  "game-mechanics": "category.game-mechanics",
  library: "category.library",
  magic: "category.magic",
  management: "category.management",
  minigame: "category.minigame",
  mobs: "category.mobs",
  optimization: "category.optimization",
  social: "category.social",
  storage: "category.storage",
  technology: "category.technology",
  transportation: "category.transportation",
  utility: "category.utility",
  worldgen: "category.worldgen",
};

type ModShelf = Shelf<ModCategory[], FoundMod>;

const FOR_AN_INSTANCE: ModShelf = {
  ask: async (instance, { chosen: categories, others: unfinished, ...wanted }) => {
    const answer = await commands.findMods(instance, { ...wanted, categories, unfinished });
    if (answer.status === "error") return answer;
    const { mods, total, there, leftOut } = answer.data;
    return { status: "ok", data: { list: mods, total, there, others: leftOut } };
  },
  unfiltered: [],
  isFiltered: (categories) => categories.length > 0,
  filters: (categories, onChange) => (
    <Ticks
      name={say("mods.category")}
      choices={CATEGORIES.map((category) => [category, say(NAMES[category])])}
      ticked={categories}
      onChange={onChange}
    />
  ),
  about: ({ downloads, categories }) => [
    say("browse.downloads", { count: inShort(downloads) }),
    ...categories.map((category) => say(NAMES[category])),
  ],
  hasOthersOnPage: true,
  words: {
    list: () => say("mods.found"),
    search: () => say("mods.search"),
    searchAll: (count) => say("mods.search-all", { count }),
    asking: () => say("mods.asking"),
    noMatch: () => say("mods.no-match"),
    none: () => say("mods.none"),
    noneHere: () => say("mods.none-here"),
    showAll: () => say("mods.show-all"),
    there: {
      box: () => say("mods.show.new"),
      line: (count) => say("mods.there", { count }),
      show: () => say("mods.show-there"),
    },
    others: {
      box: () => say("mods.show.unfinished"),
      line: (count) => say("mods.left-out", { count }),
      show: () => say("mods.show-left-out"),
    },
  },
};

/** Without an instance no build is looked at, so none is left out. */
const FOR_A_PRESET: ModShelf = {
  ...FOR_AN_INSTANCE,
  words: {
    ...FOR_AN_INSTANCE.words,
    there: {
      box: () => say("presets.show.new"),
      line: (count) => say("presets.there", { count }),
      show: () => say("presets.show-there"),
    },
    others: undefined,
  },
};

/** The mods of Modrinth, for the player to look through and to choose from. */
export const ModBrowser = (props: Omit<ComponentProps<typeof Browser<ModCategory[], FoundMod>>, "shelf">) => (
  <Browser shelf={props.instance === null ? FOR_A_PRESET : FOR_AN_INSTANCE} {...props} />
);
