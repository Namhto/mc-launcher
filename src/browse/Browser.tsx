import { type ReactNode, useRef, useState } from "react";
import { commands, FOUND_ON_A_PAGE, type Order, type Stage } from "../core/bindings";
import { Button } from "../parts/Button";
import { Choice } from "../parts/Choice";
import { Filtered, Ticks } from "../parts/FilterCard";
import { ModName, ModPicture } from "../parts/ModLooks";
import { OutSign } from "../parts/OutLink";
import { Pages } from "../parts/Pages";
import { Problem } from "../parts/Problem";
import { Row, Rows } from "../parts/Rows";
import { Search } from "../parts/Search";
import { number } from "../text/number";
import { say } from "../text/say";
import "./browse.css";
import { type Ask, useFound } from "./useFound";

/** What every kind of project has. */
export interface Offer {
  id: string;
  name: string;
  summary: string;
  stage?: Stage | null;
}

/** One kind of what Modrinth has, for the player to look through. `Chosen` is what the filters of this kind say. */
export interface Shelf<Chosen, One extends Offer> {
  ask: Ask<Chosen, One>;
  /** The filters as they are at first, and whether they leave something out. */
  unfiltered: Chosen;
  isFiltered: (chosen: Chosen) => boolean;
  filters: (chosen: Chosen, onChange: (chosen: Chosen) => void) => ReactNode;
  /** What the player should see before they add it, or nothing. */
  warning?: (one: One) => string | null;
  /** What there is to know about one of them, besides its name and its summary. */
  about: (one: One) => string[];
  /** Whether the others belong to the page that is shown, and not to a list with more of them. */
  hasOthersOnPage: boolean;
  words: Words;
}

/** What the player reads about a kind. */
interface Words {
  list: () => string;
  search: () => string;
  searchAll: (count: string) => string;
  asking: () => string;
  noMatch: () => string;
  none: () => string;
  noneHere: () => string;
  showAll: () => string;
  /** The box for those that the player does not have yet, how many of the others fit, and the way to them. */
  there: { box: () => string; line: (count: number) => string; show: () => string };
  /**
   * The same for others that suit the instance less, and what the line says when nothing else fits. A list for every
   * version of the game has none.
   */
  others?: { box: () => string; line: (count: number) => string; alone?: (count: number) => string; show: () => string };
}

/** The boxes below the filters of the kind. */
type Box = "new" | "others";

type Sorting = Extract<Order, "downloads" | "updated" | "relevance">;

/** How one of them stands with what the player adds it to. */
export interface Standing {
  /** What went wrong with it, or nothing. */
  problem: string;
  /** What happens with it now, in the place of what it is about. */
  along: string[];
  /** Adds it. */
  button: ReactNode;
}

interface Props<Chosen, One extends Offer> {
  /** It has to stay the same one. */
  shelf: Shelf<Chosen, One>;
  /** The instance that they have to fit. A preset is for every version of the game, so it has none. */
  instance: string | null;
  /** Why nothing can be added any more, or nothing. */
  gone: string;
  /** The projects that the player has already, once that is known. The list waits for it. */
  there: string[] | undefined;
  standing: (one: One) => Standing;
  /** What the player reads instead of a list when Modrinth has nothing at all. */
  none?: ReactNode;
  /** What the player reads below the list. */
  note: ReactNode;
}

