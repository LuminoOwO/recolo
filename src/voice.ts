// Voice notes: speak, then say where the note goes (or let it wait in the tray).
// Where speech can be turned into text, a note comes out of it: on Android with the system's speech
// window (VoiceActivity.kt), in browsers with their speech service. Elsewhere (the desktop apps'
// engines have none) the recording itself is kept, as a sound file that plays on its card.

import { api, inTauri } from "./api";
import type { Board, BoardSummary } from "./types";
import { icons } from "./icons";
import { esc, h } from "./ui";

export interface Spoken {
  text?: string;
  audio?: File;
}

interface Recognition extends EventTarget {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  start(): void;
  stop(): void;
  abort(): void;
}
type ResultEvent = Event & { results: ArrayLike<ArrayLike<{ transcript: string }>> };

const speechToText = (): (new () => Recognition) | undefined => {
  const w = window as unknown as Record<string, new () => Recognition>;
  // The apps' engines have the name of it, but no service behind it.
  return inTauri ? undefined : (w.SpeechRecognition ?? w.webkitSpeechRecognition);
};

/** A window (like ui.ts's dialogs) with its own content; `close` is also Esc and ✕. */
function box(title: string, body: string, close: () => void): { win: HTMLElement; gone: () => void } {
  const shade = h("div", { class: "shade" });
  const win = h("div", { class: "window active pb-dialog voice", role: "dialog", "aria-label": title });
  win.innerHTML = `<div class="title-bar"><div class="title-bar-text">${esc(title)}</div>
      <div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body has-space">${body}</div>`;
  win.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") close();
  });
  win.querySelector("[data-x]")!.addEventListener("click", close);
  document.body.append(shade, win);
  return { win, gone: () => (shade.remove(), win.remove()) };
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s) % 60).padStart(2, "0")}`;

/** Why the microphone can't be used, in words. */
function micProblem(e: unknown): string {
  const name = (e as DOMException)?.name;
  if (!navigator.mediaDevices) return "The microphone only works over HTTPS.";
  if (name === "NotFoundError") return "No microphone found.";
  if (name === "NotAllowedError") return "Recolo isn't allowed to use the microphone.";
  return `The microphone doesn't work: ${(e as Error)?.message ?? e}`;
}

