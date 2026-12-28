import { type ReactNode, useLayoutEffect, useRef } from "react";
import "./problem.css";

/**
 * Says what went wrong, in the words of the core. It stays on the screen while there is nothing to
 * say and cannot be seen then, so that a screen reader hears what appears in it. With `toView` the window
 * scrolls to it, because the button that it answers can be far away.
 */
export function Problem({ children, toView = false }: { children: ReactNode; toView?: boolean }) {
  const place = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (toView && children) place.current?.scrollIntoView({ block: "nearest" });
  }, [toView, children]);
  return (
    <div ref={place} role="alert" className="problem">
      {children && <span>{children}</span>}
    </div>
  );
}
