import { useRef, useState } from "react";
import { say } from "../text/say";

/** Takes away what the copy before this one said: the clipboard holds one text at a time. */
let forgetLast = () => {};

/**
 * Puts a text on the clipboard. `said` tells how that went, and belongs into an element with the role
 * "status". It is gone when `of`, the value that is copied, becomes another one.
 */
export function useCopy(text: () => string | Promise<string>, of = "") {
  const [last, setLast] = useState({ said: "", of });
  const setSaid = (said: string) => setLast({ said, of });
  const copying = useRef(false);

  const copy = async () => {
    if (copying.current) return;
    copying.current = true;
    // A screen reader says a line again only when it was gone in between.
    setSaid("");
    try {
      await navigator.clipboard.writeText(await text());
      forgetLast();
      forgetLast = () => setSaid("");
      setSaid(say("copy.done"));
    } catch {
      // The clipboard still holds the text of the copy before, so its line stays as well.
      const forgetEarlier = forgetLast;
      forgetLast = () => {
        forgetEarlier();
        setSaid("");
      };
      setSaid(say("copy.failed"));
    }
    copying.current = false;
  };

  return { copy: () => void copy(), said: last.of === of ? last.said : "" };
}
