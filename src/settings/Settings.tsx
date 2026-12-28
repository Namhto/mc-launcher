import { useEffect, useState } from "react";
import { commands, type SignIn } from "../core/bindings";
import { Choice } from "../parts/Choice";
import { Detail } from "../parts/Detail";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import "../parts/sections.css";
import { say } from "../text/say";
import { AccountSection, accountProblem } from "./AccountSection";
import { Diagnostics } from "./Diagnostics";
import { JavaRuntimes } from "./JavaRuntimes";
import { MemoryLine } from "../parts/Memory";
import "./settings.css";
import { useSettings } from "./useSettings";

/** What holds for the launcher as a whole. A story that brings such a setting adds it here. */
export function Settings({ signIn }: { signIn: SignIn | undefined }) {
  const { settings, problem, change } = useSettings();
  const [folder, setFolder] = useState("");
  const [stillSignedIn, setStillSignedIn] = useState("");

  useEffect(() => {
    void commands.dataFolder().then(setFolder);
  }, []);

  return (
    <>
      <Problem>{stillSignedIn || problem || accountProblem(signIn)}</Problem>
      <div className="settings-columns">
        <div>
          <section className="settings-section" aria-labelledby="general">
            <h2 id="general">{say("settings.general")}</h2>
            {settings && (
              <Choice
                name={say("settings.game-starts")}
                options={{
                  keepOpen: say("settings.game-starts.keep-open"),
                  minimise: say("settings.game-starts.minimise"),
                  close: say("settings.game-starts.close"),
                }}
                value={settings.whenGameStarts}
                onChange={(data) => {
                  // Old news, which would hide what comes of this change.
                  setStillSignedIn("");
                  change({ type: "whenGameStarts", data });
                }}
              />
            )}
          </section>
          <section className="settings-section" aria-labelledby="game-defaults">
            <h2 id="game-defaults">{say("settings.game-defaults")}</h2>
            <p>{say("settings.game-defaults.line")}</p>
            {settings && (
              <MemoryLine
                of="launcher"
                value={settings.java.memoryMb}
                onChange={(data) => {
                  setStillSignedIn("");
                  change({ type: "memory", data });
                }}
              />
            )}
          </section>
        </div>
        <div>
          <AccountSection signIn={signIn} onRefusal={setStillSignedIn} />
          <Diagnostics />
        </div>
      </div>
      <MoreOptions hint={say("settings.more-options")}>
        <div className="settings-more">
          <div>
            <Detail name={say("settings.data-folder")} value={folder} />
          </div>
          <JavaRuntimes />
        </div>
      </MoreOptions>
    </>
  );
}
