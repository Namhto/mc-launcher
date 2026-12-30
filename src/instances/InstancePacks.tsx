import { useLayoutEffect, useRef, useState } from "react";
import { type AddedPacks, commands, type CoreError, type InstancePack, type PackFault, type RefusedPack, type Task } from "../core/bindings";
import { Button } from "../parts/Button";
import { DropFiles } from "../parts/DropFiles";
import { Icon } from "../parts/Icon";
import { ModName, ModPicture } from "../parts/ModLooks";
import { MoreMenu } from "../parts/MoreMenu";
import { Problem } from "../parts/Problem";
import { Search } from "../parts/Search";
import { Table } from "../parts/Table";
import { isGoing, whyNotBegun } from "../tasks/going";
import { lineOf } from "../tasks/lineOf";
import { lastEnding } from "../tasks/useTasks";
import { say } from "../text/say";
import "./instanceMods.css";
import { useInstancePacks } from "./useInstancePacks";

interface Props {
  id: string;
  tasks: Task[];
  /** How many packs it has, as far as the screen knows. */
  count: number;
}

/** How many files are named that are no packs. */
const NAMED = 3;

const REFUSED: Record<PackFault, (name: string) => string> = {
  noZip: (name) => say("instance-packs.refused.no-zip", { name }),
  damaged: (name) => say("instance-packs.refused.damaged", { name }),
  unsafe: (name) => say("instance-packs.refused.unsafe", { name }),
  noPack: (name) => say("instance-packs.refused.no-pack", { name }),
  // The core adds such a pack.
  unclear: (name) => say("instance-packs.refused.damaged", { name }),
};

/** Why a pack that is there may not be in the game. The core looks for the first two only while a file comes in. */
const FAULTS: Record<PackFault, () => string> = {
  noZip: () => say("instance-packs.no-pack"),
  unsafe: () => say("instance-packs.no-pack"),
  noPack: () => say("instance-packs.no-pack"),
  damaged: () => say("instance-packs.damaged"),
  unclear: () => say("instance-packs.unclear"),
};

/** A line for each of the first files, and one for the rest. */
function whyRefused(refused: RefusedPack[]): string {
  const said = refused.slice(0, NAMED).map(({ name, why }) => REFUSED[why](name));
  const more = refused.length - NAMED;
  if (more > 0) said.push(say("instance-packs.refused.more", { count: more }));
  return said.join("\n");
}

/** The one format that a pack is made for, or the first and the last. */
function Format({ of: { formats } }: { of: InstancePack }) {
  if (!formats) return say("instance-packs.no-format");
  const { from, to } = formats;
  return <code>{from === to ? from : `${from}–${to}`}</code>;
}

