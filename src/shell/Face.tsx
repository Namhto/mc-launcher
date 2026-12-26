/** The front of the player's head as the core read it from the skin: 8 rows of 8 colours. */
export function Face({ colours }: { colours: string[] }) {
  return (
    <svg width="32" height="32" viewBox="0 0 8 8" shapeRendering="crispEdges" aria-hidden="true">
      {colours.map((colour, at) => (
        <rect key={at} x={at % 8} y={Math.floor(at / 8)} width="1" height="1" fill={colour} />
      ))}
    </svg>
  );
}
