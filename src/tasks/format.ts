import type { Task } from "../core/bindings";

const UNITS = ["KB", "MB", "GB"] as const;
const KB = 1024;

/** The largest unit that these bytes fill at least once. */
function unitOf(bytes: number): number {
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
  return `${inUnit(bytes, unit)} ${UNITS[unit]}`;
}

/** "148 of 239 MB": both numbers in the unit of the whole. */
export function sizes(done: number, total: number): string {
  const unit = unitOf(total);
  return `${inUnit(Math.min(done, total), unit)} of ${inUnit(total, unit)} ${UNITS[unit]}`;
}

/** How far a running task is: "62% · 148 of 239 MB", or as much of that as is known. */
export function progress(task: Task): string {
  const { percent, doneBytes: done, totalBytes: total } = task;
  const parts: string[] = [];
  if (percent != null) parts.push(`${percent}%`);
  if (done != null && total != null && total > 0) parts.push(sizes(done, total));
  else if (done != null && done > 0) parts.push(size(done));
  return parts.join(" · ");
}

/**
 * How a language writes a time of day: "14:20" and "09:05" where the day has 24 hours, "2:20 PM"
 * and "9:05 AM" where it has twice 12. Without a language it is the one of this computer.
 */
export function timeOfDay(language?: string, timeZone?: string): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(language, { timeStyle: "short", timeZone });
}

const HERE = timeOfDay();

/** The time of day of a moment given in seconds since 1970, the way this computer writes it. */
export function clock(seconds: number, format: Intl.DateTimeFormat = HERE): string {
  return format.format(new Date(seconds * 1000));
}

/** "1 task", "2 tasks". */
export function count(tasks: number): string {
  return tasks === 1 ? "1 task" : `${tasks} tasks`;
}
