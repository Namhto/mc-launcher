import { type ReactNode, useId } from "react";
import type { ForShaders, ModProblem, PackResult, PlannedMod, PlannedResult, PresetPlanSeen, SeenPack, Torn } from "../core/bindings";
import { Dropdown } from "../parts/Dropdown";
import { Fold } from "../parts/Fold";
import { Icon } from "../parts/Icon";
import { problemInWords } from "../parts/InstallQuestion";
import { ModPicture } from "../parts/ModLooks";
import { OutSign } from "../parts/OutLink";
import { Group, Row } from "../parts/Rows";
import { someOf } from "../parts/someOf";
import { Table } from "../parts/Table";
import { size } from "../tasks/format";
import { say } from "../text/say";
import { followedInWords } from "./PresetJava";

/** What stands before a line: it is well, something comes along, or the player should read it. */
type Sign = "good" | "more" | "look";

interface Line {
  key: string;
  sign: Sign;
  name: string;
  line?: string;
  control?: ReactNode;
}

type Kind = PlannedResult["type"];

/** How many of the files that are fetched are packs. */
export const packsToFetch = ({ packs }: PresetPlanSeen) => packs.filter(({ result }) => result.type === "ready" || result.type === "forAnother").length;

const names = (mods: { name: string }[]) => someOf(mods.map(({ name }) => name));

interface Props {
  plan: PresetPlanSeen;
  /** The projects that the player does without. */
  skipped: string[];
  onDecide: (project: string, isWanted: boolean) => void;
}