/** Listens until "Done": what was said, or null when cancelled. */
export function listen(record = false): Promise<Spoken | null> {
  const Speech = record ? undefined : speechToText();
  return new Promise((resolve) => {
    let over = false, seconds = 0, stopAll = () => {};
    const end = (v: Spoken | null) => {
      if (over) return;
      over = true;
      clearInterval(timer);
      stopAll();
      gone();
      resolve(v);
    };
    const { win, gone } = box("Voice note", `
      <div class="v-live"><span class="v-mic">${icons.mic}</span><div class="v-heard" role="status">${Speech ? "Speak now…" : "Allow the microphone if you're asked…"}</div><span class="v-time">0:00</span></div>
      <div class="v-level" aria-hidden="true"><i></i></div>
      ${Speech ? `<p class="v-hint">Your browser's speech service turns this into text. <button class="v-link" data-record>Keep the sound instead</button></p>` : ""}
      <section class="dlg-buttons"><button class="default" data-ok>Done</button><button data-cancel>Cancel</button></section>`, () => end(null));
    const heard = win.querySelector<HTMLElement>(".v-heard")!, ok = win.querySelector<HTMLButtonElement>("[data-ok]")!;
    let running = !!Speech;
    const timer = setInterval(() => running && (win.querySelector(".v-time")!.textContent = clock(++seconds)), 1000);
    const problem = (text: string) => {
      clearInterval(timer);
      heard.textContent = text;
      heard.classList.add("bad");
      win.classList.add("idle");
      ok.disabled = true;
      win.querySelector<HTMLElement>("[data-cancel]")!.focus(); // Esc still has to reach the window
    };
    // Starts over, keeping the sound.
    const keepSound = () => {
      const answer = resolve;
      resolve = () => {};
      end(null);
      listen(true).then(answer);
    };
    win.querySelector("[data-cancel]")!.addEventListener("click", () => end(null));
    win.querySelector("[data-record]")?.addEventListener("click", keepSound);
    ok.disabled = !Speech; // until it records
    (Speech ? ok : win.querySelector<HTMLElement>("[data-cancel]")!).focus();

    if (Speech) {
      const r = new Speech();
      let text = "";
      r.lang = navigator.language;
      r.continuous = true;
      r.interimResults = true;
      r.addEventListener("result", (e) => {
        text = Array.from((e as ResultEvent).results, (x) => x[0].transcript.trim()).filter(Boolean).join(" ");
        if (text) heard.textContent = text;
      });
      r.addEventListener("error", (e) => {
        const why = (e as Event & { error: string }).error;
        if (over || why === "aborted" || why === "no-speech") return;
        if (why === "not-allowed" || why === "audio-capture") return problem(micProblem({ name: why === "audio-capture" ? "NotFoundError" : "NotAllowedError" }));
        // No service behind it (some browsers) or offline: keep the sound instead, unless something was understood.
        if (text) return end({ text });
        keepSound();
      });
      // Browsers also stop by themselves, after a longer pause.
      r.addEventListener("end", () => !win.classList.contains("idle") && end(text ? { text } : null));
      ok.addEventListener("click", () => {
        r.stop(); // the last words still arrive before "end"
        setTimeout(() => end(text ? { text } : null), 1500);
      });
      stopAll = () => r.abort();
      try {
        r.start();
      } catch (e) {
        problem(micProblem(e));
      }
      return;
    }

    (async () => {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      stopAll = () => stream.getTracks().forEach((t) => t.stop());
      if (over) return stopAll();
      const type = ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"].find((t) => MediaRecorder.isTypeSupported(t));
      const rec = new MediaRecorder(stream, { ...(type && { mimeType: type }), audioBitsPerSecond: 48_000 });
      const parts: Blob[] = [];
      rec.addEventListener("dataavailable", (e) => e.data.size && parts.push(e.data));
      rec.addEventListener("stop", () => {
        const kind = (rec.mimeType || "audio/webm").split(";")[0];
        const at = new Date(), two = (n: number) => String(n).padStart(2, "0");
        const name = `Voice note ${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())} ${two(at.getHours())}.${two(at.getMinutes())} (${clock(seconds).replace(":", "m")}s)`;
        end(parts.length ? { audio: new File(parts, `${name}.${kind === "audio/ogg" ? "ogg" : kind === "audio/mp4" ? "m4a" : "weba"}`, { type: kind }) } : null);
      });
      ok.addEventListener("click", () => rec.state !== "inactive" && rec.stop());
      rec.start(1000);
      running = true;
      ok.disabled = false;
      ok.focus();
      heard.textContent = "Recording…";
      // How loud it is, so it's plain that the microphone hears something.
      const ctx = new AudioContext(), meter = ctx.createAnalyser(), bytes = new Uint8Array(meter.fftSize), bar = win.querySelector<HTMLElement>(".v-level i")!;
      ctx.createMediaStreamSource(stream).connect(meter);
      const draw = () => {
        if (over) return void ctx.close();
        meter.getByteTimeDomainData(bytes);
        const loud = Math.max(...bytes.map((b) => Math.abs(b - 128))) / 128;
        bar.style.width = `${Math.min(100, Math.round(Math.sqrt(loud) * 100))}%`;
        requestAnimationFrame(draw);
      };
      draw();
    })().catch((e) => problem(micProblem(e)));
  });
}

export type Answer =
  /** Put it there; `folder`: into this one. */
  | { what: "place"; board: string; folder?: string; text?: string }
  /** Into that board's tray. */
  | { what: "later"; board: string; text?: string }
  | { what: "drop" };

/** "Where should it go?" for something spoken. Closing the window means "later": nothing gets lost. */
export function askPlace(it: Spoken, boards: BoardSummary[], here: string, more: number): Promise<Answer> {
  return new Promise((resolve) => {
    const url = it.audio ? URL.createObjectURL(it.audio) : "";
    // Sub-boards after their board, indented.
    const kids = (of: string | undefined, depth: number): string =>
      boards
        .filter((b) => (of ? b.sub_of === of : !b.sub_of || !boards.some((x) => x.id === b.sub_of)))
        .map((b) => `<option value="${esc(b.id)}" ${b.id === here ? "selected" : ""}>${"\u2003".repeat(depth)}${esc(b.name)}${b.id === here ? " (open now)" : ""}</option>${depth < 6 ? kids(b.id, depth + 1) : ""}`)
        .join("");
    const { win, gone } = box("Where should it go?", `
      ${it.audio ? `<audio controls src="${esc(url)}"></audio>` : `<div class="field"><label for="v-text">What you said</label><textarea id="v-text" rows="4">${esc(it.text)}</textarea></div>`}
      <div class="field"><label for="v-board">Board</label><select id="v-board">${kids(undefined, 0)}</select></div>
      <div class="field"><label for="v-folder">Place</label><select id="v-folder"></select></div>
      ${more ? `<p class="v-hint">${more} more after this one.</p>` : ""}
      <section class="dlg-buttons"><button class="default" data-ok>Place it</button><button data-later title="It waits in the board's tray">Later</button><button data-drop>Discard</button></section>`, () => done("later"));
    const board = win.querySelector<HTMLSelectElement>("#v-board")!, folder = win.querySelector<HTMLSelectElement>("#v-folder")!;
    const text = win.querySelector<HTMLTextAreaElement>("#v-text");
    const done = (what: Answer["what"]) => {
      gone();
      if (url) URL.revokeObjectURL(url);
      const said = text ? { text: text.value.trim() } : {};
      if (what === "drop" || (text && !text.value.trim())) return resolve({ what: "drop" });
      resolve(what === "place" ? { what, board: board.value, folder: folder.value || undefined, ...said } : { what: "later", board: board.value, ...said });
    };
    let asked = 0;
    const folders = async () => {
      const mine = ++asked;
      folder.innerHTML = `<option value="">On the cork</option>`;
      const b: Board | null = await api.openBoard(board.value).catch(() => null);
      if (mine !== asked || !b) return;
      const list = b.pins.filter((p) => p.kind === "folder" && !p.inbox).sort((x, y) => (x.title ?? "").localeCompare(y.title ?? ""));
      folder.insertAdjacentHTML("beforeend", list.map((f) => `<option value="${esc(f.id)}">In ${esc(f.title || "a folder without a name")}</option>`).join(""));
    };
    board.addEventListener("change", folders);
    folders();
    win.querySelector("[data-ok]")!.addEventListener("click", () => done("place"));
    win.querySelector("[data-later]")!.addEventListener("click", () => done("later"));
    win.querySelector("[data-drop]")!.addEventListener("click", () => done("drop"));
    win.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || (e.target === text && !e.ctrlKey && !e.metaKey) || e.target instanceof HTMLButtonElement) return;
      e.preventDefault();
      done("place");
    });
    win.querySelector<HTMLElement>("[data-ok]")!.focus();
  });
}

// ---------- texts not answered yet (Recolo closed while asking): asked again next time ----------
const KEY = "pb.voice";
export function waiting(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}
export function keepWaiting(list: string[]) {
  try {
    if (list.length) localStorage.setItem(KEY, JSON.stringify(list));
    else localStorage.removeItem(KEY);
  } catch {}
}
