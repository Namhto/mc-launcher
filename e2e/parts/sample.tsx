import { useState } from "react";
import { createRoot } from "react-dom/client";
import { Button } from "../../src/parts/Button";
import { Detail } from "../../src/parts/Detail";
import { MoreMenu } from "../../src/parts/MoreMenu";
import { MoreOptions } from "../../src/parts/MoreOptions";

/** What was chosen, for the test to read. */
const chosen: string[] = [];
Object.assign(window, { chosen });
const action = (name: string) => ({ name, onChoose: () => chosen.push(name) });

const FOLDER =
  "C:\\Users\\Player\\AppData\\Local\\io.github.namhto.mc-launcher-data\\instances\\fabric-performance";

/** A made-up screen that uses the shared parts as the mockups do: a tab row, a list, a section. */
function Sample() {
  const [versions, setVersions] = useState(false);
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
    </div>
  );
}

// In the place of the screen that is open, beside the real sidebar.
const main = document.querySelector("main")!;
for (const part of main.children) (part as HTMLElement).style.display = "none";
createRoot(main.appendChild(document.createElement("div"))).render(<Sample />);
