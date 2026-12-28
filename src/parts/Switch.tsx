import "./switch.css";

interface Props {
  /** What it switches. */
  label: string;
  isOn: boolean;
  /** Something goes on that it has to wait for. It keeps the keyboard, and a press does nothing. */
  isWaiting?: boolean;
  onChange: (isOn: boolean) => void;
}

/** Turns something on and off. */
export function Switch({ label, isOn, isWaiting = false, onChange }: Props) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={isOn}
      aria-disabled={isWaiting || undefined}
      aria-label={label}
      className="switch"
      onClick={() => !isWaiting && onChange(!isOn)}
    >
      <span>
        <span />
      </span>
    </button>
  );
}
