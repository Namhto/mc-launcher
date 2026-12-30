import { type Ref, useEffect, useRef, useState } from "react";
import { commands, type GameVersions } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { FormFoot } from "../parts/FormFoot";
import { LoaderRow } from "../parts/LoaderRow";
import { MemoryRow } from "../parts/Memory";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { Tile, Tiles } from "../parts/Tile";
import { Row } from "../parts/Rows";
import { openHere } from "../shell/openHere";
import { addressOf, asksForMods, goToApplyTo, goToNew } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { day } from "../text/day";
import { hasJava } from "../presets/PresetJava";
import { say } from "../text/say";
import { useFabric } from "../parts/useFabric";
import { usePresets } from "../presets/usePresets";
import "./newInstance.css";
import { PresetChoice, useNewPlan } from "./PresetChoice";
import { useVersions } from "./useVersions";
import { VersionChoice } from "./VersionChoice";

const INSTANCES = addressOf("instances");

const FOLDER = "folder-name";
const ABOUT_THE_FOLDER = "about-the-folder-name";

/** What there is to say about the list of versions. Nothing while all is as it should be. */
function news({ versions, problem, asking, askedAgain }: ReturnType<typeof useVersions>) {
  if (asking) return say("versions.asking");
  // Without any list it is a problem, and stands at the top.
  if (problem) return versions && `${problem.message} ${say("versions.updated", { day: day(versions.updated) })}`;
  return askedAgain && say("versions.up-to-date");
}

/** What there is to say about Fabric. Nothing while all is as it should be. */
function newsOfFabric({ asking, isAgain, problem }: ReturnType<typeof useFabric>, version: string) {
  if (asking) return isAgain && say("new-instance.modded.asking", { version });
  return problem ? problem.message : isAgain && say("new-instance.modded.answered");
}

interface Props {
  /** The preset to start from, when the player came with one. */
  preset?: string;
  heading: Ref<HTMLHeadingElement>;
}

/** Where an instance begins. Every answer is there already, once the versions are known. */
export function NewInstance({ preset, heading }: Props) {
  const list = useVersions();
  const { versions, problem, asking, askAgain } = list;
  const line = useRef<HTMLParagraphElement>(null);
  const isKnown = versions || asking;

  return (
    <>
      <ScreenHead
        name={say("new-instance.title")}
        line={isKnown ? say("new-instance.line") : undefined}
        from={{ name: say(ABOUT.instances.name), address: INSTANCES }}
        heading={heading}
      />
      <Problem>{!isKnown && problem?.message}</Problem>
      <div className="versions-news">
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status" ref={line} tabIndex={-1}>
          {news(list)}
        </p>
        {problem && !asking && (
          <Button
            onClick={() => {
              // The button goes away, and the answer comes in the line.
              line.current?.focus();
              askAgain();
            }}
          >
            {say("versions.try-again")}
          </Button>
        )}
      </div>
      {versions && <Choices versions={versions} preset={preset} />}
    </>
  );
}

