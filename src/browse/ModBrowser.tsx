import { type ReactNode, useRef, useState } from "react";
import { commands, type FoundMod, type ModCategory, type ModSearch, MODS_ON_A_PAGE, type Order } from "../core/bindings";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { Filtered, Ticks } from "../parts/FilterCard";
import { ModName, ModPicture } from "../parts/ModLooks";
import { OutSign } from "../parts/OutLink";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Search } from "../parts/Search";
import { inShort, number } from "../text/number";
import { say, type TextKey } from "../text/say";
import "./browse.css";
import { useMods } from "./useMods";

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

/** The boxes below the categories. */
type Box = "new" | "unfinished";

/** What the player reads about what they have already: the box, how many are left out, and the way to them. */
const OF_AN_INSTANCE = ["mods.show.new", "mods.there", "mods.show-there"] as const satisfies TextKey[];
const OF_A_PRESET = ["presets.show.new", "presets.there", "presets.show-there"] as const satisfies TextKey[];

type Sorting = Extract<Order, "downloads" | "updated" | "relevance">;

/** How a mod stands with what the player adds mods to. */
export interface Standing {
  /** What went wrong with it, or nothing. */
  problem: string;
  /** What happens with it now, in the place of what it is about. */
  along: string[];
  /** Adds it. */
  button: ReactNode;
}

interface Props {
  /** The instance that the mods have to fit. A preset is for every version of the game, so it has none. */
  instance: string | null;
  /** Why nothing can be added any more, or nothing. */
  gone: string;
  /** The projects that the player has already, once that is known. The list waits for it. */
  there: string[] | undefined;
  standing: (mod: FoundMod) => Standing;
  /** What the player reads instead of a list when Modrinth has no mods at all. */
  none?: ReactNode;
  /** What the player reads below the list. */
  note: string;
}

/** The mods of Modrinth, for the player to look through and to choose from. */
export function ModBrowser({ instance, gone, there, standing, none, note }: Props) {
  const [typed, setTyped] = useState("");
  const [categories, setCategories] = useState<ModCategory[]>([]);
  const [unfinished, setUnfinished] = useState(false);
  /** Whether what the player has already stays out of the list. */
  const [onlyNew, setOnlyNew] = useState(true);
  /**
   * What they had when this list began. What they add meanwhile stays in it, or the rows would move away under the
   * pointer and the pages would skip some.
   */
  const [had, setHad] = useState(there);
  if (!had && there) setHad(there);
  const [page, setPage] = useState(0);
  /** What the player chose. Without a choice it goes by whether there are words that a mod can fit. */
  const [sorting, setSorting] = useState<Sorting>();
  const order = sorting ?? (typed.trim() ? "relevance" : "downloads");
  const words = typed.trim();
  const wanted: ModSearch | undefined = had && { words, categories, order, page, unfinished, without: onlyNew ? had : [] };
  const { found, page: shown, isOfThisList, problem, asking, all, askAgain } = useMods(instance, wanted);
  const isSearching = words !== "" || categories.length > 0;
  const search = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLElement>(null);

  /** With other words or filters the list begins anew. */
  const fromTheStart =
    <T,>(set: (value: T) => void) =>
    (value: T) => {
      set(value);
      setPage(0);
      setHad(there);
    };

  const [toHave, hasThem, showThem] = instance === null ? OF_A_PRESET : OF_AN_INSTANCE;
  /** Clears the box for the player, which makes another list. */
  const showThere = () => {
    fromTheStart(setOnlyNew)(false);
    // The button goes away.
    results.current?.focus({ preventScroll: true });
  };
  /** Ticks the box for the player. The page stays the same one, with more on it. */
  const showUnfinished = () => {
    setUnfinished(true);
    // As above.
    results.current?.focus({ preventScroll: true });
  };
  const isEmpty = found?.mods.length === 0;
  /** Whether there are others that fit the search, none of which has a build here. */
  const isUnfit = isEmpty && found.total > 0 && found.leftOut === 0;
  const leftOut = found && found.there + found.leftOut > 0 && (
    <>
      {found.there > 0 && <LeftOut isAlone={isEmpty} line={say(hasThem, { count: found.there })} way={say(showThem)} onShow={showThere} />}
      {found.leftOut > 0 && (
        <LeftOut isAlone={isEmpty} line={say("mods.left-out", { count: found.leftOut })} way={say("mods.show-left-out")} onShow={showUnfinished} />
      )}
    </>
  );
  // Whoever looks for one mod by its name wants to know first that it is not in the list.
  const isAbove = words !== "";

  return (
    <>
      <div className="browse-tools">
        <Search
          ref={search}
          label={!all ? say("mods.search") : say("mods.search-all", { count: number(all) })}
          typed={typed}
          onType={fromTheStart(setTyped)}
        />
        <Choice<Sorting>
          name={say("browse.sort")}
          options={{
            downloads: say("browse.sort.downloads"),
            updated: say("browse.sort.updated"),
            relevance: say("browse.sort.relevance"),
          }}
          value={order}
          onChange={fromTheStart(setSorting)}
        />
      </div>
      <Filtered
        filters={
          <>
            <Ticks
              name={say("mods.category")}
              choices={CATEGORIES.map((category) => [category, say(NAMES[category])])}
              ticked={categories}
              onChange={fromTheStart(setCategories)}
            />
            <Ticks<Box>
              name={say("mods.show")}
              choices={[
                ["new", say(toHave)],
                // Without an instance no build is looked at.
                ...(instance !== null ? [["unfinished", say("mods.show.unfinished")] as const] : []),
              ]}
              ticked={[...(onlyNew ? ["new" as const] : []), ...(unfinished ? ["unfinished" as const] : [])]}
              onChange={fromTheStart((ticked: Box[]) => {
                setOnlyNew(ticked.includes("new"));
                setUnfinished(ticked.includes("unfinished"));
              })}
            />
          </>
        }
      >
        <section ref={results} tabIndex={-1} aria-label={say("mods.found")} aria-busy={asking} className="browse-found">
          {/* It stays, so that a screen reader hears what appears in it. */}
          <p role="status" className="browse-asking">
            {asking && !gone && <span>{say("mods.asking")}</span>}
          </p>
          <div className="problem-and-button">
            <Problem>{gone || problem?.message}</Problem>
            {problem && problem.code !== "invalidInput" && (
              <Button
                onClick={() => {
                  // The button goes away.
                  results.current?.focus();
                  askAgain();
                }}
              >
                {say("browse.try-again")}
              </Button>
            )}
          </div>
          {isAbove && !isEmpty && leftOut}
          {found && found.mods.length > 0 && (
            <Rows>
              {found.mods.map((mod) => (
                <ModRow key={mod.id} mod={mod} {...standing(mod)} />
              ))}
            </Rows>
          )}
          {found && found.mods.length === 0 && (
            <div className="not-here-yet">
              {(!leftOut || isUnfit) && (
                <p>{say(found.total > 0 ? "mods.none-here" : isSearching || instance === null ? "mods.no-match" : "mods.none")}</p>
              )}
              {leftOut}
              {found.total === 0 && !leftOut && !isSearching && none}
              {(!leftOut || isUnfit) && isSearching && (
                <Button
                  onClick={() => {
                    setTyped("");
                    setCategories([]);
                    setPage(0);
                    setHad(there);
                    // The button goes away.
                    search.current?.focus();
                  }}
                >
                  {say("mods.show-all")}
                </Button>
              )}
            </div>
          )}
          {!isAbove && !isEmpty && leftOut}
          {found && (
            <Pages
              page={shown}
              asked={page}
              canTurn={isOfThisList}
              size={MODS_ON_A_PAGE}
              total={found.total}
              onPage={(page) => {
                setPage(page);
                // The new page is read from its top, and the keyboard goes on from there.
                results.current?.focus({ preventScroll: true });
                document.documentElement.scrollTop = 0;
              }}
            />
          )}
          {found && found.mods.length > 0 && <p className="browse-note">{note}</p>}
        </section>
      </Filtered>
    </>
  );
}

