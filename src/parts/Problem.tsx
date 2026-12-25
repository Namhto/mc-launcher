import type { ReactNode } from "react";
import "./problem.css";

/**
 * Says what went wrong, in the words of the core. It stays on the screen while there is nothing to
 * say and cannot be seen then, so that a screen reader hears what appears in it.
 */
export function Problem({ children }: { children: ReactNode }) {
  return (
    <div role="alert" className="problem">
      {children}
    </div>
  );
}