/** The choices of the player. A story that brings another one adds it here. */
function Choices({ versions, preset: given }: { versions: GameVersions; preset?: string }) {
  /** Nothing means the latest release, also when a newer list names another one. */
  const [wanted, setWanted] = useState<string>();
  // A newer list may not have it any more.
  const chosen = versions.versions.find(({ id }) => id === wanted);
  const version = chosen ?? versions.versions.find(({ id }) => id === versions.latest);

  const [wantsMods, setWantsMods] = useState(asksForMods);
  const fabric = useFabric(version?.id, versions);
  // It can be chosen while nobody knows yet, but not after a question that got no answer.
  const canBeModded = fabric.versions !== undefined || (fabric.asking && !fabric.isAgain);
  // What the player wanted is the choice again with a version that has Fabric.
  const isModded = wantsMods && canBeModded;

  /** Nothing means the recommended one, also when the list has the wanted one no more. */
  const [wantedLoader, setWantedLoader] = useState<string>();
  const loaders = isModded ? fabric.versions : undefined;
  const loader = loaders?.all.find(({ version }) => version === wantedLoader)?.version ?? loaders?.usual;

  const { presets, problem: noPresets } = usePresets();
  /** The ID, or nothing for none. */
  const [wantedPreset, setWantedPreset] = useState(given);
  const preset = isModded ? presets?.all.find(({ id }) => id === wantedPreset) : undefined;
  const found = useNewPlan(version?.id, preset);
  const mods = found.plan?.files ?? 0;

  /** Nothing until the player types: then the name goes with the version. */
  const [typedName, setTypedName] = useState<string>();
  const usualName = isModded ? "new-instance.name.fabric" : "new-instance.name.vanilla";
  const name = typedName ?? (version ? say(usualName, { version: version.id }) : "");
  const [typedFolder, setTypedFolder] = useState<string>();
  const usualFolder = useFolder(name);
  const ownFolder = typedFolder && typedFolder !== usualFolder ? typedFolder : null;

  /** Nothing while it is the usual one. */
  const [memoryMb, setMemoryMb] = useState<number | null>(null);

  const news = useRef<HTMLParagraphElement>(null);
  const [isCreating, setIsCreating] = useState(false);
  const [problem, setProblem] = useState("");
  const isOpen = useRef(true);
  useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);

  const isWaiting = isModded && fabric.asking;
  const create = async () => {
    if (!version || isCreating || isWaiting) return;
    setIsCreating(true);
    setProblem("");
    const game = { version: version.id, type: version.kind };
    const fabrics = loader === undefined ? null : { kind: "fabric" as const, version: loader };
    const answer = await commands.createInstance({ name, game, loader: fabrics, folder: ownFolder, memoryMb });
    // The player may have gone elsewhere meanwhile, and stays there.
    if (!isOpen.current) return;
    if (answer.status === "ok") {
      // What the preset does is seen before it is done, as for any other instance. The game comes meanwhile.
      if (preset && (hasJava(preset.java) || preset.entries.some(({ kind }) => kind === "mod"))) goToApplyTo(answer.data.id, preset.id);
      else goToNew(answer.data.id);
      return;
    }
    setProblem(answer.error.message);
    setIsCreating(false);
  };

  return (
    <>
      <Problem toView>{problem}</Problem>
      {/* What was refused is over with the next change. */}
      <div className="new-instance" onChange={() => setProblem("")}>
        <VersionChoice versions={versions} value={chosen?.id} onChange={setWanted} />
        <fieldset className="new-instance-part">
          <legend>{say("new-instance.play")}</legend>
          <Tiles>
            <Tile group="play" name={say("instances.vanilla")} checked={!isModded} onChange={() => setWantsMods(false)}>
              {say("new-instance.play.vanilla")}
            </Tile>
            <Tile
              group="play"
              name={say("new-instance.modded")}
              checked={isModded}
              isOut={!canBeModded}
              onChange={() => setWantsMods(true)}
            >
              {version &&
                (isWaiting
                  ? say("new-instance.modded.asking", { version: version.id })
                  : canBeModded
                    ? say("new-instance.modded.line")
                    : fabric.asking || fabric.problem
                      ? say("new-instance.modded.not-known")
                      : say("new-instance.modded.not-for", { version: version.id }))}
            </Tile>
          </Tiles>
          <div className="versions-news">
            <p role="status" ref={news} tabIndex={-1}>
              {version && newsOfFabric(fabric, version.id)}
            </p>
            {/* When Mojang gave no answer either, the button at the top asks both. */}
            {fabric.problem && !versions.problem && (
              <Button
                onClick={() => {
                  // The button goes away, and the answer comes in the line.
                  news.current?.focus();
                  fabric.askAgain();
                }}
              >
                {say("versions.try-again")}
              </Button>
            )}
          </div>
        </fieldset>
        {isModded && <Problem>{noPresets}</Problem>}
        {isModded && presets && presets.all.length > 0 && (
          <PresetChoice
            presets={presets.all}
            value={preset}
            onChange={(chosen) => {
              // It sends no event of a change.
              setProblem("");
              setWantedPreset(chosen);
            }}
            found={found}
          />
        )}
        {/* Enter in a field creates the instance, and Enter in the search for a version does not. */}
        <form
          id="new-instance"
          onSubmit={(event) => {
            event.preventDefault();
            void create();
          }}
        >
          <label className="new-instance-name">
            {say("new-instance.name")}
            <input
              type="text"
              value={name}
              spellCheck={false}
              autoComplete="off"
              onChange={(event) => setTypedName(event.target.value)}
            />
          </label>
          <MoreOptions
            rows
            hint={say(isModded ? "new-instance.more.fabric" : "new-instance.more")}
            changed={ownFolder !== null || memoryMb !== null || loader !== loaders?.usual}
          >
            {loader !== undefined && (
              <LoaderRow
                value={loader}
                versions={loaders}
                onChange={(version) => {
                  setProblem("");
                  setWantedLoader(version);
                }}
              />
            )}
            <MemoryRow of="newInstance" value={memoryMb} ofThePreset={preset?.java.memoryMb} onChange={(to, isUsual) => setMemoryMb(isUsual ? null : to)} />
            <Row
              name={<label htmlFor={FOLDER}>{say("new-instance.folder")}</label>}
              line={<span id={ABOUT_THE_FOLDER}>{say("new-instance.folder.line")}</span>}
            >
              <input
                id={FOLDER}
                className="new-instance-folder"
                type="text"
                value={typedFolder ?? usualFolder}
                spellCheck={false}
                autoComplete="off"
                aria-describedby={ABOUT_THE_FOLDER}
                onChange={(event) => setTypedFolder(event.target.value)}
                // Left empty, it is the usual one again.
                onBlur={() => setTypedFolder(typedFolder || undefined)}
              />
            </Row>
          </MoreOptions>
        </form>
      </div>
      <FormFoot line={version && whatComes(version.id, isModded, mods)}>
        <ButtonLink href={INSTANCES} onClick={openHere}>
          {say("new-instance.cancel")}
        </ButtonLink>
        <Button primary type="submit" form="new-instance" aria-disabled={isCreating || isWaiting}>
          {say("new-instance.create")}
        </Button>
      </FormFoot>
    </>
  );
}

/** What is downloaded for it. */
function whatComes(version: string, isModded: boolean, mods: number): string {
  if (!isModded) return say("new-instance.download", { version });
  return mods > 0 ? say("new-instance.download.mods", { version, count: mods }) : say("new-instance.download.fabric", { version });
}

/** The name of the folder that an instance of this name gets, as far as the player does not choose it. */
function useFolder(name: string): string {
  const [folder, setFolder] = useState("");
  useEffect(() => {
    let active = true;
    void commands.instanceFolder(name).then((free) => {
      // Create says why, when there is something to say.
      if (active) setFolder(free.status === "ok" ? free.data : "");
    });
    return () => {
      active = false;
    };
  }, [name]);
  return folder;
}