/** What a preset will do, in a few lines, with the decisions of the player. */
export function PlanInShort({ plan, skipped, onDecide }: Props) {
  const { game: version, mods, removed, problems, torn, links, packs, iris, turnedOff, shader, sortsPacks, packsGoAbove } = plan;
  const of = (...kinds: Kind[]) => mods.filter(({ result }) => kinds.includes(result.type));
  // A decision has a line of its own, and stays there whatever the player decides.
  const isAsked = ({ result, isOptional }: PlannedMod) =>
    result.type === "unfinished" || result.type === "skipped" || (isOptional && result.type === "ready");
  const isAnother = ({ result }: PlannedMod) => result.type === "ready" && result.data.isAnother;
  const ready = of("ready").filter((mod) => !isAsked(mod) && !isAnother(mod));
  const others = of("ready").filter(isAnother);
  const added = of("added").filter(({ result }) => result.type === "added" && !result.data.isThere);
  const turnedOn = of("turnedOn", "added").filter((mod) => !added.includes(mod));
  const [changed, there, missing, gone, dataPacks] = [of("changed"), of("there"), of("missing"), of("gone"), of("notAMod")];

  const packsOf = (...kinds: PackResult["type"][]) => packs.filter((pack) => kinds.includes(pack.result.type) && !isAskedPack(pack));
  const [packsReady, packsOn, packsThere, packsMissing, packsGone] = [packsOf("ready"), packsOf("turnedOn"), packsOf("there"), packsOf("missing"), packsOf("gone")];

  // Its line above says it already.
  const isSaid = (problem: ModProblem) =>
    problem.type === "unfinished" && mods.some((mod) => mod.project === problem.data.needed.project && isAsked(mod));
  const hasAllPacks = packsThere.length === packs.length && !sortsPacks && !packsGoAbove && !shader && !iris;
  const hasAll = !plan.addsFabric && turnedOff.length === 0 && removed.length === 0 && problems.length === 0 && there.length === mods.length && hasAllPacks;

  /** One line for all of these, when there are any. */
  const about = (all: unknown[], key: string, sign: Sign, name: string, line?: string): Line[] => (all.length > 0 ? [{ key, sign, name, line }] : []);
  const count = (all: unknown[]) => ({ count: all.length });
  const lines: Line[] = [
    ...(hasAll && !links ? [{ key: "nothing", sign: "good" as const, name: say("apply.nothing"), line: say("apply.nothing.line") }] : []),
    ...(plan.addsFabric ? [{ key: "fabric", sign: "more" as const, name: say("apply.fabric"), line: say("apply.fabric.line") }] : []),
    ...(plan.wakes > 0 ? [{ key: "wakes", sign: "look" as const, name: say("apply.wakes", { count: plan.wakes }), line: say("apply.wakes.line", { count: plan.wakes }) }] : []),
    // The entries of the preset came one by one before.
    ...(hasAll && links ? about([...mods, ...packs], "nothing", "good", say(packs.length > 0 ? "apply.nothing" : "apply.has-mods"), links.isSaid ? say("apply.nothing.line") : say("apply.has-mods.line")) : []),
    ...about(ready, "ready", "good", say("apply.ready", count(ready)), say("apply.ready.line", { ...count(ready), version })),
    ...mods.filter(isAsked).map((mod) => decision(mod, version, !skipped.includes(mod.project), (isWanted) => onDecide(mod.project, isWanted))),
    ...about(others, "others", "look", say("apply.other-version", count(others)), say("apply.other-version.line", { names: names(others), version })),
    ...about(changed, "changed", "more", say("apply.changed", count(changed)), names(changed)),
    // The libraries that it needs are named right below it.
    ...(iris ? [aboutIris(iris, version, mods.some(({ project }) => iris.type === "skipped" && project === iris.data.project) ? undefined : onDecide)] : []),
    ...about(turnedOff, "off", "look", say("apply.turned-off", count(turnedOff)), say("apply.turned-off.line", { ...count(turnedOff), names: someOf(turnedOff), version })),
    ...about(added, "added", "more", say("apply.added", count(added)), whyAdded(added)),
    ...about(turnedOn, "on", "more", say("apply.turned-on", count(turnedOn)), names(turnedOn)),
    ...(hasAll ? [] : about(there, "there", "good", say("apply.there", count(there)), say("apply.there.line", count(there)))),
    ...about(packsReady, "packs-ready", "good", say("apply.packs.ready", count(packsReady)), names(packsReady)),
    ...packs.filter(isAskedPack).map((pack) => decisionOnPack(pack, version, !skipped.includes(pack.project), (isWanted) => onDecide(pack.project, isWanted))),
    ...about(packsOn, "packs-on", "more", say("apply.packs.on", count(packsOn)), names(packsOn)),
    ...(hasAll ? [] : about(packsThere, "packs-there", "good", say("apply.packs.there", count(packsThere)), say("apply.there.line", count(packsThere)))),
    ...(sortsPacks
      ? [{ key: "sorted", sign: "more" as const, name: say("apply.packs.sorted"), line: say("apply.packs.sorted.line") }]
      : packsGoAbove
        ? [{ key: "above", sign: "more" as const, name: say("apply.packs.above"), line: say("instance-packs.which-wins") }]
        : []),
    // Without Iris no pack is in use yet.
    ...(shader ? [{ key: "shader", sign: "more" as const, name: say(!iris || iris.type === "comes" ? "apply.shader" : "apply.shader.later", { name: shader }), line: say("apply.shader.line") }] : []),
    ...about(removed, "removed", "look", say("apply.removed", count(removed)), say("apply.removed.line", { ...count(removed), names: names(removed) })),
    ...(links?.isSaid ? [{ key: "java", sign: "more" as const, name: say("apply.java"), line: followedInWords(links) }] : []),
    ...about(missing, "missing", "look", say("apply.missing", count(missing)), say("apply.missing.line", { ...count(missing), names: names(missing), version })),
    ...about(gone, "gone", "look", say("apply.gone", count(gone)), names(gone)),
    ...about(packsMissing, "packs-missing", "look", say("apply.packs.missing", count(packsMissing)), say("apply.packs.missing.line", { ...count(packsMissing), names: names(packsMissing) })),
    ...about(packsGone, "packs-gone", "look", say("apply.packs.gone", count(packsGone)), names(packsGone)),
    ...about(dataPacks, "packs", "look", say("apply.packs", count(dataPacks)), say("apply.packs.line")),
    ...problems.filter((problem) => !isSaid(problem)).map((problem) => inTheWay(problem, version)),
    ...torn.map(twoVersions),
  ];
  return (
    <Group title={say("apply.happens")}>
      {lines.map(({ key, sign, name, line, control }) => (
        <Row key={key} picture={<PlanSign sign={sign} />} name={name} line={line}>
          {control}
        </Row>
      ))}
    </Group>
  );
}

