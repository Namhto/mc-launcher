import { useEffect, useState } from "react";
import { commands } from "../core/bindings";
import { Detail } from "../parts/Detail";
import { Dropdown } from "../parts/Dropdown";
import { MemoryRow } from "../parts/Memory";
import { MoreOptions } from "../parts/MoreOptions";
import { Problem } from "../parts/Problem";
import { Group, Row } from "../parts/Rows";
import { Switch } from "../parts/Switch";
import { say } from "../text/say";
import { About } from "./About";
import { Diagnostics } from "./Diagnostics";
import { LauncherLog } from "./LauncherLog";
import "./settings.css";
import { useSettings } from "./useSettings";

const GAME_STARTS = "game-starts";

/** What holds for the launcher as a whole. A story that brings such a setting adds it here. */
export function Settings() {
  const { settings, problem, change } = useSettings();
  const [folder, setFolder] = useState("");

  useEffect(() => {
    void commands.dataFolder().then(setFolder);
  }, []);

  return (
    <>
      <Problem>{problem}</Problem>
      <Group title={say("settings.general")}>
        {settings && (
          <Row name={<span id={GAME_STARTS}>{say("settings.game-starts")}</span>}>
            <Dropdown
              labelledBy={GAME_STARTS}
              options={{
                keepOpen: say("settings.game-starts.keep-open"),
                minimise: say("settings.game-starts.minimise"),
                close: say("settings.game-starts.close"),
              }}
              value={settings.whenGameStarts}
              onChange={(data) => change({ type: "whenGameStarts", data })}
            />
          </Row>
        )}
      </Group>
      <Group title={say("settings.game-defaults")} hint={say("settings.game-defaults.line")}>
        {settings && (
          <MemoryRow of="launcher" value={settings.java.memoryMb} onChange={(data) => change({ type: "memory", data })} />
        )}
      </Group>
      <Group title={say("settings.help")}>
        <Diagnostics />
        <LauncherLog />
      </Group>
      <MoreOptions rows hint={say("settings.more-options")} changed={settings?.searchWorldNames === false}>
        {settings && (
          <Row name={say("settings.search-worlds")} line={say("settings.search-worlds.line")}>
            <Switch
              label={say("settings.search-worlds")}
              isOn={settings.searchWorldNames}
              onChange={(data) => change({ type: "searchWorldNames", data })}
            />
          </Row>
        )}
        <Detail name={say("settings.data-folder")} value={folder} />
      </MoreOptions>
      <About />
    </>
  );
}
