import { type RefObject, useRef, useState } from "react";
import { commands, type FoundMod, type ModCategory, type ModPlan, type ModSearch, MODS_ON_A_PAGE, type Order } from "../core/bindings";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { Filtered, Ticks } from "../parts/FilterCard";
import { ModName, ModPicture } from "../parts/ModLooks";
import { OutSign } from "../parts/OutLink";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Search } from "../parts/Search";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { inShort, number } from "../text/number";
import { say, type TextKey } from "../text/say";
import "./browse.css";
import { InstallButton } from "../parts/InstallButton";
import { InstallQuestion } from "../parts/InstallQuestion";
import { type Install, useInstalls } from "../parts/useInstalls";
import { useMods } from "./useMods";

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
  const { instance, problem: gone } = useInstance(id, "");
  const [typed, setTyped] = useState("");
  const [categories, setCategories] = useState<ModCategory[]>([]);
  const [unfinished, setUnfinished] = useState(false);
  const [page, setPage] = useState(0);
  /** What the player chose. Without a choice it goes by whether there are words that a mod can fit. */
  const [sorting, setSorting] = useState<Sorting>();
  const order = sorting ?? (typed.trim() ? "relevance" : "downloads");
  const wanted: ModSearch = { words: typed.trim(), categories, order, page, unfinished };
  const { found, page: shown, isOfThisList, problem, asking, all, askAgain } = useMods(id, wanted);
  const isSearching = wanted.words !== "" || categories.length > 0;
  const installs = useInstalls(id);
  const search = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLElement>(null);

  /** With other words or filters the list begins anew. */
  const fromTheStart =
    <T,>(set: (value: T) => void) =>
    (value: T) => {
      set(value);
      setPage(0);
    };

  /** Ticks the box for the player. The page stays the same one, with more on it. */
  const showLeftOut = () => {
    setUnfinished(true);
    // The button goes away.
    results.current?.focus({ preventScroll: true });
  };

  const leftOut = found && found.mods.length > 0 && found.leftOut > 0 && (
    <p className="browse-note browse-left-out">
      {say("mods.left-out", { count: found.leftOut })}
      <Button link onClick={showLeftOut}>
        {say("mods.show-left-out")}
      </Button>
    </p>
  );
  // Whoever looks for one mod by its name wants to know first that it is not in the list.
  const isAbove = wanted.words !== "";

  return (
    <>
      <ScreenHead
        name={say("mods.title")}
        line={say("mods.line")}
        from={{ name: instance?.name ?? id, address: addressOfInstance(id, "mods") }}
        tags={instance && <Tags {...instance} />}
        heading={heading}
      />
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
          {isAbove && leftOut}
          {found && found.mods.length > 0 && (
            <Rows>
              {found.mods.map((mod) => (
                <ModRow key={mod.id} mod={mod} install={installs.of(mod.id)} onInstall={() => installs.install(mod.id)} />
              ))}
            </Rows>
          )}
          {found && found.mods.length === 0 && (
            <div className="not-here-yet">
              {found.leftOut > 0 ? (
                <>
                  <p>{say("mods.left-out", { count: found.leftOut })}</p>
                  <Button onClick={showLeftOut}>{say("mods.show-left-out")}</Button>
                </>
              ) : (
                <p>{say(found.total > 0 ? "mods.none-here" : isSearching ? "mods.no-match" : "mods.none")}</p>
              )}
              {found.total === 0 && !isSearching && (
                <Button onClick={() => (window.location.hash = addressOfInstance(id, "mods"))}>{say("mods.to-instance")}</Button>
              )}
              {found.leftOut === 0 && isSearching && (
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
          {!isAbove && leftOut}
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
          {found && found.mods.length > 0 && <p className="browse-note">{say("mods.about-install")}</p>}
        </section>
      </Filtered>
      {installs.asked && <InstallQuestion key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
    </>
  );
}

/** What comes into the instance with a mod, or nothing. */
function alongWith({ brings, turnsOn }: ModPlan): string[] {
  return [
    ...(brings.length > 0 ? [say("mods.brings", { names: brings.join(", ") })] : []),
    ...(turnsOn.length > 0 ? [say("mods.turns-on", { names: turnsOn.join(", ") })] : []),
  ];
}

/** What there is to know about a mod, in one row, and the button that installs it. */
function ModRow({ mod, install, onInstall }: { mod: FoundMod; install: Install; onInstall: () => void }) {
  /** Why its page did not open. */
  const [notOpened, setNotOpened] = useState("");
  const openPage = async () => {
    setNotOpened("");
    const answer = await commands.openModPage(mod.id);
    if (answer.status === "error") setNotOpened(answer.error.message);
  };
  const downloads = say("browse.downloads", { count: inShort(mod.downloads) });
  const along = install.plan ? alongWith(install.plan) : [];
  // It takes the place of what helped to choose, so nothing moves.
  const about = along.length > 0 ? along : [downloads, ...mod.categories.map((category) => say(NAMES[category]))];
  return (
    <Row
      problem={install.problem || notOpened}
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
      <InstallButton name={mod.name} install={install} onInstall={onInstall} />
    </Row>
  );
}
