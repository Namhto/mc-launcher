/**
 * Keeps the menu of the browser (Back, Reload, Print) away, which has no place in the launcher.
 * Where text is typed it stays, because it holds Cut, Copy and Paste. The returned function stops
 * that.
 */
export function keepBrowserMenuAway(): () => void {
  const onMenu = (event: MouseEvent) => {
    const where = event.target;
    if (where instanceof Element && where.closest("input, textarea")) return;
    event.preventDefault();
  };
  document.addEventListener("contextmenu", onMenu);
  return () => document.removeEventListener("contextmenu", onMenu);
}
