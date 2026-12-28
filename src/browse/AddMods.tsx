import { type RefObject, useRef, useState } from "react";
import type { FoundMod, ModCategory, ModSearch, Order } from "../core/bindings";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { Filtered, Ticks } from "../parts/FilterCard";
import { Icon } from "../parts/Icon";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Search } from "../parts/Search";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { inShort, number } from "../text/number";
import { say, type TextKey } from "../text/say";
import "./browse.css";
import { useMods } from "./useMods";

/** How many mods the core gives for a page. */
const PAGE = 10;

/** The categories to choose from: the few that most players look for, and not all that Modrinth has. */
const CATEGORIES: ModCategory[] = ["optimization", "utility", "library", "decoration", "adventure"];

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

type Sorting = Extract<Order, "downloads" | "updated" | "relevance">;

interface Props {
  /** The instance that gets the mods. */
  id: string;
  heading: RefObject<HTMLHeadingElement | null>;
}

/** The mods of Modrinth that have a build for an instance. */
export function AddMods({ id, heading }: Props) {
  const { instance, problem: gone } = useInstance(id, 0);
  const [typed, setTyped] = useState("");
  const [categories, setCategories] = useState<ModCategory[]>([]);
  const [unfinished, setUnfinished] = useState(false);
  const [page, setPage] = useState(0);
  /** What the player chose. Without a choice it goes by whether there are words that a mod can fit. */
  const [sorting, setSorting] = useState<Sorting>();
  const order = sorting ?? (typed.trim() ? "relevance" : "downloads");
  const wanted: ModSearch = { words: typed.trim(), categories, order, page, unfinished };
  const { found, problem, asking, all, askAgain } = useMods(id, wanted);
  const search = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLElement>(null);

  /** With other words or filters the list begins anew. */
  const fromTheStart =
    <T,>(set: (value: T) => void) =>
    (value: T) => {
      set(value);
      setPage(0);
    };

  return (
    <>
      <ScreenHead
        name={say("mods.title")}
        line={say("mods.line")}
        from={{ name: instance?.name ?? id, address: addressOfInstance(id) }}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      />
      <Problem>{gone || problem?.message}</Problem>
      <div className="browse-tools">
        <Search
          ref={search}
          label={all === undefined ? say("mods.search") : say("mods.search-all", { count: number(all) })}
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
            <Ticks
              name={say("mods.builds")}
              choices={[["unfinished", say("mods.builds.unfinished")]]}
              ticked={unfinished ? ["unfinished"] : []}
              onChange={fromTheStart((ticked: string[]) => setUnfinished(ticked.length > 0))}
            />
          </>
        }
      >
        <section ref={results} tabIndex={-1} aria-label={say("mods.found")} aria-busy={asking} className="browse-found">
          {!found && asking && (
            <p role="status" className="browse-note">
              {say("mods.asking")}
            </p>
          )}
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
          {found && found.mods.length > 0 && (
            <Rows>
              {found.mods.map((mod) => (
                <ModRow key={mod.id} mod={mod} />
              ))}
            </Rows>
          )}
          {found && found.mods.length === 0 && (
            <div className="not-here-yet">
              <p>{say(found.total > 0 ? "mods.none-here" : "mods.no-match")}</p>
              {found.total === 0 && (typed !== "" || categories.length > 0) && (
                <Button
                  onClick={() => {
                    setTyped("");
                    setCategories([]);
                    setPage(0);
                    // The button goes away.
                    search.current?.focus();
                  }}
                >
                  {say("mods.show-all")}
                </Button>
              )}
            </div>
          )}
          {found && found.leftOut > 0 && <p className="browse-note">{say("mods.left-out", { count: found.leftOut })}</p>}
          {found && (
            <Pages
              page={page}
              size={PAGE}
              total={found.total}
              onPage={(page) => {
                setPage(page);
                // The new page is read from its top, and the keyboard goes on from there.
                results.current?.focus({ preventScroll: true });
                document.documentElement.scrollTop = 0;
              }}
            />
          )}
        </section>
      </Filtered>
    </>
  );
}

/** What there is to know about a mod, in one row. */
function ModRow({ mod }: { mod: FoundMod }) {
  const downloads = say("browse.downloads", { count: inShort(mod.downloads) });
  const about = [downloads, ...mod.categories.map((category) => say(NAMES[category]))];
  return (
    <Row
      picture={
        <span className="browse-picture">
          <Icon size={20}>
            <path d="M12 3 4 7v10l8 4 8-4V7l-8-4Z" />
            <path d="m4 7 8 4 8-4M12 11v10" />
          </Icon>
        </span>
      }
      name={
        <>
          {mod.name}
          {mod.stage !== "release" && (
            <>
              {" "}
              <span className="browse-stage">{say(mod.stage === "beta" ? "browse.stage.beta" : "browse.stage.alpha")}</span>
            </>
          )}
        </>
      }
      line={
        <>
          <span className="browse-summary">{mod.summary}</span> <span>{about.join(" · ")}</span>
        </>
      }
    />
  );
}
