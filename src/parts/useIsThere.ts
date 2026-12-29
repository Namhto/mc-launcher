import { useCallback, useEffect, useRef } from "react";

/** Says later whether this part of the screen is still there, for work that can end after the player has left it. */
export function useIsThere(): () => boolean {
  const isThere = useRef(false);
  useEffect(() => {
    isThere.current = true;
    return () => {
      isThere.current = false;
    };
  }, []);
  return useCallback(() => isThere.current, []);
}
