import type { ReactNode } from "react";
import "./formFoot.css";

interface Props {
  /** What the button costs: "Will download Minecraft 26.4.1 and the Java it needs." */
  line: ReactNode;
  /** The way out, and the one filled button that ends the form. */
  children: ReactNode;
}

/** The end of a form that makes something. It stays in view while the form scrolls behind it. */
export function FormFoot({ line, children }: Props) {
  return (
    <div className="form-foot">
      <p>{line}</p>
      {children}
    </div>
  );
}
