// Reminders on the screen: the window that comes up when one is due (with its sound), the window to set
// one, and on Android handing them to the system, which reminds while Recolo isn't open.

import { api, inTauri } from "./api";
import type { Found, Pin, Remind, Repeat } from "./types";
import { answered, due, fromWall, latest, next, REPEATS, snoozeUntil, SNOOZE_MIN, switched, wall, when } from "./remind";
import { esc, h, toast } from "./ui";
import { icons } from "./icons";

/** Android's side (packaging/android/Reminders.kt). */
interface Android {
  setReminders(json: string): void;
  takeAnswers(): string;
  clear(key: string): void;
  takeOpen(): string;
  allowed(): boolean;
  ask(): void;
}
const android = (window as unknown as { RecoloAndroid?: Android }).RecoloAndroid;

interface Host {
  label(p: Pin): string;
  /** Goes to a pin. */
  show(board: string, id: string): void;
  /** A reminder was answered: the board as it is now. */
  saved(board: import("./types").Board): void;
}
let host: Host;
let all: Found[] = [];
const keyOf = (f: { board: string; pin: Pin }) => `${f.board}/${f.pin.id}`;

/** Reads every board's reminders again (soon; many changes in a row count once). */
let timer = 0;
export function reload(wait = 150) {
  clearTimeout(timer);
  timer = window.setTimeout(async () => {
    try {
      all = await api.reminders();
    } catch {
      return; // offline, or a server older than 0.16
    }
    check();
  }, wait);
}

export function startReminders(h: Host) {
  host = h;
  reload(0);
  setInterval(check, 5000);
  const back = () => document.visibilityState === "visible" && (check(), opened());
  document.addEventListener("visibilitychange", back);
  window.addEventListener("recolo-open", opened);
  opened();
}

/** Android: a notification was tapped. */
function opened() {
  const [board, id] = (android?.takeOpen() ?? "").split("/");
  if (id) host.show(board, id);
}

// ---------- when one is due ----------
/** Longer ago than this is "missed": shown, but it doesn't ring. */
const RING_MS = 10 * 60_000;
const announced = new Set<string>();
let handed = "";

function check() {
  takeAnswers();
  const now = new Date();
  handOver(now);
  const list = all.map((f) => ({ f, at: due(f.pin.remind, now) })).filter((x): x is { f: Found; at: string } => !!x.at);
  const fresh = list.filter((x) => !announced.has(`${keyOf(x.f)} ${x.at}`));
  fresh.forEach((x) => announced.add(`${keyOf(x.f)} ${x.at}`));
  current = list;
  showDue(list);
  const recent = (x: { at: string }) => now.getTime() - fromWall(x.at).getTime() < RING_MS;
  // On Android the system's notification makes the sound.
  if (android) return;
  ring(list.some((x) => x.f.pin.remind!.loud && recent(x)));
  if (!fresh.length) return;
  if (!ringing && fresh.some(recent)) chime();
  if (inTauri && !document.hasFocus()) {
    const f = fresh[0].f;
    api.notify(host.label(f.pin), fresh.length > 1 ? `and ${fresh.length - 1} more` : when(fresh[0].at, now)).catch(() => {});
  }
}

/** The page's list for Android: what it shows while we're not running. */
function handOver(now: Date) {
  if (!android) return;
  const json = JSON.stringify(all.flatMap((f) => {
    const r = f.pin.remind!, at = due(r, now) ?? next(r, now);
    if (!at) return [];
    const title = host.label(f.pin), text = (f.pin.text ?? "").trim();
    return [{ key: keyOf(f), title, text: text && text !== title ? text.slice(0, 400) : f.board_name, at, start: r.at, repeat: r.repeat ?? "once", loud: !!r.loud }];
  }));
  if (json === handed) return;
  handed = json;
  android.setReminders(json);
  if (json !== "[]") askAndroid();
}

/** Notifications need a yes on Android 13 and newer. Asked once by itself, and again for new reminders. */
function askAndroid(again = false) {
  if (!android || android.allowed()) return;
  try {
    if (!again && localStorage.getItem("pb.asked-notify")) return;
    localStorage.setItem("pb.asked-notify", "1");
  } catch {}
  android.ask();
}

/** What was answered on Android's notifications. */
function takeAnswers() {
  if (!android) return;
  const list = JSON.parse(android.takeAnswers()) as { key: string; at: string; snooze?: string }[];
  for (const a of list) {
    const f = all.find((x) => keyOf(x) === a.key);
    if (f) answer(f, a.at, a.snooze);
    else early.push(a);
  }
  if (early.length && all.length) {
    // They came before the list was read.
    for (const a of early.splice(0)) {
      const f = all.find((x) => keyOf(x) === a.key);
      if (f) answer(f, a.at, a.snooze);
    }
  }
}
const early: { key: string; at: string; snooze?: string }[] = [];