/** What Modrinth has of one kind, for the player to look through and to choose from. */
export function Browser<Chosen, One extends Offer>({ shelf, instance, gone, there, standing, none, note }: Props<Chosen, One>) {
  const { words: texts, unfiltered, isFiltered } = shelf;
  const [typed, setTyped] = useState("");
  const [chosen, setChosen] = useState(unfiltered);
  /** Whether those are shown as well that suit the instance less. */
  const [others, setOthers] = useState(false);
  /** Whether what the player has already stays out of the list. */
  const [onlyNew, setOnlyNew] = useState(true);
  /**
   * What they had when this list began. What they add meanwhile stays in it, or the rows would move away under the
   * pointer and the pages would skip some.
   */
  const [had, setHad] = useState(there);
  if (!had && there) setHad(there);
  const [page, setPage] = useState(0);
  /** What the player chose. Without a choice it goes by whether there are words that something can fit. */
  const [sorting, setSorting] = useState<Sorting>();
  const order = sorting ?? (typed.trim() ? "relevance" : "downloads");
  const words = typed.trim();
  const wanted = had && { words, chosen, order, page, others, without: onlyNew ? had : [] };
  const { found, page: shown, isOfThisList, problem, asking, all, askAgain } = useFound(shelf, instance, wanted);
  const isSearching = words !== "" || isFiltered(chosen);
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

  /** Clears the box for the player, which makes another list. */
  const showThere = () => {
    fromTheStart(setOnlyNew)(false);
    // The button goes away.
    results.current?.focus({ preventScroll: true });
  };
  /** Ticks the box for the player. When they are on this page, it stays the same one with more on it. */
  const showOthers = () => {
    if (shelf.hasOthersOnPage) setOthers(true);
    else fromTheStart(setOthers)(true);
    // As above.
    results.current?.focus({ preventScroll: true });
  };
  const isEmpty = found?.list.length === 0;
  /** Whether there are others that fit the search, none of which has a build here. */
  const isUnfit = isEmpty && found.total > 0 && found.others === 0;
  const leftOut = found && found.there + found.others > 0 && (
    <>
      {found.there > 0 && <LeftOut isAlone={isEmpty} line={texts.there.line(found.there)} way={texts.there.show()} onShow={showThere} />}
      {texts.others && found.others > 0 && (
        <LeftOut isAlone={isEmpty} line={isEmpty && found.there === 0 && texts.others.alone ? texts.others.alone(found.others) : texts.others.line(found.others)} way={texts.others.show()} onShow={showOthers} />
      )}
    </>
  );
  // Whoever looks for one by its name wants to know first that it is not in the list.
  const isAbove = words !== "";

  return (
    <>
      <div className="browse-tools">
        <Search
          ref={search}
          label={all ? texts.searchAll(number(all)) : texts.search()}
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
            {shelf.filters(chosen, fromTheStart(setChosen))}
            <Ticks<Box>
              name={say("mods.show")}
              choices={[
                ["new", texts.there.box()],
                ...(texts.others ? [["others", texts.others.box()] as const] : []),
              ]}
              ticked={[...(onlyNew ? ["new" as const] : []), ...(others ? ["others" as const] : [])]}
              onChange={fromTheStart((ticked: Box[]) => {
                setOnlyNew(ticked.includes("new"));
                setOthers(ticked.includes("others"));
              })}
            />
          </>
        }
      >
        <section ref={results} tabIndex={-1} aria-label={texts.list()} aria-busy={asking} className="browse-found">
          {/* It stays, so that a screen reader hears what appears in it. */}
          <p role="status" className="browse-asking">
            {asking && !gone && <span>{texts.asking()}</span>}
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
          {found && found.list.length > 0 && (
            <Rows>
              {found.list.map((one) => (
                <FoundRow key={one.id} one={one} warning={shelf.warning?.(one)} about={shelf.about(one)} {...standing(one)} />
              ))}
            </Rows>
          )}
          {found && found.list.length === 0 && (
            <div className="not-here-yet">
              {(!leftOut || isUnfit) && (
                <p>{found.total > 0 ? texts.noneHere() : isSearching || instance === null ? texts.noMatch() : texts.none()}</p>
              )}
              {leftOut}
              {found.total === 0 && !leftOut && !isSearching && none}
              {(!leftOut || isUnfit) && isSearching && (
                <Button
                  onClick={() => {
                    setTyped("");
                    setChosen(unfiltered);
                    setPage(0);
                    setHad(there);
                    // The button goes away.
                    search.current?.focus();
                  }}
                >
                  {texts.showAll()}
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
              size={FOUND_ON_A_PAGE}
              total={found.total}
              onPage={(page) => {
                setPage(page);
                // The new page is read from its top, and the keyboard goes on from there.
                results.current?.focus({ preventScroll: true });
                document.documentElement.scrollTop = 0;
              }}
            />
          )}
          {found && found.list.length > 0 && <p className="browse-note">{note}</p>}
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

/** What there is to know about one of them, in one row, and the button that adds it. */
function FoundRow({ one, warning, about, problem, along, button }: Standing & { one: Offer; warning?: string | null | undefined; about: string[] }) {
  /** Why its page did not open. */
  const [notOpened, setNotOpened] = useState("");
  const openPage = async () => {
    setNotOpened("");
    const answer = await commands.openModPage(one.id);
    if (answer.status === "error") setNotOpened(answer.error.message);
  };
  // It takes the place of what helped to choose, so nothing moves.
  const line = along.length > 0 ? along : about;
  return (
    <Row
      problem={problem || notOpened}
      picture={<ModPicture of={{ project: one.id }} />}
      name={
        <span className="browse-name">
          <ModName name={one.name} stage={one.stage} />
          <OutSign label={say("mods.open-page", { name: one.name })} onClick={() => void openPage()} />
        </span>
      }
      line={
        <>
          <span className="browse-summary">{one.summary}</span>{" "}
          <span className={along.length > 0 ? "browse-along" : undefined}>
            {warning && along.length === 0 && (
              <>
                <span className="browse-warning">{warning}</span> ·{" "}
              </>
            )}
            {line.join(" · ")}
          </span>
        </>
      }
    >
      {button}
    </Row>
  );
}
