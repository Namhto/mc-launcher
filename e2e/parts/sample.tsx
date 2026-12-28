import { useState } from "react";
import { createRoot } from "react-dom/client";
import { Button } from "../../src/parts/Button";
import { Choice } from "../../src/parts/Choice";
import { Detail } from "../../src/parts/Detail";
import { Dropdown } from "../../src/parts/Dropdown";
import { MoreMenu } from "../../src/parts/MoreMenu";
import { MoreOptions } from "../../src/parts/MoreOptions";
import { Row } from "../../src/parts/Rows";

/** What was chosen, for the test to read. */
const chosen: string[] = [];
Object.assign(window, { chosen });
const action = (name: string) => ({ name, onChoose: () => chosen.push(name) });

const VERSIONS = Object.fromEntries(Array.from({ length: 20 }, (_, at) => [`v${at + 1}`, `Version ${at + 1}`]));
const SIZES = { usual: "As usual", full: "Full screen", long: "The size that the window had when the game was closed last" };

const FOLDER =
  "C:\\Users\\Player\\AppData\\Local\\io.github.namhto.mc-launcher-data\\instances\\fabric-performance";

/** A made-up screen that uses the shared parts as the mockups do: a tab row, a list, a section. */
function Sample() {
  const [versions, setVersions] = useState(false);
  const [version, setVersion] = useState("v1");
  const [size, setSize] = useState<keyof typeof SIZES>("usual");
  const mods = ["Sodium", "Iris"];
  return (
    <div id="sample" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div id="tabs" style={{ display: "flex", justifyContent: "end" }}>
        <MoreMenu
          tab
          groups={[
            [action("History"), action("Logs"), action("Find the broken mod")],
            [action("Move up to a new game version"), action("Duplicate"), action("Open folder")],
          ]}
          danger={[action("Delete")]}
        />
      </div>
      <div id="tools">
        <MoreMenu
          groups={[
            [action("Apply a preset"), action("Check for updates now")],
            [{ name: "Show versions", on: versions, onChange: setVersions }],
          ]}
        />
      </div>
      {/* A list that scrolls sideways would cut off a menu that lies inside it. */}
      <div style={{ overflowX: "auto" }}>
        <table style={{ width: "100%" }}>
          <thead>
            <tr>
              <th>Mod</th>
              {versions && <th>Version</th>}
              <th />
            </tr>
          </thead>
          <tbody>
            {mods.map((mod) => (
              <tr key={mod}>
                <td>{mod}</td>
                {versions && <td>1.2.3</td>}
                <td style={{ textAlign: "right" }}>
                  <MoreMenu of={mod} groups={[[action(`Details of ${mod}`)]]} danger={[action(`Remove ${mod}`)]} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <MoreOptions hint="Fabric Loader 0.20.1 · game settings from Fabric Performance · 4 GB memory" changed>
        <Button primary>Loader version</Button>
        <Detail name="Folder" value={FOLDER} />
      </MoreOptions>
      <div>
        <Button primary>Play</Button> <Button primary>Play</Button>
      </div>
      {/* At the right and in a part that cuts off what is beyond it, like a row of the settings. */}
      <div id="rows" style={{ width: 340, overflow: "hidden" }}>
        <Choice name="Game version" options={VERSIONS} value={version} onChange={setVersion} />
        <Choice name="Size of the window of the game when it starts" options={SIZES} value={size} onChange={setSize} />
      </div>
      <div id="setting">
        <Row name={<span id="picture">Size of the picture that the launcher shows of a world</span>}>
          <Dropdown labelledBy="picture" options={SIZES} value={size} onChange={setSize} />
        </Row>
      </div>
    </div>
  );
}

// In the place of the screen that is open, beside the real sidebar.
const main = document.querySelector("main")!;
for (const part of main.children) (part as HTMLElement).style.display = "none";
createRoot(main.appendChild(document.createElement("div"))).render(<Sample />);
