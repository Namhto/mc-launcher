import { type RefObject, useEffect, useRef } from "react";

/**
 * Gives the keyboard to the title of the screen when the entry of a list that was just deleted is gone, because it
 * takes the keyboard with it. The answer is to be told which one it is.
 */
export function useGoneRow(entries: { id: string }[] | undefined, heading: RefObject<HTMLHeadingElement | null>) {
  const deleted = useRef<string>(undefined);
  useEffect(() => {
    if (!deleted.current || entries?.some(({ id }) => id === deleted.current)) return;
    deleted.current = undefined;
    // It may go much later, when the folder can be read again. By then the player may be elsewhere.
    if (document.activeElement === document.body) heading.current?.focus();
  }, [entries, heading]);
  return (id: string) => {
    deleted.current = id;
  };
}
