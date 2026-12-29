import type { ReactNode } from "react";
import { Icon } from "./Icon";
import "./outLink.css";

interface Props {
  /** What a screen reader says, where the words alone do not say what it leads to. It begins with them. */
  label?: string;
  onClick: () => void;
  children: ReactNode;
}

/** Leads out of the launcher, into the player's browser. The core opens it and knows the address. */
export function OutLink({ label, onClick, children }: Props) {
  return (
    <button type="button" role="link" className="out-link" aria-label={label} onClick={onClick}>
      <span>{children}</span>
      <Out />
    </button>
  );
}

const Out = () => (
  <Icon size={14}>
    <path d="M14 5h5v5M19 5l-8 8M10 6H6a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1v-4" />
  </Icon>
);

/** The same as a sign alone, beside the name of what has a page elsewhere. The label is its tooltip too. */
export const OutSign = ({ label, onClick }: { label: string; onClick: () => void }) => (
  <button type="button" role="link" className="out-link out-sign" aria-label={label} title={label} onClick={onClick}>
    <Out />
  </button>
);
