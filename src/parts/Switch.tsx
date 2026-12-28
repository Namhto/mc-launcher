import "./switch.css";

interface Props {
  /** What it switches. */
  label: string;
  isOn: boolean;
  onChange: (isOn: boolean) => void;
}

/** Turns something on and off. */
export function Switch({ label, isOn, onChange }: Props) {
  return (
    <button type="button" role="switch" aria-checked={isOn} aria-label={label} className="switch" onClick={() => onChange(!isOn)}>
      <span>
        <span />
      </span>
    </button>
  );
}
