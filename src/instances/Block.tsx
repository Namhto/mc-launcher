import type { Colour } from "../core/bindings";
import "./block.css";

interface Props {
  /** Nothing while it is not known. Then only the room for the picture is there. */
  colour: Colour | undefined;
  size?: number;
}

/** The picture of an instance: a block of earth with something growing on it. It is decoration. */
export function Block({ colour, size = 44 }: Props) {
  return (
    <svg
      className={`block block-${colour ?? "unknown"}`}
      width={size}
      height={size}
      viewBox="0 0 8 8"
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      <rect className="block-side" width="8" height="8" />
      <path className="block-top" d="M0 0h8v3H6v2H5V3H3v1H1V3H0Z" />
      <path className="block-dots" d="M2 5h1v1H2ZM4 6h1v1H4ZM6 6h1v1H6Z" />
    </svg>
  );
}
