/** The play mark of the app icon, src-tauri/icons/icon.svg. */
export function Mark({ size }: { size: number }) {
  return (
    <svg aria-hidden="true" className="mark" width={size} height={size} viewBox="64 64 896 896">
      <rect x="64" y="64" width="896" height="896" rx="160" />
      <path d="M400 304 L736 512 L400 720 Z" />
    </svg>
  );
}