/** Done, or put off until `snooze`. */
async function answer(f: Found, at: string, snooze?: string) {
  const before = f.pin.remind!;
  const r = answered(before, at, snooze);
  // Right away here, so it doesn't come up again while it's being saved.
  f.pin = { ...f.pin, remind: r ?? undefined };
  if (!r) all = all.filter((x) => x !== f);
  android?.clear(keyOf(f));
  check();
  try {
    host.saved((await api.setReminder(f.board, f.pin.id, r)).board);
  } catch (e) {
    toast(String(e), "error");
    reload();
  }
}

function showDue(list: { f: Found; at: string }[]) {
  let win = document.getElementById("due");
  const key = JSON.stringify(list.map((x) => [keyOf(x.f), x.at, host.label(x.f.pin), x.f.pin.text, when(x.at)]));
  if (!list.length) return void win?.remove();
  if (win?.dataset.due === key) return;
  if (!win) {
    win = h("div", { id: "due", class: "window active", role: "alertdialog", "aria-label": "Reminders" });
    win.addEventListener("keydown", (e) => e.stopPropagation());
    document.body.append(win);
  }
  win.dataset.due = key;
  win.innerHTML = `<div class="title-bar"><div class="title-bar-text">${list.length === 1 ? (list[0].f.pin.remind!.clock ? "Alarm" : "Reminder") : `${list.length} reminders`}</div></div><div class="window-body"><ul>${list
    .map(({ f, at }) => {
      const title = host.label(f.pin), text = (f.pin.text ?? "").trim();
      return `<li data-due="${esc(keyOf(f))}"><span class="due-icon">${icons.alarm}</span><div class="due-what"><b>${esc(title)}</b>${text && text !== title ? `<p>${esc(text)}</p>` : ""}<small>${esc(when(at))} · ${esc(f.board_name)}</small></div>
        <div class="due-do"><button data-do="done" class="default">Done</button><button data-do="later">In ${SNOOZE_MIN} min</button><button data-do="show">Show</button></div></li>`;
    })
    .join("")}</ul></div>`;
  win.querySelectorAll<HTMLButtonElement>("[data-do]").forEach((b) =>
    b.addEventListener("click", () => {
      const x = list.find((y) => keyOf(y.f) === b.closest("li")!.dataset.due)!;
      if (b.dataset.do === "show") {
        host.show(x.f.board, x.f.pin.id);
        ring(false);
        hushed.add(`${keyOf(x.f)} ${x.at}`);
      } else answer(x.f, x.at, b.dataset.do === "later" ? snoozeUntil() : undefined);
    }),
  );
}
let current: { f: Found; at: string }[] = [];
/** Somebody looked at these: no more ringing for them. */
const hushed = new Set<string>();

// ---------- sound ----------
let audio: AudioContext | null = null;
let ringing = 0;

function beep(at: number, freq: number, long: number) {
  const o = audio!.createOscillator(), g = audio!.createGain(), t = audio!.currentTime + at;
  o.type = "triangle";
  o.frequency.value = freq;
  g.gain.setValueAtTime(0, t);
  g.gain.linearRampToValueAtTime(0.4, t + 0.015);
  g.gain.exponentialRampToValueAtTime(0.001, t + long);
  o.connect(g).connect(audio!.destination);
  o.start(t);
  o.stop(t + long);
}
function sound(): boolean {
  try {
    audio ??= new AudioContext();
    audio.resume().catch(() => {});
    return true;
  } catch {
    return false;
  }
}
/** Two soft notes. */
function chime() {
  if (!sound()) return;
  beep(0, 784, 0.6);
  beep(0.22, 1047, 0.9);
}
/** The alarm: over and over until someone reacts. */
function ring(on: boolean) {
  if (on && current.filter((x) => x.f.pin.remind?.loud).every((x) => hushed.has(`${keyOf(x.f)} ${x.at}`))) on = false;
  if (on === !!ringing) return;
  clearInterval(ringing);
  ringing = 0;
  document.documentElement.classList.toggle("ringing", on);
  if (!on || !sound()) return;
  const round = () => [0, 0.18, 0.36, 0.54].forEach((t) => beep(t, 1175, 0.15));
  round();
  ringing = window.setInterval(round, 1400);
}

// ---------- setting one ----------
/** Sets a pin's reminder, or an alarm (`clock`). Resolves with what was chosen; null: cancelled;
 * remind null: take it away. */
