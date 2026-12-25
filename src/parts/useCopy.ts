import { useRef, useState } from "react";
import { say } from "../text/say";

/** Takes away what the copy before this one said: the clipboard holds one text at a time. */
let forgetLast = () => {};

/**
 * Puts a text on the clipboard. `said` tells how that went, and belongs into an element with the role
 * "status".
 */
export function useCopy(text: () => string | Promise<string>) {
  const [said, setSaid] = useState("");
  const copying = useRef(false);

  const copy = async () => {
    if (copying.current) return;
    copying.current = true;
    // A screen reader says a line again only when it was gone in between.
    forgetLast();
    forgetLast = () => setSaid("");
    setSaid("");
    try {
      await navigator.clipboard.writeText(await text());
      setSaid(say("copy.done"));
    } catch {
      setSaid(say("copy.failed"));
    }
    copying.current = false;
  };

  return { copy: () => void copy(), said };
}
