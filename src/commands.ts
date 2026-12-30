// What a spoken sentence means: "remind me tomorrow at 8 to water the plants", "add milk to shopping",
// "make a list of tent, torch and rope", "open holidays", "search for recipes"; anything else is a note.
// The words that start a command can be changed (Settings → Voice), so it works in other languages:
// the names of days and "in 10 minutes" come from the browser in the chosen language.

import type { Remind, Repeat } from "./types";
import { wall } from "./remind";
import { android } from "./api";

export interface Meant {
  what: "note" | "remind" | "alarm" | "list" | "add" | "open" | "search";
  /** What's left of the sentence: the note's text, the list's items (one per line) or what to look for. */
  text: string;
  /** add / open: the name of the board, folder or note that was said. */
  target?: string;
  /** remind / alarm: when, if that was said. */
  remind?: Remind;
}

export type WordKey = "remind" | "alarm" | "list" | "add" | "into" | "open" | "search" | "filler" | "and" | "at" | "daily" | "every";
export type VoicePrefs = {
  /** Understand commands (off: everything spoken is a plain note). */
  commands: boolean;
  /** Ask where it goes: always, only when the sentence doesn't say, or never (it waits in the tray). */
  ask: "always" | "unclear" | "never";
  /** Language to listen in ("": the device's). */
  lang: string;
  words: Record<WordKey, string>;
};
export const WORDS: Record<WordKey, [label: string, words: string]> = {
  remind: ["Reminder", "remind me, reminder"],
  alarm: ["Alarm", "wake me up, wake me, set an alarm, alarm"],
  list: ["Checklist", "make a list of, make a list, new list, checklist, list"],
  add: ["Add to something", "add, put"],
  into: ["…to where", "to, on, in, into, onto"],
  open: ["Open a board", "open, go to, show me"],
  search: ["Search", "search for, search, find, look for"],
  filler: ["Words to leave out", "please, to, that, about, for, me, the, my, a, an, board, folder, list"],
  and: ["Between items", "and"],
  at: ["Around a time", "at, o'clock"],
  daily: ["Every day", "every day, daily"],
  every: ["Every (Monday)", "every"],
};
const KEY = "pb.voice-prefs";
export function loadVoice(): VoicePrefs {
  let v: Partial<VoicePrefs> = {};
  try {
    v = JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {};
  } catch {}
  const words = Object.fromEntries(Object.entries(WORDS).map(([k, [, w]]) => [k, v.words?.[k as WordKey]?.trim() || w])) as VoicePrefs["words"];
  return { commands: v.commands !== false, ask: v.ask === "unclear" || v.ask === "never" ? v.ask : "always", lang: typeof v.lang === "string" ? v.lang : "", words };
}
export function saveVoice(v: VoicePrefs) {
  // Only words that were changed: better standard words later still arrive.
  const words = Object.fromEntries(Object.entries(v.words).filter(([k, w]) => w.trim() && w.trim() !== WORDS[k as WordKey][1]));
  try {
    localStorage.setItem(KEY, JSON.stringify({ ...v, words }));
  } catch {}
  tellAndroid();
}
/** Android listens without the page (the icon's "Voice note", the assistant): it needs the language, and the words
 * that need Recolo at once (a reminder is only set once the page has seen it). */
export function tellAndroid(v = loadVoice()) {
  const now = (["remind", "alarm", "open", "search"] as const).flatMap((k) => v.words[k].split(",").map((w) => w.trim().toLowerCase()).filter(Boolean));
  android?.voice?.(v.lang ? voiceLang(v) : "", JSON.stringify(v.commands ? now : []));
}
export const voiceLang = (v = loadVoice()) => {
  try {
    return Intl.getCanonicalLocales(v.lang || navigator.language)[0] ?? "en";
  } catch {
    return "en"; // not a language
  }
};

const safe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** A list of words as a pattern, longest first. */
const any = (words: string | string[]) =>
  (typeof words === "string" ? words.split(",") : words).map((w) => w.trim()).filter(Boolean).sort((a, b) => b.length - a.length).map((w) => safe(w).replace(/\s+/g, "\\s+")).join("|") || "(?!)";
/** Word borders that also work for letters like é (\b doesn't know them). */
const L = "(?<![\\p{L}\\p{N}])", R = "(?![\\p{L}\\p{N}])";
const re = (s: string) => new RegExp(s, "iu");
const tidy = (s: string) => s.replace(/\s+/g, " ").replace(/\s+([,.!?])/g, "$1").replace(/^[\s,.:;–-]+|[\s,;:–-]+$/g, "");
const big = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

