import type { Ref } from "react";
import { Icon } from "./Icon";
import "./search.css";

interface Props {
  /** Its name, which stands in it while it is empty. */
  label: string;
  typed: string;
  onType: (typed: string) => void;
  ref?: Ref<HTMLInputElement>;
}

/** The field that searches a list. */
export function Search({ label, typed, onType, ref }: Props) {
  return (
    <label className="search">
      <Icon size={16}>
        <circle cx="11" cy="11" r="7" />
        <path d="m20 20-3.5-3.5" />
      </Icon>
      <input
        ref={ref}
        type="search"
        aria-label={label}
        placeholder={label}
        value={typed}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => onType(event.target.value)}
      />
    </label>
  );
}
