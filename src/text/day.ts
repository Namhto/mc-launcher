/**
 * A day as the mockups write it, "17 Dec 2026". It has a word in it, so it is in the language of the texts
 * and not in that of the computer.
 */
export function dayFormat(timeZone?: string): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone });
}

const HERE = dayFormat();

/** The day of a moment given in seconds since 1970, where this computer is. */
export function day(seconds: number, format: Intl.DateTimeFormat = HERE): string {
  return format.format(new Date(seconds * 1000));
}