const NUMBERS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
const TIMES: [string, number][] = [["noon|midday", 12], ["midnight", 24], ["(?:in the |this |tomorrow )?morning", 8], ["(?:in the |this )?afternoon", 15], ["(?:in the |this )?evening|tonight", 19]];

/** Takes the time out of a sentence: what's left, and when. */
export function takeTime(sentence: string, v: VoicePrefs, now = new Date(), alarm = false): { rest: string; remind?: Remind } {
  const lang = voiceLang(v);
  let rest = ` ${sentence} `;
  const take = (pattern: string) => {
    const m = rest.match(re(pattern));
    if (m) rest = `${rest.slice(0, m.index)} ${rest.slice(m.index! + m[0].length)}`;
    return m;
  };
  let rtf: Intl.RelativeTimeFormat, always: Intl.RelativeTimeFormat;
  try {
    [rtf, always] = [new Intl.RelativeTimeFormat(lang, { numeric: "auto" }), new Intl.RelativeTimeFormat(lang)];
  } catch {
    [rtf, always] = [new Intl.RelativeTimeFormat("en", { numeric: "auto" }), new Intl.RelativeTimeFormat("en")];
  }
  // "in 10 minutes", "in an hour": exactly that long from now.
  const small = any(NUMBERS.slice(1));
  if (take(`${L}in\\s+half\\s+an\\s+hour${R}`)) return { rest: tidy(rest), remind: { at: wall(new Date(now.getTime() + 30 * 60_000 + 59_999)) } };
  for (const unit of ["minute", "hour", "day", "week"] as const) {
    for (const n of [5, 2, 1]) {
      const parts = always.formatToParts(n, unit), i = parts.findIndex((p) => p.type === "integer");
      if (i < 0) continue;
      const words = (p: Intl.RelativeTimeFormatPart[]) => safe(p.map((x) => x.value).join("").trim()).replace(/\s+/g, "\\s+");
      const m = take(`${L}${words(parts.slice(0, i))}\\s*(\\d+|an?|${small})\\s*${words(parts.slice(i + 1))}${R}`);
      if (!m) continue;
      const count = /^\d/.test(m[1]) ? Number(m[1]) : Math.max(1, NUMBERS.indexOf(m[1].toLowerCase()));
      if (count > 10_000) return { rest: tidy(sentence) };
      if (unit === "minute" || unit === "hour") return { rest: tidy(rest), remind: { at: wall(new Date(now.getTime() + count * (unit === "hour" ? 3_600_000 : 60_000) + 59_999)) } };
      const d = new Date(now);
      d.setDate(d.getDate() + count * (unit === "week" ? 7 : 1));
      return withClock(d, "once");
    }
  }
  // The day.
  let day: Date | null = null, repeat: Repeat = "once";
  const plus = (n: number) => {
    const d = new Date(now);
    d.setDate(d.getDate() + n);
    return d;
  };
  const weekday = (n: number, style: "long" | "short") => new Intl.DateTimeFormat(lang, { weekday: style }).format(new Date(2024, 0, 7 + n)); // the 7th was a Sunday
  if (take(`${L}(?:${any(v.words.daily)})${R}`)) repeat = "daily";
  else {
    for (let n = 0; n < 7; n++) {
      const name = safe(weekday(n, "long"));
      const every = take(`${L}(?:${any(v.words.every)})\\s+${name}s?${R}`);
      if (!every && !take(`${L}(?:on\\s+|next\\s+)?${name}${R}`)) continue;
      if (every) repeat = "weekly";
      day = plus((n - now.getDay() + 7) % 7 || (every ? 0 : 7));
      break;
    }
    for (const n of [2, 1, 0]) {
      const word = rtf.format(n, "day");
      if (!day && !/\d/.test(word) && take(`${L}${safe(word)}${R}`)) day = plus(n);
    }
    if (!day && take(`${L}the\\s+day\\s+after\\s+tomorrow${R}`)) day = plus(2);
  }
  return withClock(day, repeat);

  /** The time of day, on a day that's known or the next time it comes. */
  function withClock(on: Date | null, rep: Repeat): { rest: string; remind?: Remind } {
    const at = any(v.words.at), half = "\\s*(a\\.?m\\.?|p\\.?m\\.?)";
    let hour = -1, min = 0, sure = false;
    const m =
      take(`${L}(?:(?:${at})\\s+)?(\\d{1,2})[:.](\\d{2})(?:${half})?(?:\\s*(?:${at}))?${R}`) ??
      take(`${L}(?:(?:${at})\\s+)?(\\d{1,2})()${half}(?:\\s*(?:${at}))?${R}`) ??
      take(`${L}(?:${at})\\s+(\\d{1,2}|${small})()()(?:\\s*(?:${at}))?${R}`) ??
      take(`${L}(\\d{1,2})()()\\s*(?:${at})${R}`);
    if (m) {
      hour = /^\d/.test(m[1]) ? Number(m[1]) : NUMBERS.indexOf(m[1].toLowerCase());
      min = Number(m[2] || 0);
      const pm = /^p/i.test(m[3] ?? "");
      if (m[3]) hour = (hour % 12) + (pm ? 12 : 0);
      sure = !!m[3] || !!m[2] || hour > 12 || hour === 0;
      if (hour > 23 || min > 59) return { rest: tidy(sentence) };
    }
    // "tomorrow evening", "at 8 in the evening"
    for (const [word, h] of TIMES) {
      if (!take(`${L}(?:at\\s+)?(?:${word})${R}`)) continue;
      if (hour < 0) (hour = h), (sure = true);
      else if (!sure && h > 12 && hour < 12) (hour += 12), (sure = true);
      else sure = true;
      break;
    }
    if (hour < 0) {
      if (!on && rep === "once") return { rest: tidy(sentence) };
      (hour = 9), (sure = true); // a day without a time
    }
    // "at 3" in the daytime means the afternoon; for an alarm it means what it says.
    if (!sure && !alarm && hour >= 1 && hour <= 6) hour += 12;
    const d = new Date(on ?? now);
    d.setHours(hour, min, 0, 0);
    if (d <= now) {
      const later = new Date(d.getTime());
      later.setHours(hour + 12);
      if (!on && rep === "once" && !sure && !alarm && hour < 12 && later > now) return done(later);
      d.setDate(d.getDate() + (rep === "weekly" || (on && on.getDay() === now.getDay() && rep === "once" && on > now) ? 7 : !on || rep === "daily" ? 1 : 0));
    }
    return done(d);
    function done(x: Date) {
      return { rest: tidy(rest), remind: { at: wall(x), ...(rep !== "once" && { repeat: rep }) } };
    }
  }
}

