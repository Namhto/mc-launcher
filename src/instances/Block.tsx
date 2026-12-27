import "./block.css";

/** How many colours there are in block.css. */
const COLOURS = 7;

/** The colour of an instance. It goes with the name of the folder, so it is the same after each start. */
function colourOf(id: string): number {
  let sum = 0;
  for (const sign of id) sum = (sum * 31 + sign.codePointAt(0)!) % 1_000_003;
  return (sum % COLOURS) + 1;
}

/** The picture of an instance: a block of earth with something growing on it. It is decoration. */
export function Block({ id, size = 44 }: { id: string; size?: number }) {
  return (
    <svg
      className={`block block-${colourOf(id)}`}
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
