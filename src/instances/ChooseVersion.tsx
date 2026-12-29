import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { problemInWords } from "../browse/InstallQuestion";
import { commands, type ModVersion, type VersionDoubts } from "../core/bindings";
import { findingInWords } from "../launch/findingInWords";
import { Dialog } from "../parts/Dialog";
import { StageTag } from "../parts/ModLooks";
import { useOnce } from "../parts/useOnce";
import { VersionRows } from "../parts/VersionRows";
import { whyNotBegun } from "../tasks/going";
import { say } from "../text/say";
import "./chooseVersion.css";

interface Props {
  /** The instance. */
  id: string;
  project: string;
  /** What the mod is called. */
  name: string;
  /** The player has chosen its version already. */
  isPinned: boolean;
  onClose: () => void;
  /** The number of the task that puts the version there. */
  onBegun: (task: number) => void;
}

/** Lets the player choose the version of a mod, and says why one may not work before it takes the place of the other. */
export function ChooseVersion({ id, project, name, isPinned, onClose, onBegun }: Props) {
  /** Nothing until Modrinth has answered. */
  const [versions, setVersions] = useState<ModVersion[]>();
  const [notAsked, setNotAsked] = useState("");
  const [tries, setTries] = useState(0);
  const [picked, setPicked] = useState<string>();
  const [doubts, setDoubts] = useState<VersionDoubts>();

  useEffect(() => {
    let active = true;
    void commands.modVersions(id, project).then((answer) => {
      if (!active) return;
      if (answer.status === "ok") setVersions(answer.data);
      else setNotAsked(answer.error.message);
    });
    return () => {
      active = false;
    };
  }, [id, project, tries]);

  // The one that is there, else the newest that is finished.
  const chosen =
    versions?.find((version) => version.id === picked) ??
    versions?.find(({ isThere }) => isThere) ??
    versions?.find(({ stage }) => stage === "release") ??
    versions?.[0];

  const begin = async (version: ModVersion, despite: boolean) => {
    const answer = await commands.chooseVersion(id, project, version.id, despite);
    if (answer.status === "ok" && answer.data.type === "task") onBegun(answer.data.data);
    return whyNotBegun(answer);
  };

  if (doubts && chosen) {
    return <Question name={name} version={chosen} doubts={doubts} onBegin={() => begin(chosen, true)} onClose={() => setDoubts(undefined)} />;
  }
  return (
    <Choice
      name={name}
      versions={versions}
      chosen={chosen}
      isPinned={isPinned}
      notAsked={notAsked}
      onTryAgain={() => {
        setNotAsked("");
        setTries((before) => before + 1);
      }}
      onChoose={setPicked}
      look={(version) => commands.versionDoubts(id, project, version.id)}
      onDoubts={setDoubts}
      onBegin={(version) => begin(version, false)}
      onClose={onClose}
    />
  );
}

/** What `useOnce` takes for an answer. Without a reason it is done. */
const answered = (why: string) => (why ? { status: "error" as const, error: { message: why } } : { status: "ok" as const });

interface ChoiceProps {
  name: string;
  versions: ModVersion[] | undefined;
  chosen: ModVersion | undefined;
  isPinned: boolean;
  /** Why nobody knows the versions. */
  notAsked: string;
  onTryAgain: () => void;
  onChoose: (id: string) => void;
  look: (version: ModVersion) => ReturnType<typeof commands.versionDoubts>;
  onDoubts: (doubts: VersionDoubts) => void;
  /** The answer is why it did not begin. */
  onBegin: (version: ModVersion) => Promise<string>;
  onClose: () => void;
}

