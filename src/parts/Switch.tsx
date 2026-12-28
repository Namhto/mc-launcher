import "./switch.css";

interface Props {
  /** What it switches. */
  label: string;
  isOn: boolean;
  /** Something goes on that it has to wait for. It keeps the keyboard, and a press does nothing. */
  isWaiting?: boolean;
  /** What it waits for, in a sentence. */
  why?: string;
  onChange: (isOn: boolean) => void;
}

/** Turns something on and off. */
export function Switch({ label, isOn, isWaiting = false, why, onChange }: Props) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={isOn}
      aria-disabled={isWaiting || undefined}
      aria-label={label}
      title={why}
      className="switch"
      onClick={() => !isWaiting && onChange(!isOn)}
    >
      <span>
        <span />
      </span>
    </button>
  );
}
