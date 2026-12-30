// When reminders come up. Times are wall-clock times ("2027-01-31T08:00"), so they sort and compare as
// text. The same rules live in packaging/android/Reminders.kt, for when the app isn't open.

import type { Pin, Remind, Repeat } from "./types";

export const REPEATS: [Repeat, string][] = [
  ["once", "Once"], ["daily", "Every day"], ["weekdays", "Monday to Friday"], ["weekly", "Every week"], ["monthly", "Every month"], ["yearly", "Every year"],
];

const two = (n: number) => String(n).padStart(2, "0");
export const wall = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`;
export function fromWall(s: string): Date {
  const [y, m, d, h, min] = s.split(/\D/).map(Number);
  return new Date(y, m - 1, d, h, min);
}

/** The nth time of a repeating reminder (0: the first). Counted from the start each time, so the 31st
 * stays the 31st after a short month. */
function nth(start: Date, repeat: Repeat, n: number): Date {
  const d = new Date(start);
  if (repeat === "daily" || repeat === "weekdays") d.setDate(d.getDate() + n);
  else if (repeat === "weekly") d.setDate(d.getDate() + 7 * n);
  else {
    const day = d.getDate();
    d.setDate(1);
    d.setMonth(d.getMonth() + (repeat === "yearly" ? 12 * n : n));
    d.setDate(Math.min(day, new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()));
  }
  return d;
}
const counts = (d: Date, repeat: Repeat) => repeat !== "weekdays" || (d.getDay() !== 0 && d.getDay() !== 6);

/** About how many times fit between two moments. */
function about(start: Date, now: Date, repeat: Repeat): number {
  const days = (now.getTime() - start.getTime()) / 86_400_000;
  return Math.floor(days / ({ weekly: 7, monthly: 30.44, yearly: 365.25 } as Record<string, number>)[repeat] || days);
}

/** The last time that has passed, or null. */
export function latest(r: Remind, now: Date): string | null {
  const start = fromWall(r.at), repeat = r.repeat ?? "once";
  if (start > now) return null;
  if (repeat === "once") return r.at;
  for (let n = about(start, now, repeat) + 2; n >= 0; n--) {
    const d = nth(start, repeat, n);
    if (d <= now && counts(d, repeat)) return wall(d);
  }
  return null;
}

/** The first time that's still ahead, or null. */
export function upcoming(r: Remind, now: Date): string | null {
  const start = fromWall(r.at), repeat = r.repeat ?? "once";
  if (repeat === "once") return start > now ? r.at : null;
  for (let n = Math.max(0, about(start, now, repeat) - 2), end = n + 12; n < end; n++) {
    const d = nth(start, repeat, n);
    if (d > now && counts(d, repeat)) return wall(d);
  }
  return null;
}

/** The time it's reminding for right now (nobody has reacted to it yet), or null. */
export function due(r: Remind | undefined, now = new Date()): string | null {
  if (!r || r.off) return null;
  const last = latest(r, now);
  if (last && last > (r.seen ?? "")) return last;
  return r.snooze && r.snooze <= wall(now) ? r.snooze : null;
}

/** When it comes up next, or null: it won't any more. */
export function next(r: Remind | undefined, now = new Date()): string | null {
  if (!r || r.off) return null;
  const at = upcoming(r, now);
  return r.snooze && r.snooze > wall(now) && (!at || r.snooze < at) ? r.snooze : at;
}

/** After "Done" (null: the reminder goes) or "In 10 min". */
export function answered(r: Remind, at: string, snooze?: string): Remind | null {
  const seen = at > (r.seen ?? "") ? at : r.seen;
  const { snooze: _, ...rest } = r;
  if (snooze) return { ...rest, seen, snooze };
  if ((r.repeat ?? "once") !== "once") return { ...rest, seen };
  return r.clock ? { ...rest, seen, off: true } : null; // an alarm stays on the board, switched off
}

/** An alarm switched on or off. One that has rung rings at the next such time; none is made up for. */
export function switched(r: Remind, on: boolean, now = new Date()): Remind {
  const { off: _, snooze: __, ...rest } = r;
  if (!on) return { ...rest, off: true };
  if ((r.repeat ?? "once") !== "once") return { ...rest, seen: wall(now) };
  const at = fromWall(r.at);
  if (at <= now) {
    at.setFullYear(now.getFullYear(), now.getMonth(), now.getDate());
    if (at <= now) at.setDate(at.getDate() + 1);
  }
  return { ...rest, at: wall(at) };
}

/** Ten minutes from now, never less (the seconds are rounded up). */
export const SNOOZE_MIN = 10;
export const snoozeUntil = (now = new Date()) => wall(new Date(now.getTime() + SNOOZE_MIN * 60_000 + 59_999));

/** "today 18:00", "tomorrow 9:00", "Mon 9:00", "12 Mar 9:00", "12 Mar 2028 9:00" */
export function when(at: string, now = new Date()): string {
  const d = fromWall(at), day = (x: Date) => Math.round(Date.UTC(x.getFullYear(), x.getMonth(), x.getDate()) / 86_400_000);
  const ahead = day(d) - day(now), time = `${d.getHours()}:${two(d.getMinutes())}`;
  if (ahead === 0) return `today ${time}`;
  if (ahead === 1) return `tomorrow ${time}`;
  if (ahead === -1) return `yesterday ${time}`;
  if (ahead > 0 && ahead < 7) return `${d.toLocaleDateString("en", { weekday: "short" })} ${time}`;
  return `${d.getDate()} ${d.toLocaleDateString("en", { month: "short" })}${d.getFullYear() === now.getFullYear() ? "" : ` ${d.getFullYear()}`} ${time}`;
}

/** How often and when an alarm rings, for its card. */
export function rhythm(r: Remind, now = new Date()): string {
  const d = fromWall(r.at), long = (o: Intl.DateTimeFormatOptions) => d.toLocaleDateString("en", o);
  switch (r.repeat ?? "once") {
    case "daily": return "every day";
    case "weekdays": return "Monday to Friday";
    case "weekly": return `every ${long({ weekday: "long" })}`;
    case "monthly": return `every month on the ${d.getDate()}${["th", "st", "nd", "rd"][d.getDate() % 10 > 3 || Math.floor(d.getDate() / 10) === 1 ? 0 : d.getDate() % 10]}`;
    case "yearly": return `every year on ${d.getDate()} ${long({ month: "long" })}`;
    default: return r.off ? "once" : `once, ${when(r.at, now).replace(/ \S+$/, "")}`;
  }
}

/** The words on a pin's reminder badge. */
export function badge(p: Pin, now = new Date()): { text: string; due: boolean } | null {
  const r = p.remind;
  if (!r || r.clock) return null;
  const d = due(r, now);
  const at = d ?? next(r, now);
  return { text: at ? when(at, now) : "over", due: !!d };
}