/** Shapes and not colours alone tell the signs apart. The words say it all, so they are decoration. */
const PlanSign = ({ sign }: { sign: Sign }) => (
  <span className={sign === "look" ? "plan-sign plan-sign-look" : "plan-sign"}>
    {sign === "look" ? (
      <Icon size={18}>
        <path d="M12 4 2.5 20h19L12 4Z" />
        <path d="M12 10v5M12 17.5v.01" />
      </Icon>
    ) : sign === "good" ? (
      <Icon size={16} strokeWidth={3}>
        <path d="m5 12 5 5 9-10" />
      </Icon>
    ) : (
      <Icon size={16} strokeWidth={2.5}>
        <path d="M12 5v14M5 12h14" />
      </Icon>
    )}
  </span>
);

/** A mod that the player decides about. */
function decision(mod: PlannedMod, version: string, isWanted: boolean, onDecide: (isWanted: boolean) => void): Line {
  const { project, name, result } = mod;
  const stage = result.type === "unfinished" || result.type === "skipped" ? result.data.stage : null;
  const neededBy = result.type === "skipped" ? result.data.neededBy : null;
  const isAlpha = stage === "alpha";
  const isUnfinished = isAlpha || stage === "beta";
  return {
    key: `decision-${project}`,
    sign: isUnfinished ? "look" : "more",
    name: isUnfinished ? say(isAlpha ? "apply.only-alpha" : "apply.only-beta", { name, version }) : say("apply.optional", { name }),
    line: neededBy ? say("apply.needed-by", { name: neededBy }) : mod.version ? say("apply.version", { version: mod.version }) : undefined,
    control: (
      <Decision
        name={name}
        install={say(isAlpha ? "apply.take-alpha" : isUnfinished ? "apply.take-beta" : "apply.take")}
        isWanted={isWanted}
        onDecide={onDecide}
      />
    ),
  };
}

/** A pack that the player decides about: it is optional, or it is made for another version of the game. */
const isAskedPack = ({ result, isOptional }: SeenPack) => result.type === "forAnother" || result.type === "skipped" || (isOptional && result.type === "ready");

function decisionOnPack({ project, name, result }: SeenPack, version: string, isWanted: boolean, onDecide: (isWanted: boolean) => void): Line {
  const isForAnother = result.type === "forAnother" || (result.type === "skipped" && result.data.isForAnother);
  const game = result.type === "forAnother" || result.type === "skipped" ? result.data.game : null;
  return {
    key: `decision-${project}`,
    sign: isForAnother ? "look" : "more",
    name: isForAnother ? say("apply.packs.another", { name, version }) : say("apply.optional", { name }),
    line: !isForAnother ? undefined : game ? say("apply.packs.newest-for", { version: game }) : say("apply.packs.newest"),
    control: <Decision name={name} install={say("apply.take")} isWanted={isWanted} onDecide={onDecide} />,
  };
}

/** What there is to say about Iris, without which the game ignores shader packs. Where it is a mod of the preset, the
    player decides about it there. */
function aboutIris(iris: ForShaders, version: string, onDecide: Props["onDecide"] | undefined): Line {
  if (iris.type === "noBuild") return { key: "iris", sign: "look", name: say("apply.iris.no-build", { version }), line: say("apply.iris.without") };
  if (iris.type === "noFabric") return { key: "iris", sign: "look", name: say("apply.iris.no-fabric", { version }), line: say("apply.iris.without") };
  const { project } = iris.data;
  const comes = iris.type === "comes" ? iris.data : undefined;
  const why = comes?.stage === "beta" ? say("apply.iris.why-beta", { version }) : comes?.stage === "alpha" ? say("apply.iris.why-alpha", { version }) : say("apply.iris.why");
  return {
    key: "iris",
    sign: comes && (!comes.stage || comes.stage === "release") ? "more" : "look",
    name: say("needs-iris.title"),
    line: why,
    control: onDecide && (
      <Decision
        name={say("apply.iris")}
        install={say(comes && !comes.version ? "apply.iris.turn-on" : "apply.iris.take")}
        isWanted={!!comes}
        onDecide={(isWanted) => onDecide(project, isWanted)}
      />
    ),
  };
}