function Choice({ name, versions, chosen, isPinned, notAsked, onTryAgain, onChoose, look, onDoubts, onBegin, onClose }: ChoiceProps) {
  const row = useRef<HTMLInputElement>(null);
  const place = useRef<HTMLDivElement>(null);
  /** Until the version is on its way the player can leave, and then it does not begin. */
  const [isLooking, setLooking] = useState(false);
  const isHere = useRef(false);
  const isAsking = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
      // The files that are on their way are of no use any more.
      if (isAsking.current) void commands.stopVersionDoubts();
    };
  }, []);

  // The list comes a moment after the dialog, and gets the keyboard then. Whoever has moved on is left alone.
  const hasList = versions !== undefined && versions.length > 0;
  useLayoutEffect(() => {
    const form = row.current?.form;
    const isAtTheStart = [...(form?.querySelectorAll("input, .dialog-actions button") ?? [])].includes(document.activeElement!);
    if (hasList && isAtTheStart) row.current!.focus();
  }, [hasList]);
  // Try again goes away when it is pressed.
  useLayoutEffect(() => {
    if (document.activeElement === document.body) place.current!.closest("form")!.querySelector<HTMLElement>(".dialog-actions button")!.focus();
  });


  const { problem, isBusy, run } = useOnce(async () => {
    if (!chosen!.isThere) {
      setLooking(true);
      isAsking.current = true;
      const answer = await look(chosen!);
      isAsking.current = false;
      if (!isHere.current) return answered("");
      setLooking(false);
      if (answer.status === "error") return answer;
      if (answer.data.problems.length + answer.data.findings.length > 0) {
        onDoubts(answer.data);
        return answered("");
      }
    }
    return answered(await onBegin(chosen!));
  }, () => {});

  const isNone = versions?.length === 0;
  const stays = chosen?.isThere ?? false;
  const action = notAsked ? say("browse.try-again") : say(stays ? "choose-version.stay" : "choose-version.do");
  const act = () => {
    if (notAsked) return onTryAgain();
    if (stays && isPinned) return onClose();
    void run();
  };
  return (
    <Dialog
      title={say("choose-version.title", { name })}
      action={notAsked || chosen ? action : undefined}
      cancel={isNone ? say("dialog.close") : undefined}
      problem={notAsked || problem}
      busy={isBusy && !isLooking ? say("task.starting") : ""}
      onAction={act}
      onClose={onClose}
    >
      {!isNone && <p>{say("choose-version.line")}</p>}
      <div ref={place} className="choose-version">
        {/* It stays, so that a screen reader hears what appears in it. */}
        <p role="status">{!versions && !notAsked ? say("choose-version.asking") : isNone && say("choose-version.none")}</p>
        {versions && versions.length > 0 && (
          <VersionRows
            name={say("choose-version.list")}
            chosen={row}
            versions={versions.map(({ id, version, stage, isThere, published }) => ({
              id,
              name: version,
              released: published,
              about: (
                <>
                  <StageTag stage={stage} /> {isThere && <span className="version-kind">{say("mods.installed")}</span>}
                </>
              ),
            }))}
            value={chosen?.id ?? ""}
            onChange={(id) => !isBusy && onChoose(id)}
          />
        )}
      </div>
      <p role="status">{isLooking && say("choose-version.looking")}</p>
    </Dialog>
  );
}

interface QuestionProps {
  name: string;
  version: ModVersion;
  doubts: VersionDoubts;
  onBegin: () => Promise<string>;
  /** Back to the versions. */
  onClose: () => void;
}

function Question({ name, version, doubts, onBegin, onClose }: QuestionProps) {
  const { problem, isBusy, run } = useOnce(async () => answered(await onBegin()), () => {});
  const lines = [...doubts.problems.map(problemInWords), ...doubts.findings.map(findingInWords)];
  return (
    <Dialog
      title={say("choose-version.ask.title", { name, version: version.version })}
      action={say("choose-version.ask.do")}
      cancel={say("instance-mods.choose")}
      problem={problem}
      busy={isBusy ? say("task.starting") : ""}
      onAction={() => void run()}
      onClose={onClose}
    >
      {[...new Set(lines)].map((line) => (
        <p key={line}>{line}</p>
      ))}
    </Dialog>
  );
}