/** What a sentence means. */
export function understand(sentence: string, v = loadVoice(), now = new Date()): Meant {
  const said = tidy(sentence), note: Meant = { what: "note", text: sentence.trim() };
  if (!v.commands || !said) return note;
  const w = v.words, filler = any(w.filler);
  /** What follows one of these words at the start of the sentence, or null. */
  const after = (words: string) => said.match(re(`^(?:(?:please)[\\s,]+)?(?:${any(words)})${R}[\\s,:]*(.*)$`))?.[1]?.replace(/[.!?]+$/, "") ?? null;
  const strip = (s: string) => tidy(s.replace(re(`^(?:(?:${filler})(?:\\s+|$))+`), ""));
  let r: string | null;
  if ((r = after(w.remind)) !== null) {
    const t = takeTime(r, v, now), text = strip(t.rest);
    return text || t.remind ? { what: "remind", text: big(text || said), remind: t.remind } : note;
  }
  if ((r = after(w.alarm)) !== null) {
    const t = takeTime(r, v, now, true);
    // "Alarm clock is broken" isn't one.
    return t.remind ? { what: "alarm", text: big(strip(t.rest)), remind: { ...t.remind, clock: true, loud: true } } : note;
  }
  if ((r = after(w.list)) !== null) {
    const items = split(strip(r), w.and);
    return items.length ? { what: "list", text: items.join("\n") } : note;
  }
  if ((r = after(w.add)) !== null) {
    // The last "to": "add a letter to grandma to errands".
    const m = r.match(re(`^(.+)\\s(?:${any(w.into)})\\s+(.+)$`));
    return m ? { what: "add", text: split(tidy(m[1]), w.and).join("\n"), target: tidy(m[2]) } : note;
  }
  if ((r = after(w.open)) !== null && r) return { what: "open", text: said, target: tidy(r) };
  if ((r = after(w.search)) !== null && strip(r)) return { what: "search", text: strip(r) };
  return note;
}

/** "milk, eggs and bread" → one each. */
function split(s: string, and: string): string[] {
  return s.split(re(`\\s*[,;]\\s*(?:(?:${any(and)})\\s+)?|\\s+(?:${any(and)})\\s+`)).map((x) => tidy(x)).filter(Boolean).map(big);
}

/** A name as it's compared: no case, accents, "the …" or "… list". */
export function plain(name: string, v = loadVoice(), accents = false): string {
  const s = (accents ? name.toLowerCase().normalize("NFC") : name.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "")).replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const f = any(v.words.filler);
  return s.replace(re(`^(?:(?:${f})\\s+)+(?=\\S)`), "").replace(re(`(?<=\\S)(?:\\s+(?:${f}))+$`), "");
}