interface OfADecision {
  name: string;
  /** What the player reads for "yes". */
  install: string;
  isWanted: boolean;
  onDecide: (isWanted: boolean) => void;
}

function Decision({ name, install, isWanted, onDecide }: OfADecision) {
  const id = useId();
  const value: "yes" | "no" = isWanted ? "yes" : "no";
  return (
    <>
      <span id={id} hidden>
        {name}
      </span>
      <Dropdown labelledBy={id} options={{ yes: install, no: say("apply.skip") }} value={value} onChange={(value) => onDecide(value === "yes")} />
    </>
  );
}

function whyAdded(added: PlannedMod[]): string {
  const [first] = added;
  if (added.length === 1 && first?.result.type === "added") return say("apply.added.line", { name: first.name, other: first.result.data.neededBy });
  return names(added);
}

/** Why the game may not run with all of it. */
function inTheWay(problem: ModProblem, version: string): Line {
  const key = JSON.stringify(problem);
  if (problem.type !== "unfinished") return { key, sign: "look", name: problemInWords(problem) };
  const { needed, stage } = problem.data;
  return {
    key,
    sign: "look",
    name: say(stage === "alpha" ? "apply.only-alpha" : "apply.only-beta", { name: needed.name, version }),
    line: say("apply.needed"),
  };
}

/** Of two builds that are named, one comes. */
const twoVersions = ({ what, wantedBy, isNamedByThePreset }: Torn): Line => ({
  key: `torn-${what.project}`,
  sign: "look",
  name: say("apply.torn", { name: what.name }),
  line: say(isNamedByThePreset ? "apply.torn.preset" : "apply.torn.newer", { names: names(wantedBy) }),
});

interface OfAList {
  plan: PresetPlanSeen;
  /** Opens the page of a project. */
  onPage: (project: string) => void;
}

/** Every mod and pack of a plan with its version, its size and what becomes of it. */
export function PlanInFull({ plan, onPage }: OfAList) {
  const { game: version, mods, removed, packs, turnedOff } = plan;
  // One that was not decided about has no version.
  const iris = plan.iris?.type === "comes" ? plan.iris.data : undefined;
  const count = mods.length + removed.length + packs.length + turnedOff.length + (iris ? 1 : 0);
  const columns = [
    { name: packs.length > 0 ? say("presets.name") : say("presets.mod") },
    { name: say("apply.build-for", { version }), width: "plan-of-build" },
    { name: say("apply.size"), width: "plan-of-size" },
    { name: say("apply.result"), width: "plan-of-result" },
  ];
  // A preset can have Java settings alone.
  if (count === 0) return null;
  return (
    <Fold title={say("apply.all", { count })} hint={say("apply.all.hint")} rows>
      <Table label={say("apply.all", { count })} columns={columns}>
        {mods.map((mod) => {
          const { words, isToRead } = resultOf(mod);
          return (
            <PlanRow key={`${mod.kind} ${mod.project}`} name={mod.name} project={mod.project} onPage={mod.result.type === "gone" ? undefined : onPage}>
              <td className="plan-build">{buildOf(mod)}</td>
              <td className="plan-quiet">{mod.bytes != null && size(mod.bytes)}</td>
              <td className={isToRead ? "plan-to-read" : "plan-quiet"}>{words}</td>
            </PlanRow>
          );
        })}
        {iris && (
          <PlanRow name={say("apply.iris")} project={iris.project} onPage={onPage}>
            <td className="plan-build">{iris.version}</td>
            <td className="plan-quiet">{iris.bytes != null && size(iris.bytes)}</td>
            {iris.stage === "beta" || iris.stage === "alpha" ? (
              <td className="plan-to-read">{say(iris.stage === "alpha" ? "browse.stage.alpha" : "browse.stage.beta")}</td>
            ) : (
              <td className={iris.version ? "plan-quiet" : "plan-to-read"}>{iris.version ? say("apply.result.iris") : say("apply.result.on")}</td>
            )}
          </PlanRow>
        )}
        {packs.map((pack) => {
          const { words, isToRead } = resultOfPack(pack);
          return (
            <PlanRow key={`${pack.kind} ${pack.project}`} name={pack.name} project={pack.project} onPage={pack.result.type === "gone" ? undefined : onPage}>
              <td className="plan-build">{pack.version ?? (pack.result.type === "missing" ? say("apply.no-build") : "")}</td>
              <td className="plan-quiet">{pack.bytes != null && size(pack.bytes)}</td>
              <td className={isToRead ? "plan-to-read" : "plan-quiet"}>{words}</td>
            </PlanRow>
          );
        })}
        {removed.map(({ project, name }) => (
          <PlanRow key={`removed ${project}`} name={name} project={project} onPage={onPage}>
            <td />
            <td />
            <td className="plan-to-read">{say("apply.result.removed")}</td>
          </PlanRow>
        ))}
        {turnedOff.map((name, at) => (
          <PlanRow key={`off ${at}`} name={name}>
            <td />
            <td />
            <td className="plan-to-read">{say("apply.result.off")}</td>
          </PlanRow>
        ))}
      </Table>
    </Fold>
  );
}

