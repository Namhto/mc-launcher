import english from "../../text/en/ui.json";

/** Names a text of text/en/ui.json. */
export type TextKey = keyof typeof english;

/** What stands for the names that a text has in braces. */
type Values = Record<string, string | number>;

/** One text, or one for each form in which the language counts. */
type Entry = string | Partial<Record<Intl.LDMLPluralRule, string>>;

const FORMS = new Intl.PluralRules("en");

/** The text to use for these values. The value `count` chooses between the forms of a text. */
function formOf(entry: Entry, values: Values): string | undefined {
  if (typeof entry === "string") return entry;
  return entry[FORMS.select(Number(values.count))] ?? entry.other;
}

/**
 * Puts the values in the place of their names. A value is put in as it is, also when it has braces of
 * its own. A name without a value, or a value without a name, is a mistake in the code: it goes to
 * the launcher log and makes a test fail, and the player still sees the rest of the text.
 */
export function putIn(text: string, values: Values): string {
  const used = new Set<string>();
  const filled = text.replace(/\{([^{}]+)\}/g, (inBraces, name: string) => {
    used.add(name);
    return String(values[name] ?? inBraces);
  });
  const wrong = [
    ...[...used].filter((name) => !(name in values)),
    ...Object.keys(values).filter((name) => !used.has(name)),
  ];
  if (wrong.length > 0) reportError(new Error(`${wrong.join(", ")} does not fit the text: ${text}`));
  return filled;
}

/** Words for the player: the text with this key, with its values in it. */
export function say(key: TextKey, values: Values = {}): string {
  return putIn(formOf(english[key], values) ?? key, values);
}
