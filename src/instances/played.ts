import { shortDay } from "../text/day";
import { say } from "../text/say";

/** How many midnights lie between two moments, where this computer is. */
function nightsBetween(before: Date, after: Date): number {
  const midnight = (moment: Date) => Date.UTC(moment.getFullYear(), moment.getMonth(), moment.getDate());
  return (midnight(after) - midnight(before)) / (24 * 60 * 60 * 1000);
}

/** When an instance was played last, given in seconds since 1970. The days of a week are counted. */
export function played(seconds: number, now = new Date()): string {
  const nights = nightsBetween(new Date(seconds * 1000), now);
  // No date can hold this moment.
  if (Number.isNaN(nights)) return say("instances.ready");
  // The clock may have been ahead.
  if (nights <= 0) return say("instances.played.today");
  if (nights === 1) return say("instances.played.yesterday");
  if (nights < 7) return say("instances.played.days", { count: nights });
  return say("instances.played.day", { day: shortDay(seconds, now) });
}
