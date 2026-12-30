import { say } from "../text/say";
import { number } from "../text/number";
import { Button } from "./Button";
import "./pages.css";

interface Props {
  /** The page that is shown. The first one is 0. */
  page: number;
  /** The page that was asked for, while it is on its way. Previous and Next go on from it. */
  asked?: number;
  /** False while another list is on its way, of which nobody knows yet how many pages it has. */
  canTurn?: boolean;
  /** How many entries a page has at most, and how many there are on all of them. */
  size: number;
  total: number;
  /** Says which entries are shown, when it is not clear what they are. */
  shown?: (values: { first: string; last: string; total: string }) => string;
  onPage: (page: number) => void;
}

/**
 * The pages that have a button: the first, the last, the open one and those beside it, three at least. Nothing
 * stands for those between, unless it is a single one.
 */
export function pagesWithButtons(page: number, count: number): (number | undefined)[] {
  const last = count - 1;
  const from = Math.max(0, Math.min(page - 1, last - 2));
  const to = Math.min(last, Math.max(page + 1, 2));
  const near = Array.from({ length: to - from + 1 }, (_, at) => from + at);
  const before = from === 0 ? [] : from === 1 ? [0] : from === 2 ? [0, 1] : [0, undefined];
  const after = to === last ? [] : to === last - 1 ? [last] : to === last - 2 ? [last - 1, last] : [undefined, last];
  return [...before, ...near, ...after];
}

/** The line below a list that comes in pages: which entries are shown, how many there are, and the way to the others. */
export function Pages({ page, asked = page, canTurn = true, size, total, onPage, shown = (values) => say("pages.shown", values) }: Props) {
  const count = Math.ceil(total / size);
  const step = (to: number, name: string) => {
    const isThere = canTurn && to >= 0 && to < count;
    return (
      <Button aria-disabled={!isThere} onClick={() => isThere && onPage(to)}>
        {name}
      </Button>
    );
  };
  return (
    <div className="pages">
      {/* It stays, so that a screen reader hears what it changes to. */}
      <p role="status">
        {total > 0 &&
          shown({
            first: number(page * size + 1),
            last: number(Math.min(total, (page + 1) * size)),
            total: number(total),
          })}
      </p>
      {count > 1 && (
        <nav aria-label={say("pages.name")}>
          {step(asked - 1, say("pages.previous"))}
          {pagesWithButtons(page, count).map((each, at) =>
            each === undefined ? (
              <span key={`gap-${at}`} aria-hidden="true">
                …
              </span>
            ) : (
              <button
                key={each}
                type="button"
                className="button page"
                aria-label={say("pages.page", { count: number(each + 1) })}
                aria-current={each === page ? "page" : undefined}
                aria-disabled={!canTurn}
                onClick={() => canTurn && each !== asked && onPage(each)}
              >
                {number(each + 1)}
              </button>
            ),
          )}
          {step(asked + 1, say("pages.next"))}
        </nav>
      )}
    </div>
  );
}
