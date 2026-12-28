/** The front of the player's head as the core read it from the skin: 8 rows of 8 colours. */
export function Face({ colours, size = 32 }: { colours: string[]; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 8 8" shapeRendering="crispEdges" aria-hidden="true">
      {colours.map((colour, at) => (
        <rect key={at} x={at % 8} y={Math.floor(at / 8)} width="1" height="1" fill={colour} />
      ))}
    </svg>
  );
}
