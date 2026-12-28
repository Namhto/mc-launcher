import { useEffect, useState } from "react";
import { say } from "../../text/say";
import { camp } from "./camp";
import "./egg.css";
import { fishing } from "./fishing";
import { moon } from "./moon";
import { GRID, paths, type Picture } from "./picture";
import { plane } from "./plane";

/** A new picture is one more of these, and nothing else changes. */
export const PICTURES: Picture[] = [camp, moon, fishing, plane];

/** The one that was there last. */
let before: Picture | undefined;

function another(): Picture {
  const others = PICTURES.filter((picture) => picture !== before);
  return others[Math.floor(Math.random() * others.length)]!;
}

const LAYERS = ["always", "dark", "light"] as const;

/** Something for whoever gives Settings a wide window. The style sheet hides it in any other. */
export function EasterEgg() {
  const [picture] = useState(another);
  useEffect(() => {
    before = picture;
  }, [picture]);

  const { left, bottom } = picture.words;
  return (
    <div className="egg" aria-hidden="true">
      <div className="egg-picture">
        <svg viewBox={`0 0 ${GRID.width} ${GRID.height}`} shapeRendering="crispEdges">
          {LAYERS.map((layer) => (
            <g key={layer} className={`egg-${layer}`}>
              {paths(picture[layer] ?? "").map(([role, path]) => (
                <path key={role} d={path} style={{ fill: `var(--egg-${role})` }} />
              ))}
            </g>
          ))}
        </svg>
        <p style={{ left: `${(left / GRID.width) * 100}%`, bottom: `${(bottom / GRID.height) * 100}%` }}>{say("settings.egg")}</p>
      </div>
    </div>
  );
}
