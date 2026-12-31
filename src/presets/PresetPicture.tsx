import type { PresetSeen } from "../core/bindings";
import { Icon } from "../parts/Icon";
import { ModPicture } from "../parts/ModLooks";
import { ABOUT } from "../shell/screens";
import { hasJava } from "./PresetJava";
import "./presetPicture.css";
import { entriesOn, keyOf, SHELVES } from "./shelves";

/** The picture of a preset, made of its first four mods or packs. It is decoration: the line below the name says what is in it. */
export function PresetPicture({ preset }: { preset: PresetSeen }) {
  const entries = SHELVES.flatMap((shelf) => entriesOn(shelf, preset)).slice(0, 4);
  if (entries.length > 0) {
    return (
      <span className={entries.length > 1 ? "preset-picture preset-picture-parts" : "preset-picture"} aria-hidden="true">
        {entries.map((entry) => (
          <ModPicture key={keyOf(entry)} of={{ project: entry.project }} />
        ))}
      </span>
    );
  }
  return hasJava(preset.java) ? (
    <span className="preset-picture preset-picture-java" aria-hidden="true">
      <Icon size={22}>
        <rect x="6" y="6" width="12" height="12" rx="1" />
        <path d="M10 10h4v4h-4ZM9 6V3M15 6V3M9 21v-3M15 21v-3M6 9H3M6 15H3M21 9h-3M21 15h-3" />
      </Icon>
    </span>
  ) : (
    <span className="preset-picture preset-picture-empty" aria-hidden="true">
      <Icon size={20}>{ABOUT.presets.drawing}</Icon>
    </span>
  );
}
