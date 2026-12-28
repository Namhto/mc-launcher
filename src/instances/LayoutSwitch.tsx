import type { ReactNode } from "react";
import type { Layout } from "../core/bindings";
import { say } from "../text/say";
import "./layoutSwitch.css";

/** The chosen one is filled, so that it can be told without colour. */
const DRAWINGS: Record<Layout, ReactNode> = {
  cards: (
    <>
      <rect x="4" y="4" width="6.5" height="6.5" rx="1" />
      <rect x="13.5" y="4" width="6.5" height="6.5" rx="1" />
      <rect x="4" y="13.5" width="6.5" height="6.5" rx="1" />
      <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1" />
    </>
  ),
  list: (
    <>
      <rect x="3.5" y="4" width="17" height="3.6" rx="1" />
      <rect x="3.5" y="10.2" width="17" height="3.6" rx="1" />
      <rect x="3.5" y="16.4" width="17" height="3.6" rx="1" />
    </>
  ),
};

/** Chooses between cards and a list. */
export function LayoutSwitch({ value, onChange }: { value: Layout; onChange: (value: Layout) => void }) {
  const names: Record<Layout, string> = { cards: say("instances.cards"), list: say("instances.list") };
  return (
    <div role="group" aria-label={say("instances.layout")} className="layout-switch">
      {(["cards", "list"] as const).map((layout) => (
        <button
          key={layout}
          type="button"
          aria-label={names[layout]}
          title={names[layout]}
          aria-pressed={layout === value}
          onClick={() => onChange(layout)}
        >
          <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
            {DRAWINGS[layout]}
          </svg>
        </button>
      ))}
    </div>
  );
}
