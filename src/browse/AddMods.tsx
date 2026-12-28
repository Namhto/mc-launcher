import { type RefObject, useLayoutEffect, useRef, useState } from "react";
import type { FoundMod, ModCategory, ModPlan, ModProblem, ModSearch, Order } from "../core/bindings";
import { Tags } from "../instances/play";
import { useInstance } from "../instances/useInstance";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { Dialog } from "../parts/Dialog";
import { Filtered, Ticks } from "../parts/FilterCard";
import { Icon } from "../parts/Icon";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Search } from "../parts/Search";
import { addressOfInstance } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { inShort, number } from "../text/number";
import { inShort as taskInShort, openTray } from "../tasks/going";
import { say, type TextKey } from "../text/say";
import "./browse.css";
import { type Install, useInstalls } from "./useInstalls";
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
              {found.total === 0 && isSearching && (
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
          {found && found.mods.length > 0 && found.leftOut > 0 && (
            <p className="browse-note browse-left-out">
              {say("mods.left-out", { count: found.leftOut })}
              <Button link onClick={showLeftOut}>
                {say("mods.show-left-out")}
              </Button>
            </p>
          )}
          {found && (
            <Pages
              page={shown}
              asked={page}
              canTurn={isOfThisList}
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
          {found && found.mods.length > 0 && <p className="browse-note">{say("mods.about-install")}</p>}
        </section>
      </Filtered>
      {installs.asked && <Question key={installs.asked.mod} plan={installs.asked.plan} onAnswer={installs.answer} />}
    </>
  );
}

/** Asks whether a mod is wanted that may not work. */
function Question({ plan, onAnswer }: { plan: ModPlan; onAnswer: (goesOn: boolean) => void }) {
  return (
    <Dialog
      title={say("mods.ask.title", { name: plan.name })}
      action={say("mods.ask.do")}
      problem=""
      onAction={() => onAnswer(true)}
      onClose={() => onAnswer(false)}
    >
      {plan.problems.map((problem) => (
        <p key={JSON.stringify(problem)}>{inWords(problem)}</p>
      ))}
    </Dialog>
  );
}

function inWords({ type, data }: ModProblem): string {
  switch (type) {
    case "incompatible":
      return say("mods.ask.incompatible", data);
    case "unfinished":
      return say(data.stage === "beta" ? "mods.ask.beta" : "mods.ask.alpha", { name: data.name });
    case "missing":
      return say("mods.ask.missing", { by: data.neededBy, name: data.name });
    case "gone":
      return say("mods.ask.gone", { by: data.neededBy });
  }
}

/** What comes into the instance with a mod, or nothing. */
function alongWith({ brings, turnsOn }: ModPlan): string[] {
  return [
    ...(brings.length > 0 ? [say("mods.brings", { names: brings.join(", ") })] : []),
    ...(turnsOn.length > 0 ? [say("mods.turns-on", { names: turnsOn.join(", ") })] : []),
  ];
}

/** The button of a mod. It is one button until the mod is there, so that it keeps the keyboard. */
function InstallButton({ name, install: { state, task }, onInstall }: { name: string; install: Install; onInstall: () => void }) {
  const mark = useRef<HTMLSpanElement>(null);
  const isDone = state === "done" || state === "there";
  useLayoutEffect(() => {
    // The button had the keyboard and is gone.
    if (isDone && document.activeElement === document.body) mark.current?.focus();
  }, [isDone]);
  if (isDone) {
    return (
      // A screen reader says it for the one that the player pressed, and not for each that was there.
      <span ref={mark} tabIndex={-1} role={state === "done" ? "status" : undefined} className="browse-installed">
        <Icon size={16} strokeWidth={3}>
          <path d="m5 12 5 5 9-10" />
        </Icon>
        {say("mods.installed")}
      </span>
    );
  }
  if (state === "none") {
    return (
      <Button aria-label={say("mods.install-which", { name })} onClick={onInstall}>
        <Icon size={16}>
          <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />
        </Icon>
        <span>{say("mods.install")}</span>
      </Button>
    );
  }
  const isCounted = task?.state.type === "running" && task.percent != null;
  const adding = isCounted ? say("task.so-far", { task: say("mods.adding"), percent: task.percent! }) : say("mods.adding");
  const words = !task ? say("mods.looking") : task.state.type === "running" ? adding : taskInShort(task);
  return (
    <Button
      progress={task?.percent ?? null}
      aria-label={task ? say("task.open-tray", { task: words, name }) : say("mods.looking-which", { name })}
      onClick={() => task && openTray()}
    >
      <span>{words}</span>
    </Button>
  );
}

/** What there is to know about a mod, in one row, and the button that installs it. */
function ModRow({ mod, install, onInstall }: { mod: FoundMod; install: Install; onInstall: () => void }) {
  const downloads = say("browse.downloads", { count: inShort(mod.downloads) });
  const along = install.plan ? alongWith(install.plan) : [];
  // It takes the place of what helped to choose, so nothing moves.
  const about = along.length > 0 ? along : [downloads, ...mod.categories.map((category) => say(NAMES[category]))];
  return (
    <Row
      problem={install.problem}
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
          <span className="row-name-short" title={mod.name}>
            {mod.name}
          </span>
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
          <span className="browse-summary">{mod.summary}</span> <span className={along.length > 0 ? "browse-along" : undefined}>{about.join(" · ")}</span>
        </>
      }
    >
      <InstallButton name={mod.name} install={install} onInstall={onInstall} />
    </Row>
  );
}
