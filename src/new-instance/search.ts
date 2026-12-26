const DIGIT = /\d/;
const LETTER = /\p{L}/u;

/**
 * Whether a player who types this means the version. What they type has to begin where a number or a word
 * of its name begins, so that "1.8" finds 1.8.9 and not 1.21.8.
 */
export function fits(id: string, typed: string): boolean {
  const name = id.toLowerCase();
  const wanted = typed.trim().toLowerCase();
  if (wanted === "") return true;
  for (let at = name.indexOf(wanted); at >= 0; at = name.indexOf(wanted, at + 1)) {
    const [before, first] = [name[at - 1] ?? "", wanted[0]!];
    const inside = [DIGIT, LETTER].some((kind) => kind.test(before) && kind.test(first));
    if (!inside) return true;
  }
  return false;
}
