import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { pasteOnOneLine } from "./pasteOnOneLine";
import { Row } from "./Rows";
import "./textRow.css";

interface Props {
  name: string;
  /** What there is to know about it, below the name. */
  line?: string;
  /** For the options of a program, which come as they are pasted. */
  isCode?: boolean;
  value: string;
  onChange: (value: string) => void;
}

/** A row with a text to change. It is saved when the player leaves the field or the screen, or presses Enter. */
export function TextRow({ name, line, isCode = false, value, onChange }: Props) {
  /** Nothing while the player does not type. */
  const [typed, setTyped] = useState<string>();
  const save = () => {
    if (typed !== undefined && typed.trim() !== value) onChange(typed.trim());
    setTyped(undefined);
  };
  // The way back through the history takes the field away without leaving it first.
  const atTheEnd = useRef(save);
  useEffect(() => {
    atTheEnd.current = save;
  });
  useEffect(() => () => atTheEnd.current(), []);
  const id = useId();
  return (
    <Row name={<label htmlFor={id}>{name}</label>} line={line}>
      <input
        id={id}
        className={isCode ? "text-row text-row-code" : "text-row"}
        type="text"
        value={typed ?? value}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => setTyped(event.target.value)}
        onPaste={isCode ? (event) => pasteOnOneLine(event, setTyped) : undefined}
        onBlur={save}
        onKeyDown={(event: KeyboardEvent) => {
          if (event.key === "Enter") save();
        }}
      />
    </Row>
  );
}
