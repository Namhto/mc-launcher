/** The violet block of the app icon, src-tauri/icons/icon.svg. */
export function Mark({ size }: { size: number }) {
  return (
    <svg
      aria-hidden="true"
      className="mark"
      width={size}
      height={size}
      viewBox="0 0 8 8"
      shapeRendering="crispEdges"
    >
      <rect width="8" height="8" />
      <path d="M0 0h8v3H6v2H5V3H3v1H1V3H0Z" />
    </svg>
  );
}
