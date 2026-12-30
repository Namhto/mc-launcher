import type { ClipboardEvent } from "react";

/**
 * For a field with Java options, which has one line: the page would put the lines of a pasted text together without a
 * space. The page does the rest itself.
 */
export function pasteOnOneLine(event: ClipboardEvent<HTMLInputElement>, onTyped: (value: string) => void) {
  const text = event.clipboardData.getData("text");
  if (!/[\r\n]/.test(text)) return;
  event.preventDefault();
  const input = event.currentTarget;
  // The sign at the end of a line says to a console that it goes on.
  const inOne = text.replace(/(\s[\\^`])?\s*[\r\n]+\s*/g, " ");
  input.setRangeText(inOne, input.selectionStart ?? 0, input.selectionEnd ?? 0, "end");
  onTyped(input.value);
}
