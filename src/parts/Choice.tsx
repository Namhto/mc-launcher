import "./choice.css";

interface Props<Value extends string> {
  /** What is chosen, in plain words: "When a game starts". */
  name: string;
  /** Each value and what the player reads for it, the usual one first. */
  options: Record<Value, string>;
  value: Value;
  onChange: (value: Value) => void;
}

/** A line of a settings screen with a few values to choose from. */
export function Choice<Value extends string>({ name, options, value, onChange }: Props<Value>) {
  return (
    <label className="choice">
      {name}
      <select value={value} onChange={(event) => onChange(event.target.value as Value)}>
        {(Object.keys(options) as Value[]).map((option) => (
          <option key={option} value={option}>
            {options[option]}
          </option>
        ))}
      </select>
    </label>
  );
}
