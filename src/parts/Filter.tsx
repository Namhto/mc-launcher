import "./filter.css";

interface Props<T extends string> {
  /** What the row is for, for whoever does not see it. */
  label: string;
  /** Each button, with its name. */
  choices: readonly (readonly [T, string])[];
  isPressed: (choice: T) => boolean;
  onPress: (choice: T) => void;
}

/** The row of buttons that chooses what a list shows. */
export function Filter<T extends string>({ label, choices, isPressed, onPress }: Props<T>) {
  return (
    <div role="group" aria-label={label} className="filter">
      {choices.map(([choice, name]) => (
        <button key={choice} type="button" aria-pressed={isPressed(choice)} onClick={() => onPress(choice)}>
          {name}
        </button>
      ))}
    </div>
  );
}
