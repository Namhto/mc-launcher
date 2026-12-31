import { useEffect, useState } from "react";
import { commands, USUAL_BACKUPS } from "../core/bindings";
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
const KEPT_BACKUPS = "kept-backups";

/** How many backups of a world the player can choose to keep, beside all of them. */
const NUMBERS = [3, 5, 10, 20];

const ALL = "all";

/** The numbers to choose from. A file can name another one, which is there as well then. */
function keptBackups(now: number | null): Map<string, string> {
  const numbers = [...new Set([...NUMBERS, ...(now === null ? [] : [now])])].sort((one, other) => one - other);
  return new Map([...numbers.map((number): [string, string] => [String(number), String(number)]), [ALL, say("settings.kept-backups.all")]]);
}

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
      <MoreOptions rows hint={say("settings.more-options")} changed={settings !== undefined && (!settings.searchWorldNames || settings.keptBackups !== USUAL_BACKUPS)}>
        {settings && (
          <Row name={say("settings.search-worlds")} line={say("settings.search-worlds.line")}>
            <Switch
              label={say("settings.search-worlds")}
              isOn={settings.searchWorldNames}
              onChange={(data) => change({ type: "searchWorldNames", data })}
            />
          </Row>
        )}
        {settings && (
          <Row name={<span id={KEPT_BACKUPS}>{say("settings.kept-backups")}</span>} line={say("settings.kept-backups.line")}>
            <Dropdown
              labelledBy={KEPT_BACKUPS}
              options={keptBackups(settings.keptBackups)}
              value={String(settings.keptBackups ?? ALL)}
              onChange={(data) => change({ type: "keptBackups", data: data === ALL ? null : Number(data) })}
            />
          </Row>
        )}
        <Detail name={say("settings.data-folder")} value={folder} />
      </MoreOptions>
      <About />
    </>
  );
}