export function askReminder(what: string, now: Remind | undefined, clock = false, title = ""): Promise<{ remind: Remind | null; title: string } | null> {
  document.getElementById("remind")?.remove();
  const t = new Date();
  const soon = (() => {
    if (now && (next(now, t) || (now.repeat ?? "once") !== "once")) return now.at;
    if (now) return switched(now, true, t).at;
    const d = new Date(t);
    if (clock) d.setDate(d.getDate() + (d.getHours() >= 8 ? 1 : 0)), d.setHours(8, 0);
    else d.setHours(d.getHours() + 1, 0);
    return wall(d);
  })();
  const at = (days: number, hour: number) => {
    const d = new Date(t);
    d.setDate(d.getDate() + days);
    d.setHours(hour, 0);
    return wall(d);
  };
  const quick: [string, string][] = clock ? [] : [
    ["In 1 hour", wall(new Date(t.getTime() + 3_600_000 + 59_999))],
    ...(t.getHours() < 18 ? [["This evening", at(0, 18)] as [string, string]] : []),
    ["Tomorrow", at(1, 9)],
    ["Next week", at(7, 9)],
  ];
  return new Promise((resolve) => {
    const shade = h("div", { class: "shade" });
    const win = h("div", { id: "remind", class: "window active pb-dialog", role: "dialog", "aria-label": clock ? "Alarm" : "Reminder" });
    const [day, time] = soon.split("T");
    win.innerHTML = `<div class="title-bar"><div class="title-bar-text">${clock ? "Alarm" : `Reminder: ${esc(what)}`}</div><div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
      <form class="window-body has-space">
        ${clock ? `<div class="field"><label for="rem-title">Name</label><input id="rem-title" type="text" autocomplete="off" value="${esc(title)}" placeholder="Alarm"/></div>` : ""}
        ${quick.length ? `<div class="rem-quick">${quick.map(([l, v]) => `<button type="button" data-at="${v}" title="${esc(when(v, t))}">${l}</button>`).join("")}</div>` : ""}
        <div class="rem-when">
          <div class="field"><label for="rem-time">Time</label><input id="rem-time" type="time" required value="${time}"/></div>
          <div class="field"><label for="rem-day">Day</label><input id="rem-day" type="date" required max="9999-12-31" value="${day}"/></div>
          <div class="field"><label for="rem-repeat">Repeat</label><select id="rem-repeat">${REPEATS.map(([v, l]) => `<option value="${v}"${(now?.repeat ?? "once") === v ? " selected" : ""}>${l}</option>`).join("")}</select></div>
        </div>
        <div class="rem-loud"><input type="checkbox" id="rem-loud"${(now ? now.loud : clock) ? " checked" : ""}/><label for="rem-loud">Ring like an alarm until I react</label></div>
        <p class="rem-next" role="status"></p>
        <section class="dlg-buttons">${now && !clock ? `<button type="button" data-none>Remove</button><span class="gap"></span>` : ""}<button class="default" data-ok>OK</button><button type="button" data-x>Cancel</button></section>
      </form>`;
    const el = <T extends HTMLElement>(s: string) => win.querySelector<T>(s)!;
    const timeEl = el<HTMLInputElement>("#rem-time"), dayEl = el<HTMLInputElement>("#rem-day"), rep = el<HTMLSelectElement>("#rem-repeat"), info = el(".rem-next"), ok = el<HTMLButtonElement>("[data-ok]");
    let dayChosen = !clock;
    const value = (): Remind | null => {
      if (!timeEl.value || !dayEl.value) return null;
      const r: Remind = { at: `${dayEl.value}T${timeEl.value.slice(0, 5)}` };
      if (rep.value !== "once") r.repeat = rep.value as Repeat;
      if (el<HTMLInputElement>("#rem-loud").checked) r.loud = true;
      if (clock) r.clock = true;
      // Times that are already over aren't made up for.
      const last = latest(r, new Date());
      if (last && r.repeat) r.seen = last;
      return r;
    };
    const update = () => {
      const now = new Date();
      if (!dayChosen && timeEl.value) {
        // An alarm for 8:00 means the next 8:00.
        dayEl.value = wall(now).slice(0, 10);
        if (`${dayEl.value}T${timeEl.value}` <= wall(now)) dayEl.value = at(1, 0).slice(0, 10);
      }
      const r = value(), n = r && next(r, now);
      ok.disabled = !n;
      info.textContent = !r ? "" : n ? `${clock ? "Rings" : "Reminds you"} ${when(n, now)}${r.repeat ? ", then " + REPEATS.find((x) => x[0] === r.repeat)![1].toLowerCase().replace("monday", "Monday").replace("friday", "Friday") : ""}` : "That's already over.";
      info.classList.toggle("bad", !!r && !n);
    };
    const done = (v: { remind: Remind | null; title: string } | null) => {
      win.remove();
      shade.remove();
      if (v?.remind) {
        askAndroid(true);
        if (!android) sound(); // this click lets the browser play sounds later
      }
      resolve(v);
    };
    win.addEventListener("input", (e) => {
      if (e.target === dayEl) dayChosen = true;
      update();
    });
    win.querySelectorAll<HTMLButtonElement>("[data-at]").forEach((b) => b.addEventListener("click", () => {
      [dayEl.value, timeEl.value] = b.dataset.at!.split("T");
      update();
      ok.focus();
    }));
    el("form").addEventListener("submit", (e) => {
      e.preventDefault();
      const r = value();
      if (r && next(r)) done({ remind: r, title: win.querySelector<HTMLInputElement>("#rem-title")?.value.trim() ?? "" });
      else update();
    });
    win.querySelector("[data-none]")?.addEventListener("click", () => done({ remind: null, title: "" }));
    win.querySelectorAll("[data-x]").forEach((b) => b.addEventListener("click", () => done(null)));
    shade.addEventListener("pointerdown", () => done(null));
    win.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape") done(null);
    });
    document.body.append(shade, win);
    update();
    timeEl.focus();
  });
}