interface OfARow {
  /** Nothing for a file that only gives way. */
  project?: string;
  name: string;
  /** Nothing when it has no page. */
  onPage?: (project: string) => void;
  children: ReactNode;
}

const PlanRow = ({ project, name, onPage, children }: OfARow) => (
  <tr>
    <th scope="row">
      <div className="plan-mod">
        <ModPicture of={project ? { project } : undefined} />
        <span className="row-name-short" title={name}>
          {name}
        </span>
        {onPage && project && <OutSign label={say("mods.open-page", { name })} onClick={() => onPage(project)} />}
      </div>
    </th>
    {children}
  </tr>
);

/** The version that comes, or how far the mod has come. */
function buildOf({ version, result }: PlannedMod): string {
  if (result.type === "missing") return result.data.newestGame ? say("apply.newest", { version: result.data.newestGame }) : say("apply.no-build");
  return version ?? "";
}

/** The same for a pack. */
function resultOfPack({ result }: SeenPack): { words: string; isToRead: boolean } {
  switch (result.type) {
    case "ready":
      return { words: say("apply.result.ready"), isToRead: false };
    case "forAnother":
      return { words: result.data.game ? say("presets.games.for", { version: result.data.game }) : say("presets.games.for-another"), isToRead: true };
    case "there":
      return { words: say("apply.result.there"), isToRead: false };
    case "turnedOn":
      return { words: say("apply.result.on"), isToRead: true };
    case "skipped":
      return { words: say("apply.result.skipped"), isToRead: true };
    case "missing":
    case "gone":
      return { words: say("apply.result.out"), isToRead: true };
  }
}

/** What becomes of a mod, in a word or two, and whether it is anything but that it comes. */
function resultOf({ result }: PlannedMod): { words: string; isToRead: boolean } {
  switch (result.type) {
    case "ready":
      return result.data.isAnother ? { words: say("apply.result.other"), isToRead: true } : { words: say("apply.result.ready"), isToRead: false };
    case "unfinished":
      return { words: say(result.data.stage === "alpha" ? "browse.stage.alpha" : "browse.stage.beta"), isToRead: true };
    case "changed":
      return { words: say("apply.result.changed", { version: result.data.from }), isToRead: true };
    case "there":
      return { words: say("apply.result.there"), isToRead: false };
    case "turnedOn":
      return { words: say("apply.result.on"), isToRead: true };
    case "skipped":
      if (result.data.neededBy) return { words: say("apply.result.added", { name: result.data.neededBy }), isToRead: true };
      return { words: say("apply.result.skipped"), isToRead: true };
    case "missing":
    case "gone":
    case "notAMod":
      return { words: say("apply.result.out"), isToRead: true };
    case "added":
      return { words: say(result.data.isThere ? "apply.result.on-for" : "apply.result.added", { name: result.data.neededBy }), isToRead: true };
  }
}