/** The resource packs of one instance, and the ways to add one. */
export function InstancePacks({ id, tasks, count }: Props) {
  const ending = lastEnding(tasks);
  const { packs, of, problem, lookAgain } = useInstancePacks(id, ending);
  const [typed, setTyped] = useState("");
  const [hasFormats, setHasFormats] = useState(false);
  const [refused, setRefused] = useState("");
  /** Counts the answers, because the same one can come twice and is news each time. */
  const [answers, setAnswers] = useState(0);
  const [notShown, setNotShown] = useState("");
  /** The files that were there when the task began, until it is known what it has brought. */
  const before = useRef<string[]>(undefined);
  /** The first pack that the task has brought. */
  const [arrived, setArrived] = useState<string>();
  /** The number of the task that the player began here last. */
  const [started, setStarted] = useState<number>();
  const search = useRef<HTMLInputElement>(null);
  const part = useRef<HTMLElement>(null);

  const all = packs ?? [];
  const isEmpty = !problem && (packs ? all.length === 0 : count === 0);
  const words = typed.trim().toLowerCase();
  const listed = all.filter(({ name }) => name.toLowerCase().includes(words));
  const last = tasks.find((task) => task.id === started);
  const failed = last?.state.type === "failed" ? lineOf(last) : "";
  const news = last && !isGoing(last) && !failed ? lineOf(last) : "";
  const hasBrought = last?.state.type === "finished" && of === ending;

  // What was added comes into view, unless there is something to read about the others.
  useLayoutEffect(() => {
    const had = before.current;
    if (!hasBrought || !packs || !had) return;
    before.current = undefined;
    const first = packs.find(({ file }) => !had.includes(file));
    if (!first || refused) return;
    if (!first.name.toLowerCase().includes(words)) setTyped("");
    setArrived(first.file);
  }, [hasBrought, packs, refused, words]);

  const add = async (ask: () => Promise<{ status: "ok"; data: AddedPacks } | { status: "error"; error: CoreError }>) => {
    const answer = await ask();
    setNotShown("");
    if (answer.status === "error") {
      setAnswers((before) => before + 1);
      setStarted(undefined);
      return setRefused(answer.error.message);
    }
    const { begun, refused } = answer.data;
    // The player has closed the dialog, and what was said before is still true.
    if (!begun && refused.length === 0) return;
    setAnswers((before) => before + 1);
    before.current = all.map(({ file }) => file);
    setArrived(undefined);
    const notBegun = begun ? whyNotBegun({ status: "ok", data: begun }) : "";
    setRefused([notBegun, whyRefused(refused)].filter(Boolean).join("\n"));
    setStarted(begun?.type === "task" ? begun.data : undefined);
    // The button of the empty list goes away with it.
    if (begun && isEmpty) part.current?.focus({ preventScroll: true });
  };
  const choose = () => void add(() => commands.choosePacks(id));

  return (
    <section ref={part} tabIndex={-1} aria-label={say("instance-packs.title")} className="instance-mods">
      <DropFiles
        title={say("instance-packs.drop")}
        line={say("instance-packs.drop.line")}
        onDrop={() => void add(() => commands.addDroppedPacks(id))}
      />
      <div className="instance-mods-tools">
        {all.length > 0 && <Search ref={search} label={say("instance-packs.filter")} typed={typed} onType={setTyped} />}
        <MoreMenu
          list={say("instance-packs.title")}
          groups={[
            // The empty list has a button for it.
            isEmpty ? [] : [{ name: say("instance-packs.add"), onChoose: choose }],
            [
              ...(all.length > 0 ? [{ name: say("instance-packs.show-formats"), on: hasFormats, onChange: setHasFormats }] : []),
              {
                name: say("instance-packs.open-folder"),
                onChoose: () => void commands.showPacksFolder(id).then((answer) => setNotShown(answer.status === "ok" ? "" : answer.error.message)),
              },
            ],
          ]}
        />
      </div>
      <Problem key={answers} toView>
        {notShown || [refused, failed].filter(Boolean).join("\n")}
      </Problem>
      <div className="problem-and-button">
        <Problem>{problem}</Problem>
        {problem && (
          <Button
            onClick={() => {
              // The button goes away.
              part.current?.focus({ preventScroll: true });
              lookAgain();
            }}
          >
            {say("browse.try-again")}
          </Button>
        )}
      </div>
      {/* It stays, so that a screen reader hears what appears in it. */}
      <p role="status" className="instance-mods-news">
        {news}
      </p>
      {isEmpty && (
        <div className="not-here-yet">
          <p>
            {say("instance-packs.none")} {say("instance-packs.none.how")}
          </p>
          <Button onClick={choose}>
            <Icon size={16} strokeWidth={2.5}>
              <path d="M12 5v14M5 12h14" />
            </Icon>
            {say("instance-packs.add")}
          </Button>
        </div>
      )}
      {all.length > 0 && listed.length === 0 && (
        <div className="not-here-yet">
          <p>{say("instance-packs.no-match")}</p>
          <Button
            onClick={() => {
              setTyped("");
              // The button goes away.
              search.current?.focus();
            }}
          >
            {say("instance-packs.show-all")}
          </Button>
        </div>
      )}
      {listed.length > 0 && (
        <Table
          label={say("instance-packs.title")}
          columns={[
            { name: say("instance-packs.pack") },
            ...(hasFormats ? [{ name: say("instance-packs.format"), width: "mods-wide mods-of-source" }] : []),
          ]}
        >
          {listed.map((pack) => (
            <PackRow key={pack.file} instance={id} pack={pack} hasFormats={hasFormats} isNew={pack.file === arrived} />
          ))}
        </Table>
      )}
    </section>
  );
}

interface RowProps {
  instance: string;
  pack: InstancePack;
  hasFormats: boolean;
  /** Whether it was just added. */
  isNew: boolean;
}

function PackRow({ instance, pack, hasFormats, isNew }: RowProps) {
  const { file, name, description, fault, stamp } = pack;
  const format = <Format of={pack} />;
  const row = useRef<HTMLTableRowElement>(null);
  useLayoutEffect(() => {
    if (isNew) row.current?.scrollIntoView({ block: "nearest" });
  }, [isNew]);
  return (
    <tr ref={row} aria-label={name}>
      <th scope="row">
        <div className="mods-name">
          <ModPicture of={{ instance, pack: file, stamp }} />
          <div>
            <ModName name={name} />
            {fault ? (
              <span className="mods-line packs-fault">{FAULTS[fault]()}</span>
            ) : (
              description && (
                <span className="mods-line mods-does" title={description}>
                  {description}
                </span>
              )
            )}
            {/* A narrow window has no room for one more column. */}
            {hasFormats && (
              <span className="mods-line mods-narrow">
                <span>
                  {say("instance-packs.format")}: {format}
                </span>
              </span>
            )}
          </div>
        </div>
      </th>
      {hasFormats && <td className="mods-wide mods-quiet">{format}</td>}
    </tr>
  );
}
