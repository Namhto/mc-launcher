import { type Ref, useEffect, useRef, useState } from "react";
import { commands, type GameVersions } from "../core/bindings";
import { Button, ButtonLink } from "../parts/Button";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { Tile, Tiles } from "../parts/Tile";
import { MemoryLine } from "../settings/Memory";
import { openHere } from "../shell/openHere";
import { addressOf, goTo } from "../shell/route";
import { ScreenHead } from "../shell/ScreenHead";
import { ABOUT } from "../shell/screens";
import { day } from "../text/day";
import { say } from "../text/say";
import "./newInstance.css";
import { useVersions } from "./useVersions";
import { VersionChoice } from "./VersionChoice";

const INSTANCES = addressOf("instances");

/** What there is to say about the list of versions. Nothing while all is as it should be. */
function news({ versions, problem, asking, askedAgain }: ReturnType<typeof useVersions>) {
  if (asking) return say("versions.asking");
  // Without any list it is a problem, and stands at the top.
  if (problem) return versions && `${problem.message} ${say("versions.updated", { day: day(versions.updated) })}`;
  return askedAgain && say("versions.up-to-date");
}

/** Where an instance begins. Every answer is there already, once the versions are known. */
export function NewInstance({ heading }: { heading: Ref<HTMLHeadingElement> }) {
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
      {versions && <Choices versions={versions} />}
    </>
  );
}

/** The choices of the player. A story that brings another one adds it here. */
function Choices({ versions }: { versions: GameVersions }) {
  /** Nothing means the latest release, also when a newer list names another one. */
  const [wanted, setWanted] = useState<string>();
  // A newer list may not have it any more.
  const chosen = versions.versions.find(({ id }) => id === wanted);
  const version = chosen ?? versions.versions.find(({ id }) => id === versions.latest);

  /** Nothing until the player types: then the name goes with the version. */
  const [typedName, setTypedName] = useState<string>();
  const name = typedName ?? (version ? say("new-instance.name.vanilla", { version: version.id }) : "");
  const [typedFolder, setTypedFolder] = useState<string>();
  const usualFolder = useFolder(name);
  const ownFolder = typedFolder && typedFolder !== usualFolder ? typedFolder : null;

  /** Nothing while it is the usual one. */
  const [memoryMb, setMemoryMb] = useState<number | null>(null);

  const [isCreating, setIsCreating] = useState(false);
  const [problem, setProblem] = useState("");
  const isOpen = useRef(true);
  useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);

  const create = async () => {
    if (!version || isCreating) return;
    setIsCreating(true);
    setProblem("");
    const game = { version: version.id, type: version.kind };
    const answer = await commands.createInstance({ name, game, folder: ownFolder, memoryMb });
    // The player may have gone elsewhere meanwhile, and stays there.
    if (!isOpen.current) return;
    if (answer.status === "ok") {
      goTo("instances");
      return;
    }
    setProblem(answer.error.message);
    setIsCreating(false);
  };

  return (
    <>
      <Problem toView>{problem}</Problem>
      {/* What was refused is over with the next change. */}
      <div className="new-instance-columns" onChange={() => setProblem("")}>
        <div>
          <VersionChoice versions={versions} value={chosen?.id} onChange={setWanted} />
          <fieldset className="new-instance-part">
            <legend>{say("new-instance.play")}</legend>
            <Tiles>
              {/* The way with mods comes beside it (E7-2). */}
              <Tile group="play" name={say("instances.vanilla")} checked onChange={() => undefined}>
                {say("new-instance.play.vanilla")}
              </Tile>
            </Tiles>
          </fieldset>
        </div>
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
          <MoreOptions hint={say("new-instance.more")} changed={ownFolder !== null || memoryMb !== null}>
            <MemoryLine
              of="newInstance"
              value={memoryMb}
              onChange={(to, isUsual) => setMemoryMb(isUsual ? null : to)}
            />
            <label className="new-instance-folder">
              {say("new-instance.folder")}
              <input
                type="text"
                value={typedFolder ?? usualFolder}
                spellCheck={false}
                autoComplete="off"
                onChange={(event) => setTypedFolder(event.target.value)}
                // Left empty, it is the usual one again.
                onBlur={() => setTypedFolder(typedFolder || undefined)}
              />
            </label>
            <p>{say("new-instance.folder.line")}</p>
          </MoreOptions>
          <p>{say("new-instance.gets")}</p>
        </form>
      </div>
      <div className="new-instance-foot">
        <p>{version && say("new-instance.download", { version: version.id })}</p>
        <ButtonLink href={INSTANCES} onClick={openHere}>
          {say("new-instance.cancel")}
        </ButtonLink>
        <Button primary type="submit" form="new-instance" aria-disabled={isCreating}>
          {say("new-instance.create")}
        </Button>
      </div>
    </>
  );
}

/** The name of the folder that an instance of this name gets, as far as the player does not choose it. */
function useFolder(name: string): string {
  const [folder, setFolder] = useState("");
  useEffect(() => {
    let active = true;
    void commands.instanceFolder(name).then((free) => {
      if (active) setFolder(free);
    });
    return () => {
      active = false;
    };
  }, [name]);
  return folder;
}
