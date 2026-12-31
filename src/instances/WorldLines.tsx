import type { World } from "../core/bindings";
import { say } from "../text/say";
import { savedInWords } from "./worldsInWords";

/** What there is to know about a world below its name: its folder when another one has the same name, the version that saved it, and what is wrong with it. */
export function WorldLines({ world: { shownFolder, savedIn, fault }, isShared }: { world: World; isShared: boolean }) {
  return (
    <>
      {isShared && <span className="mods-line">{say("instance-worlds.folder", { name: shownFolder })}</span>}
      {savedIn && <span className={savedIn.age === "newer" ? "mods-line packs-fault" : "mods-line"}>{savedInWords(savedIn)}</span>}
      {fault && <span className="mods-line packs-fault">{say(fault === "damaged" ? "instance-worlds.damaged" : "instance-worlds.closed")}</span>}
    </>
  );
}
