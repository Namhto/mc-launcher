import type { ReactNode } from "react";

interface Props {
  /** Width and height in pixels. */
  size: number;
  strokeWidth?: number;
  /** The lines, drawn on a field of 24 by 24. */
  children: ReactNode;
}

/** A line drawing in the colour of the text around it. It is decoration: words say the same. */
export function Icon({ size, strokeWidth = 2, children }: Props) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}
