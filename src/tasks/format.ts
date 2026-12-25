import type { Task } from "../core/bindings";
import { say } from "../text/say";

const SIZE = ["size.kb", "size.mb", "size.gb"] as const;
const SIZE_OF = ["size.of-kb", "size.of-mb", "size.of-gb"] as const;
const KB = 1024;

/** The largest unit that these bytes fill at least once: 0 for KB, 1 for MB, 2 for GB. */
function unitOf(bytes: number): 0 | 1 | 2 {
  if (bytes >= KB ** 3) return 2;
  if (bytes >= KB ** 2) return 1;
  return 0;
}

/** Cut off, not rounded, so that a download never shows more than it has. */
function inUnit(bytes: number, unit: number): string {
  const tenths = Math.floor((bytes / KB ** (unit + 1)) * 10) / 10;
  return tenths > 0 && tenths < 10 ? tenths.toFixed(1) : String(Math.floor(tenths));
}

/** "1.4 GB", "239 MB", "0.5 KB". */
export function size(bytes: number): string {
  const unit = unitOf(bytes);
  return say(SIZE[unit], { size: inUnit(bytes, unit) });
}

/** "148 of 239 MB": both numbers in the unit of the whole. */
export function sizes(done: number, total: number): string {
  const unit = unitOf(total);
  return say(SIZE_OF[unit], {
    done: inUnit(Math.min(done, total), unit),
    total: inUnit(total, unit),
  });
}

/** How far a running task is: "62% · 148 of 239 MB", or as much of that as is known. */
export function progress(task: Task): string {
  const { percent, doneBytes: done, totalBytes: total } = task;
  const parts: string[] = [];
  if (percent != null) parts.push(say("size.percent", { percent }));
  if (done != null && total != null && total > 0) parts.push(sizes(done, total));
  else if (done != null && done > 0) parts.push(size(done));
  return parts.join(" · ");
}

/**
 * How a language writes a time of day in its short form, for example "14:20" in French and "2:20 PM"
 * in American English. Without a language it is the one of this computer.
 */
export function timeOfDay(language?: string, timeZone?: string): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(language, { timeStyle: "short", timeZone });
}

const HERE = timeOfDay();

/** The time of day of a moment given in seconds since 1970, the way this computer writes it. */
export function clock(seconds: number, format: Intl.DateTimeFormat = HERE): string {
  return format.format(new Date(seconds * 1000));
}
