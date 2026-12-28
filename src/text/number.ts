const WHOLE = new Intl.NumberFormat("en");
const SHORT = new Intl.NumberFormat("en", { notation: "compact" });

/** A number as the mockups write it, "4,420", in the language of the texts and not in that of the computer. */
export const number = (value: number): string => WHOLE.format(value);

/** The same in short, for one that nobody counts: "307M", "2.4K". */
export const inShort = (value: number): string => (value < 1000 ? number(value) : SHORT.format(value));