interface OfLeftOut {
  /** Whether there is no list that it belongs to. */
  isAlone: boolean;
  line: string;
  /** The words of the button that shows it. */
  way: string;
  onShow: () => void;
}

/** What is not in the list, and the way to it. */
function LeftOut({ isAlone, line, way, onShow }: OfLeftOut) {
  if (isAlone)
    return (
      <>
        <p>{line}</p>
        <Button onClick={onShow}>{way}</Button>
      </>
    );
  return (
    <p className="browse-note browse-left-out">
      {line}
      <Button link onClick={onShow}>
        {way}
      </Button>
    </p>
  );
}

/** What there is to know about a mod, in one row, and the button that adds it. */
function ModRow({ mod, problem, along, button }: Standing & { mod: FoundMod }) {
  /** Why its page did not open. */
  const [notOpened, setNotOpened] = useState("");
  const openPage = async () => {
    setNotOpened("");
    const answer = await commands.openModPage(mod.id);
    if (answer.status === "error") setNotOpened(answer.error.message);
  };
  const downloads = say("browse.downloads", { count: inShort(mod.downloads) });
  // It takes the place of what helped to choose, so nothing moves.
  const about = along.length > 0 ? along : [downloads, ...mod.categories.map((category) => say(NAMES[category]))];
  return (
    <Row
      problem={problem || notOpened}
      picture={<ModPicture of={{ project: mod.id }} />}
      name={
        <span className="browse-name">
          <ModName name={mod.name} stage={mod.stage} />
          <OutSign label={say("mods.open-page", { name: mod.name })} onClick={() => void openPage()} />
        </span>
      }
      line={
        <>
          <span className="browse-summary">{mod.summary}</span> <span className={along.length > 0 ? "browse-along" : undefined}>{about.join(" · ")}</span>
        </>
      }
    >
      {button}
    </Row>
  );
}
