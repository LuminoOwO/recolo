import "7.css/dist/7.css";
import "./style.css";
import * as apiMod from "./api";
import { android, api, assetUrlNow, init, inTauri, isAudioPath, isVideoPath, onBoardChanged, onFileDrop, onVideoProgress, pinFileUrl, type Settings } from "./api";
import { freeze, isAnimated, isGifSrc, isPaused, setPaused, unfreeze } from "./gif";
import { smartSnap, SNAP_PX, type Guide } from "./snap";
import { loadGrid, saveGrid } from "./grid";
import { COMMANDS, FIXED, commandOf, keyHint, keysOf, showKey } from "./keys";
import { openSettings, syncLine, watchSync } from "./settings";
import type { Arrow, Board, BoardSummary, Change, Edge, Found, Kind, NewPin, Peek, Pin, Remind, Shared } from "./types";
import { boardRef, BOARD_URL, COLORS, FOLDED_H, FOLDED_W, FOLDER_H } from "./types";
import { icons } from "./icons";
import { applyCork } from "./cork";
import { openPlayer, openViewer, openTube } from "./viewer";
import { youtube } from "./youtube";
import { askPlace, keepWaiting, listen, waiting, type Answer, type Guess, type Spoken } from "./voice";
import { openScene, type Card } from "./scene";
import { loadVoice, plain, tellAndroid, understand } from "./commands";
import { askReminder, reload as reloadReminders, startReminders } from "./reminders";
import { badge, due, next, rhythm, switched, when } from "./remind";
import { closeDialog, closeMenu, confirmBox, dialog, esc, h, menu, toast } from "./ui";

// ---------- theme ----------
type Theme = "light" | "dark";
function savedTheme(): Theme {
  try {
    const t = localStorage.getItem("pb.theme");
    if (t === "light" || t === "dark") return t;
  } catch {}
  return matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}
document.documentElement.dataset.theme = savedTheme();

// ---------- state ----------
const S = {
  board: null as Board | null,
  boards: [] as BoardSummary[],
  view: { x: 0, y: 0, z: 1 },
  selected: new Set<string>(),
  edge: null as string | null,
  connect: false,
  connectFrom: null as string | null,
  /** The board as last saved (S.board gets moved in place while dragging). Undo diffs against it. */
  base: null as Board | null,
  busy: 0,
};

const byId = (id: string) => S.board?.pins.find((p) => p.id === id);

// ---------- layout ----------
const app = document.getElementById("app")!;
app.innerHTML = `
<div id="plane" tabindex="0" aria-label="Board">
  <div id="world"><div id="cork" class="cork"></div><div class="cork" hidden></div><div id="baked"><div id="grid" hidden></div><svg id="hits" aria-hidden="true"></svg><svg id="strings" aria-hidden="true"></svg><svg id="strings-live" class="strings-live" aria-hidden="true"></svg><div id="pins"></div><svg id="tags" aria-hidden="true"></svg><svg id="guides" aria-hidden="true"></svg></div></div>
  <div id="marquee" hidden></div>
</div>
<div class="hud hud-tl">
  <button id="b-back" data-key="back" data-title="Back%" aria-label="Back" hidden>${icons.back}</button>
  <button id="b-boards" data-key="boards" data-title="Switch boards%">${icons.boards}<span>Boards</span></button>
  <h1 id="board-name" title="Click to rename"></h1>
  <button id="b-search" data-key="search" data-title="Search all boards%" aria-label="Search all boards">${icons.search}</button>
</div>
<div class="hud hud-tr">
  <button id="b-note" data-key="note" data-title="New note%">${icons.note}<span>Note</span></button>
  <button id="b-link" data-key="link" data-title="Pin a web link%">${icons.link}<span>Link</span></button>
  <button id="b-image" data-key="picture" data-title="Pin a picture%">${icons.image}<span>Picture</span></button>
  <button id="b-path" title="Pin a file or folder on this computer">${icons.file}<span>File</span></button>
  <button id="b-folder" title="New folder (around the selected pins)">${icons.newFolder}<span>Folder</span></button>
  <button id="b-connect" data-key="string" data-title="Connect two pins with string%" aria-pressed="false">${icons.string}<span>String</span></button>
  <button id="b-more" title="More things to pin" aria-label="More things to pin" aria-haspopup="menu">${icons.plus}<span>More</span></button>
  <button id="b-tray" title="Pins Claude added, waiting for a spot" hidden>${icons.claude}<span>From Claude</span><b id="tray-count"></b></button>
  <button id="b-keys" data-key="keys" data-title="Keyboard shortcuts%" aria-label="Keyboard shortcuts">?</button>
  <button id="b-theme" data-key="theme" data-title="Light / dark%"></button>
  <button id="b-settings" title="Settings" aria-label="Settings">${icons.gear}</button>
</div>
<div class="hud hud-br">
  <span class="seg" role="group" aria-label="Strings">
    <button data-sm="top" data-key="strings" data-title="Strings on top of the pins%" aria-label="Strings on top">${icons.stringsTop}</button>
    <button data-sm="behind" data-key="strings" data-title="Strings behind the pins%" aria-label="Strings behind">${icons.stringsBehind}</button>
    <button data-sm="hidden" data-key="strings" data-title="Hide strings%" aria-label="Hide strings">${icons.stringsHidden}</button>
  </span>
  <button id="b-undo" class="touch-only" title="Undo (Ctrl+Z)" aria-label="Undo" disabled>${icons.undo}</button>
  <button id="b-redo" class="touch-only" title="Redo (Ctrl+Y)" aria-label="Redo" disabled>${icons.redo}</button>
  <button id="b-grid" data-key="grid" data-title="Grid: lines and snapping%" aria-label="Grid" aria-pressed="false">${icons.grid}</button>
  <button id="z-out" title="Zoom out" aria-label="Zoom out">−</button>
  <button id="z-level" title="100%">100%</button>
  <button id="z-in" title="Zoom in" aria-label="Zoom in">+</button>
  <button id="z-fit" data-key="fit" data-title="Show everything%" aria-label="Show everything">${icons.fit}</button>
</div>
<div class="hud hud-tools" role="group" aria-label="Board tools"></div>
<div id="trash" role="button" tabindex="0" aria-label="Trash" data-key="trash" data-title="Trash%: drag pins here to remove them; click to put them back"><span class="bin"></span><span class="bin-label">Trash</span></div>
<div id="empty" class="hud" hidden><div><b>An empty board</b><span id="empty-key"></span>aste a link or picture, drop files here, or right-click the cork.</div></div>
<div id="drop-hint" hidden><div>Drop to pin here</div></div>
<input id="file-image" type="file" accept="image/*" multiple hidden />
<input id="file-any" type="file" multiple hidden />
<input id="file-link" type="file" accept="image/*" hidden />
<input id="file-board" type="file" hidden />
`;

const plane = document.getElementById("plane")!;
const world = document.getElementById("world")!;
const baked = document.getElementById("baked")!;
const pinsEl = document.getElementById("pins")!;
const svg = document.getElementById("strings") as unknown as SVGSVGElement;
// Click areas of the strings: always behind the cards, so a string drawn over a card never takes
// the card's clicks; strings can be picked where they cross bare cork, or by their label.
const hitsSvg = document.getElementById("hits") as unknown as SVGSVGElement;
// String labels live in their own layer above the pins, so a card never hides them.
const tagsSvg = document.getElementById("tags") as unknown as SVGSVGElement;
const guidesSvg = document.getElementById("guides") as unknown as SVGSVGElement;
// While pins are dragged, only the strings tied to them are redrawn, here; the rest stay as they are
// in #strings, so Chromium doesn't have to paint the whole string layer again for every move.
const liveSvg = document.getElementById("strings-live") as unknown as SVGSVGElement;
const marquee = document.getElementById("marquee")!;
const $ = (id: string) => document.getElementById(id)!;
const zLevel = document.getElementById("z-level")!;

// ---------- view ----------
const toWorld = (sx: number, sy: number) => {
  const r = plane.getBoundingClientRect();
  return { x: (sx - r.left - S.view.x) / S.view.z, y: (sy - r.top - S.view.y) / S.view.z };
};
const centre = () => toWorld(innerWidth / 2, innerHeight / 2);

// The board is one layer marked will-change: transform, so panning and zooming stay smooth: the
// graphics chip moves and scales what's drawn already, which looks blurry after zooming in and, on
// phones, leaves far-away parts undrawn while zooming out. So the zoom is split in two: #baked, inside
// the layer, holds the part the board is drawn at (rasterZoom); #world scales that to the current zoom.
// Once zooming stops (or gets far from it) the zoom is baked in and the board drawn again, sharp. The
// layer itself stays the same, so the old drawing remains on screen until the new one is ready. (Making
// Chromium redraw through will-change blanked the whole board for a frame on Android.)
let rasterZoom = 1;
let resharpen = 0;
function bake() {
  clearTimeout(resharpen);
  if (rasterZoom === S.view.z) return;
  rasterZoom = S.view.z;
  gridLines();
  baked.style.transform = `scale(${rasterZoom})`;
  corkBake();
}
// The cork is baked the same way, but in layers of its own, two of them: the new one is drawn under
// the old one, which goes only when that has had time to appear. Otherwise the texture would vanish
// for a frame.
const corks = [...world.querySelectorAll<HTMLElement>(".cork")].map((el) => ({ el, zoom: 1 }));
let corkSwap = 0;
function corkBake() {
  const [front, back] = corks;
  front.el.style.transform = `scale(${rasterZoom / front.zoom})`;
  back.zoom = rasterZoom;
  back.el.style.setProperty("--raster", String(rasterZoom));
  back.el.style.transform = "";
  back.el.style.zIndex = "-2";
  front.el.style.zIndex = "-1";
  back.el.hidden = false;
  clearTimeout(corkSwap);
  corkSwap = window.setTimeout(() => {
    front.el.hidden = true;
    corks.reverse();
  }, 120);
}

/** Called with every change of the view, before #world gets its transform. */
function bakeSoon(z: number) {
  clearTimeout(resharpen);
  if (z === rasterZoom) return;
  if (z < rasterZoom * 0.5 || z > rasterZoom * 3) return bake();
  resharpen = window.setTimeout(() => {
    bake();
    applyView();
  }, 250);
}

let grid = loadGrid();
document.documentElement.classList.toggle("deep", grid.deep);
addEventListener("pb-grid", () => {
  grid = loadGrid();
  document.documentElement.classList.toggle("deep", grid.deep);
  $("b-grid").setAttribute("aria-pressed", String(grid.on));
  gridLines();
  applyView();
  if (S.board) render(); // (link cards have a play button or not)
});
const gridEl = document.getElementById("grid")!;
// The grid lives in the board layer (over the cork, under everything else), so panning never
// repaints it. Its lines stay about 1 screen pixel wide: the width follows the zoom the board was
// last drawn sharp at, so it only changes (and repaints) once zooming stops.
function gridLines() {
  gridEl.style.backgroundSize = `${grid.size}px ${grid.size}px`;
  gridEl.style.setProperty("--gl", `${1 / rasterZoom}px`);
}
gridLines();

function applyView() {
  const { x, y, z } = S.view;
  bakeSoon(z);
  world.style.transform = `translate(${x}px, ${y}px) scale(${z / rasterZoom})`;
  // Grid lines are hidden when they'd be closer than 6 px.
  const noGrid = !grid.on || grid.size * z < 6;
  if (gridEl.hidden !== noGrid) gridEl.hidden = noGrid;
  const level = `${Math.round(z * 100)}%`;
  if (zLevel.textContent !== level) zLevel.textContent = level;
  // Remembered per board, a moment after it stops moving (not on every frame).
  clearTimeout(viewSave);
  const board = S.board?.id;
  if (board) {
    viewSave = window.setTimeout(() => {
      try {
        localStorage.setItem(`pb.view.${board}`, JSON.stringify({ x, y, z }));
      } catch {}
    }, 300);
  }
}
// While someone types in a note that reaches past the edge of the screen, the browser scrolls #plane
// to keep the text cursor in sight (overflow: hidden doesn't stop that). That would drag the window
// frame along and leave it there, so the scroll becomes a pan of the board: same picture, frame in
// place. Scroll events come before the next paint, so nothing jumps.
plane.addEventListener("scroll", () => {
  const { scrollLeft: dx, scrollTop: dy } = plane;
  if (!dx && !dy) return;
  S.view.x -= dx;
  S.view.y -= dy;
  plane.scrollTo({ left: 0, top: 0, behavior: "instant" });
  applyView();
});
// With the on-screen keyboard open, Android moves the visible part of the page up to the text cursor,
// and the top bar would slide away under the status bar. Keep it at the top of what's visible.
if (window.visualViewport) {
  const vv = window.visualViewport;
  const follow = () => document.documentElement.style.setProperty("--vv-top", `${vv.scale === 1 ? Math.round(vv.offsetTop) : 0}px`);
  vv.addEventListener("scroll", follow);
  vv.addEventListener("resize", follow);
}
let viewSave = 0;
let viewRaf = 0;
/** applyView at the next frame (at most once per frame), for panning and pinching. */
function viewSoon() {
  if (!viewRaf)
    viewRaf = requestAnimationFrame(() => {
      viewRaf = 0;
      applyView();
    });
}


function zoomAt(sx: number, sy: number, factor: number, soon = false) {
  const r = plane.getBoundingClientRect();
  const z = Math.min(3, Math.max(0.15, S.view.z * factor));
  const k = z / S.view.z;
  S.view.x = sx - r.left - (sx - r.left - S.view.x) * k;
  S.view.y = sy - r.top - (sy - r.top - S.view.y) * k;
  S.view.z = z;
  if (soon) viewSoon();
  else applyView();
}

function fit() {
  const b = S.board;
  fitTo(b ? b.pins.filter((p) => !p.inbox && !hidden(p)) : []);
}

/** Zooms so these pins fill the window (at most 120 %). */
function fitTo(vis: Pin[]) {
  if (!vis.length) {
    S.view = { x: 80, y: 90, z: 1 };
    return applyView();
  }
  const rs = vis.map(rect);
  const x0 = Math.min(...rs.map((r) => r.x)), y0 = Math.min(...rs.map((r) => r.y));
  const x1 = Math.max(...rs.map((r) => r.x + r.w)), y1 = Math.max(...rs.map((r) => r.y + r.h));
  const pw = plane.clientWidth, ph = plane.clientHeight;
  const top = 70, pad = 40;
  const z = Math.min(1.2, Math.max(0.2, Math.min((pw - pad * 2) / (x1 - x0), (ph - top - pad * 2) / (y1 - y0))));
  S.view = { z, x: (pw - (x1 - x0) * z) / 2 - x0 * z, y: top + (ph - top - (y1 - y0) * z) / 2 - y0 * z };
  applyView();
}

// ---------- geometry ----------
/** Not drawn on the board: inside a folded folder, or inside a folder still waiting in the
 * From Claude tray (its pins wait with it and come along when it's placed). */
function hidden(p: Pin): boolean {
  if (p.on && byId(p.on)?.inbox) return true; // its card waits in the tray
  let f = p.parent;
  for (let i = 0; f && i < 64; i++) {
    const fp = byId(f);
    if (!fp) return false;
    if (fp.folded || fp.inbox) return true;
    f = fp.parent;
  }
  return false;
}

/** Waiting in the From Claude tray, itself or inside a folder that is. */
function inTray(p: Pin): boolean {
  for (let q: Pin | undefined = p, i = 0; q && i < 64; i++) {
    if (q.inbox) return true;
    q = q.on || q.parent ? byId((q.on ?? q.parent)!) : undefined;
  }
  return false;
}

/** Card heights, measured once per drag: reading offsetHeight after moving cards would make the
 * browser lay out the page again on every move. */
let sizeCache: Map<string, Box> | null = null;
/** Subpins being dragged off their card: they are where the pointer has them, not on the card. */
const floating = new Set<string>();
const subsOf = (id: string) => S.board!.pins.filter((p) => p.on === id);

function rect(p: Pin) {
  if (p.kind === "folder") {
    if (p.folded) return { x: p.x, y: p.y, w: FOLDED_W, h: FOLDED_H };
    return { x: p.x, y: p.y, w: p.w, h: p.h ?? FOLDER_H };
  }
  // A card's height; a subpin's place on its card and its size.
  let m = sizeCache?.get(p.id);
  if (!m) {
    const el = pinsEl.querySelector<HTMLElement>(`[data-id="${p.id}"]`);
    m = { x: el?.offsetLeft ?? 0, y: el?.offsetTop ?? 0, w: el?.offsetWidth ?? p.w, h: el ? el.offsetHeight : 120 };
    sizeCache?.set(p.id, m);
  }
  const host = p.on ? byId(p.on) : undefined;
  if (!host) return { x: p.x, y: p.y, w: p.w, h: m.h };
  return floating.has(p.id) ? { x: p.x, y: p.y, w: m.w, h: m.h } : { x: host.x + m.x, y: host.y + m.y, w: m.w, h: m.h };
}

/** The middle of a subpin's small pushpin (style.css .minipin). */
const SUB_PIN = { x: 12, y: 13 };
/** Where a pin's pushpin is (string ends there). Pins in a folded folder use the folder's. */
function anchor(id: string): { x: number; y: number; id: string } | null {
  let p = byId(id);
  if (!p || inTray(p)) return null;
  for (let i = 0; i < 64 && hidden(p); i++) {
    const f = byId(p.parent!);
    if (!f) break;
    p = f;
  }
  const host = p.on ? byId(p.on) : undefined;
  if (host) {
    const c = rect(p), x = c.x + SUB_PIN.x, y = c.y + SUB_PIN.y;
    if (floating.has(p.id)) return { x, y, id: p.id };
    // It's tilted with its card.
    const hr = rect(host), a = (tilt(host) * Math.PI) / 180, cx = hr.x + hr.w / 2, cy = hr.y + hr.h / 2;
    return { x: cx + (x - cx) * Math.cos(a) - (y - cy) * Math.sin(a), y: cy + (x - cx) * Math.sin(a) + (y - cy) * Math.cos(a), id: p.id };
  }
  const w = p.kind === "folder" && p.folded ? FOLDED_W : p.w;
  return { x: p.x + w / 2, y: p.y + 7, id: p.id };
}

function descendants(id: string): Pin[] {
  const out: Pin[] = [];
  const stack = [id];
  while (stack.length) {
    const f = stack.pop()!;
    for (const p of S.board!.pins) if (p.parent === f) { out.push(p); if (p.kind === "folder") stack.push(p.id); }
  }
  return out;
}

function depth(p: Pin): number {
  let d = 0, f = p.parent;
  while (f && d < 64) { d++; f = byId(f)?.parent; }
  return d;
}

/** Small tilt per pin, so paper doesn't look machine-placed. */
function tilt(p: Pin): number {
  if (p.kind !== "note" && p.kind !== "image") return 0;
  let s = 0;
  for (const c of p.id) s = (s * 31 + c.charCodeAt(0)) % 997;
  return ((s % 25) - 12) / 10;
}

// ---------- rendering ----------
const defaultColor: Record<Kind, string> = { note: "red", link: "blue", image: "green", file: "yellow", dir: "yellow", folder: "blue" };

function domain(u?: string) {
  try {
    return new URL(u ?? "").hostname.replace(/^www\./, "");
  } catch {
    return u ?? "";
  }
}

function baseName(p?: string) {
  return (p ?? "").split(/[\\/]/).filter(Boolean).pop() ?? p ?? "";
}

/** A stored file's name without its fingerprint (`clip-1a2b3c4d.mp4` → `clip.mp4`). */
const plainAsset = (a?: string) => (a ?? "").replace(/-[0-9a-f]{8}(\.\w+)$/, "$1");
/** A file pin's name: its title, the file it points to, or the file it carries. */
const fileName = (p: Pin) => p.title || baseName(p.path) || plainAsset(p.asset);
/** A file pin that's a video (pointed to or carried). */
const isVideo = (p?: Pin) => !!p && p.kind === "file" && isVideoPath(p.path ?? p.asset);
/** A file pin that's a sound (a voice note, music). */
/** Our recordings carry their length in the name ("… (0m12s)"): the file itself doesn't say. */
const soundName = (p: Pin) => {
  const name = fileName(p).replace(/\.\w{2,4}$/, ""), m = name.match(/ \((\d+)m(\d\d)s\)$/);
  return { name: m ? name.slice(0, m.index) : name, secs: m ? +m[1] * 60 + +m[2] : 0 };
};
const minSec = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s) % 60).padStart(2, "0")}`;
const isAudio = (p?: Pin) => !!p && p.kind === "file" && isAudioPath(p.path ?? p.asset);
/** Where a video plays from: the app serves files itself; in a browser, the board's copy. */
const videoSrc = (p: Pin, transcodedCopy = false) => (p.asset && !inTauri ? assetUrlNow(S.board!.id, p.asset) : pinFileUrl(S.board!.id, p.id, transcodedCopy));
/** The line under a file pin's name: its path, or that the board carries it. */
const fileSub = (p: Pin) => p.path ?? "kept in the board (syncs along)";

function noteBody(p: Pin): string {
  const lines = (p.text ?? "").split("\n");
  let out = "";
  lines.forEach((line, i) => {
    const m = line.match(/^\s*[-*] \[( |x|X)\]\s?(.*)$/);
    if (m) {
      const id = `ck-${p.id}-${i}`;
      out += `<div class="check"><input type="checkbox" id="${id}" data-line="${i}" ${m[1] !== " " ? "checked" : ""}/><label for="${id}">${esc(m[2])}</label></div>`;
    } else {
      out += `<div class="line">${esc(line) || "&nbsp;"}</div>`;
    }
  });
  return out;
}

/** A file or folder-on-disk pin: big icon, name, path. */
function tile(p: Pin, head: string): string {
  return `${head}<div class="card tile ${p.kind}"><span class="big">${p.kind === "dir" ? icons.folder : icons.doc}</span>
        <div><div class="ttl">${esc(fileName(p))}</div><div class="sub" title="${esc(fileSub(p))}">${esc(fileSub(p))}</div></div></div>`;
}

/** The small marks on a pin: AI access, its reminder, pinned by Claude. */
function badges(p: Pin): { ai: string; rem: string; claude: string } {
  const aiBadge = p.ai === "read_only" ? `<span class="ai-badge" title="AI assistants can read this but not change it${p.kind === "folder" ? " (or anything inside)" : ""}">${icons.lock}</span>`
      : p.ai === "hidden" ? `<span class="ai-badge" title="Hidden from AI assistants${p.kind === "folder" ? " (with everything inside)" : ""}">${icons.eyeOff}</span>` : "";
  const rb = badge(p);
  const remBadge = rb ? `<span class="rem-badge${rb.due ? " due" : ""}" data-remind title="Reminder${p.remind!.repeat ? `, ${esc(rhythm(p.remind!))}` : ""} (click to change)">${icons.alarm}${esc(rb.text)}</span>` : "";
  return { ai: aiBadge, rem: remBadge, claude: p.by === "claude" ? `<span class="by-claude" title="Pinned by Claude">${icons.claude}</span>` : "" };
}

/** A subpin on its card: its small pushpin, a small picture or icon, and what it says. */
function subInner(p: Pin): string {
  const m = badges(p), ref = boardRef(p);
  const pic = p.asset && (p.kind === "image" || p.kind === "link") ? assetUrlNow(S.board!.id, p.asset) : p.kind === "image" ? p.url ?? "" : "";
  const icon = pic ? `<img class="sp-pic" src="${esc(pic)}" alt="" draggable="false" loading="lazy"/>`
    : p.kind === "note" ? "" : `<span class="sp-icon">${ref ? icons.boards : isVideo(p) ? icons.video : isAudio(p) ? icons.sound : p.kind === "link" ? icons.globe : icons[p.kind as "file"]}</span>`;
  const r = p.remind;
  const text = p.kind === "note" && !r?.clock ? `${p.title ? `<div class="ttl">${esc(p.title)}</div>` : ""}${p.text || !p.title ? `<div class="body">${noteBody(p)}</div>` : ""}`
    : `<div class="ttl" title="${esc(p.url ?? p.path ?? "")}">${r?.clock ? `${esc(r.at.slice(11).replace(/^0/, ""))} ${r.off ? "(off) " : ""}` : ""}${esc(p.kind === "file" || p.kind === "dir" ? fileName(p) : label(p))}</div>`;
  return `<span class="minipin c-${p.color ?? defaultColor[p.kind]}" data-pushpin title="Drag to tie string to another pin"></span>${icon}<div class="sp-text">${text}</div>${m.claude}${m.ai}${r?.clock ? "" : m.rem}`;
}

function inner(p: Pin): string {
  const b = S.board!;
  const { ai: aiBadge, rem: remBadge, claude: byClaude } = badges(p);
  const claude = byClaude + aiBadge + remBadge;
  const pushpin = `<span class="pushpin c-${p.color ?? defaultColor[p.kind]}" data-pushpin title="Drag to tie string to another pin"></span>`;
  switch (p.kind) {
    case "note":
      if (p.remind?.clock) return pushpin + claude + alarmCard(p);
      return `${pushpin}${claude}<div class="paper">${p.title ? `<div class="ttl">${esc(p.title)}</div>` : ""}<div class="body">${noteBody(p)}</div></div>`;
    case "link":
      if (boardRef(p)) return pushpin + claude + boardCard(boardRef(p)!);
      const tube = grid.tube && youtube(p.url);
      return `${pushpin}${claude}<div class="card link">${p.asset ? `<div class="shot"><img src="${esc(assetUrlNow(b.id, p.asset))}" alt="" draggable="false" loading="lazy"/>${tube ? `<button class="play" data-tube title="Play" aria-label="Play">▶</button>` : ""}</div>` : ""}<div class="strip"><span class="ico">${icons.globe}</span><span>${esc(domain(p.url))}</span>${loadingLinks.has(p.id) ? `<span class="loading" role="status">loading preview…</span>` : ""}${tube ? `<button class="play-small" data-tube title="Play" aria-label="Play">▶ Play</button>` : ""}</div>
        <div class="ttl">${esc(p.title || domain(p.url))}</div>${p.text ? `<div class="desc">${esc(p.text)}</div>` : ""}<div class="sub" title="${esc(p.url)}">${esc(p.url)}</div></div>`;
    case "image": {
      const src = p.asset ? assetUrlNow(b.id, p.asset) : p.url ?? "";
      const gif = isGifSrc(src) ? `<button class="gif-btn" data-gif hidden title="Pause" aria-label="Pause the GIF">⏸</button>` : "";
      return `${pushpin}${claude}<figure class="polaroid" data-missing="${p.asset ? "This picture hasn't arrived yet. It comes from the device that added it." : "This picture can't be loaded right now."}"><img src="${esc(src)}" alt="${esc(p.title || p.asset || "picture")}" draggable="false" loading="lazy"/>${gif}
        <figcaption${p.title ? "" : ' class="fname"'}>${esc(p.title || p.asset || domain(p.url))}</figcaption></figure>`;
    }
    case "file":
      if (isVideo(p)) {
        // Preview: the frame half a second in. ▶ plays it right in the card; double-click opens the player.
        const conv = transcoded.has(`${b.id}/${p.id}`);
        return `${pushpin}${claude}<div class="card video"><div class="vid"><video preload="metadata" muted playsinline src="${esc(videoSrc(p, conv))}#t=0.5"></video>
          <button class="play" data-play title="Play" aria-label="Play">▶</button>
          <div class="v-err"></div></div>
          <div class="ttl">${esc(fileName(p))}</div><div class="sub" title="${esc(fileSub(p))}">${esc(fileSub(p))}</div></div>`;
      }
      if (isAudio(p)) {
        const { name, secs } = soundName(p);
        return `${pushpin}${claude}<div class="card audio"><button class="play" data-listen title="Play" aria-label="Play">▶</button>
          <div class="a-body"><div class="ttl" title="${esc(fileSub(p))}">${esc(name)}</div><div class="a-bar" data-seek><i></i></div><div class="sub a-time">${secs ? minSec(secs) : icons.sound}</div></div></div>`;
      }
      return tile(p, pushpin + claude);
    case "dir":
      return tile(p, pushpin + claude);
    case "folder": {
      const n = descendants(p.id).length;
      const inside = folderContents(p.id);
      if (p.folded) {
        // What's inside at a glance: one small icon per kind, with how many.
        const kinds = inside.length
          ? `<div class="kinds" title="${esc(inside.map(([k, c]) => `${c} ${KIND_WORDS[k][c === 1 ? 0 : 1]}`).join(", "))}">${inside
              .map(([k, c]) => `<span class="kind">${icons[KIND_ICON[k]]}${c}</span>`)
              .join("")}</div>`
          : `<div class="sub">empty</div>`;
        return `${pushpin}${claude}<div class="folder-card"><span class="big">${icons.folder}</span>
          <div class="ttl">${esc(p.title || "Folder")}</div>${kinds}
          <button class="unfold" data-unfold>Unfold</button></div>`;
      }
      return `${pushpin}${aiBadge}${remBadge}<div class="window glass active frame">
        <div class="title-bar" data-grab><div class="title-bar-text">${icons.dir}<span>${esc(p.title || "Folder")}</span><small title="${esc(inside.map(([k, c]) => `${c} ${KIND_WORDS[k][c === 1 ? 0 : 1]}`).join(", "))}">${n} pin${n === 1 ? "" : "s"}</small></div>
          <div class="title-bar-controls"><button aria-label="Minimize" title="Fold" data-fold></button></div></div>
        <div class="window-body"></div><span class="grip" data-grip title="Resize"></span></div>`;
    }
  }
}

/** An alarm: its time in big digits, how often it rings, and a switch. */
function alarmCard(p: Pin): string {
  const r = p.remind!, at = due(r) ?? next(r);
  const id = `al-${p.id}`;
  const soon = due(r) ? "now" : r.snooze && at === r.snooze ? `again ${when(at)}` : at && r.repeat ? `next: ${when(at)}` : "";
  return `<div class="card alarm${r.off ? " off" : ""}${due(r) ? " due" : ""}"><div class="al-top"><span class="al-time">${esc(r.at.slice(11).replace(/^0/, ""))}</span><span class="al-switch"><input type="checkbox" id="${id}" data-alarm${r.off ? "" : " checked"}/><label for="${id}">${r.off ? "Off" : "On"}</label></span></div>
    <div class="ttl">${esc(p.title || "Alarm")}</div>${p.text ? `<div class="desc">${esc(p.text)}</div>` : ""}<div class="sub">${esc(rhythm(r))}${soon && !r.off ? ` · ${esc(soon)}` : ""}</div></div>`;
}

// Kinds of pins, in the order a folder card lists them, with their icon and words.
/** A pin that shows another board: its name and the board in miniature. */
const peeks = new Map<string, Peek | null>(); // null: that board isn't here
const NOTE_FILL: Record<string, string> = { red: "#ffcfca", blue: "#cfe4ff", green: "#d4f2c8", yellow: "#fff3a8", purple: "#e7d6fb", grey: "#e6e6e6" };

const boardName = (id: string) => peeks.get(id)?.name ?? S.boards.find((b) => b.id === id)?.name;

function boardCard(id: string): string {
  const k = peeks.get(id), name = boardName(id);
  const what = k === null ? "Not on this device" : !k ? "" : `${k.sub_of && k.sub_of === S.board!.id ? "Sub-board" : "Board"} · ${k.pins} pin${k.pins === 1 ? "" : "s"}`;
  return `<div class="card link board"><div class="strip"><span class="ico">${icons.boards}</span><span>${what}</span></div><div class="mini">${k ? miniature(k) : ""}</div><div class="ttl">${esc(name ?? (k === null ? "Board not found" : "…"))}</div></div>`;
}

function miniature(k: Peek): string {
  if (!k.items.length) return `<span class="none">empty</span>`;
  const x0 = Math.min(...k.items.map((i) => i.x)), y0 = Math.min(...k.items.map((i) => i.y));
  const w = Math.max(...k.items.map((i) => i.x + i.w)) - x0, hh = Math.max(...k.items.map((i) => i.y + i.h)) - y0;
  const pad = Math.max(w, hh) * 0.05 + 12;
  // Few pins aren't blown up to fill the card.
  const vw = Math.max(w + 2 * pad, 700), vh = Math.max(hh + 2 * pad, 440), dot = Math.max(vw, vh * 1.6) / 90;
  let pics = 0;
  const box = (i: Peek["items"][number]) => {
    const at = `x="${i.x}" y="${i.y}" width="${i.w}" height="${i.h}"`;
    if (i.kind === "folder" && !i.folded) return `<rect ${at} class="m-open" vector-effect="non-scaling-stroke"/>`;
    const card = `<rect ${at} ${i.kind === "folder" ? 'fill="#f5cd62"' : i.kind === "note" ? `fill="${NOTE_FILL[i.color ?? "red"] ?? NOTE_FILL.red}"` : 'class="m-card"'}/>`;
    return card + (i.asset && pics++ < 24 ? `<image ${at} href="${esc(assetUrlNow(k.id, i.asset))}" preserveAspectRatio="xMidYMid slice"/>` : "");
  };
  const mid = (n: number) => ({ x: k.items[n].x + k.items[n].w / 2, y: k.items[n].y });
  const line = ([a, b]: [number, number]) => `<path d="M${mid(a).x},${mid(a).y} L${mid(b).x},${mid(b).y}" class="m-line" vector-effect="non-scaling-stroke"/>`;
  const pin = (i: Peek["items"][number], n: number) => `<circle cx="${mid(n).x}" cy="${i.y}" r="${dot}" class="m-pin c-${i.color ?? defaultColor[i.kind]}"/>`;
  return `<svg viewBox="${x0 + w / 2 - vw / 2} ${y0 + hh / 2 - vh / 2} ${vw} ${vh}" aria-hidden="true">${k.items.map(box).join("")}${k.lines.map(line).join("")}${k.items.map(pin).join("")}</svg>`;
}

/** Fetches the miniatures of the boards shown here (`only`: of these, if they're shown). */
async function loadPeeks(only?: string[]) {
  const here = new Set((S.board?.pins ?? []).map((p) => boardRef(p)).filter((x): x is string => !!x));
  const ids = [...here].filter((id) => !only || only.includes(id));
  if (!ids.length) return;
  let got: Peek[];
  try {
    got = await api.peekBoards(ids);
  } catch {
    return;
  }
  for (const id of ids) peeks.set(id, got.find((k) => k.id === id) ?? null);
  render();
}

// Boards opened through a pin: the way back.
let trail: string[] = [];
let keepTrail = false;
const backTo = () => trail[trail.length - 1] ?? S.boards.find((b) => b.id === S.board?.id)?.sub_of;

async function enterBoard(id: string) {
  if (peeks.get(id) === null) return toast("That board isn't on this device: it was deleted, or it hasn't arrived yet.", "info");
  const from = S.board?.id;
  keepTrail = true;
  await openBoard(id);
  keepTrail = false;
  if (from && S.board?.id === id) {
    trail.push(from);
    // Android's back button (and the browser's) goes back too, instead of leaving.
    window.history.pushState({ trail: trail.length }, "");
  }
  updateBack();
}

function goBack() {
  if (trail.length && window.history.state?.trail === trail.length) window.history.back();
  else leaveBoard();
}
addEventListener("popstate", (e) => {
  if (trail.length && (e.state?.trail ?? 0) < trail.length) leaveBoard();
});

async function leaveBoard() {
  const to = backTo();
  if (!to) return;
  const rest = trail.slice(0, -1);
  await openBoard(to);
  trail = rest;
  updateBack();
}

function updateBack() {
  const to = backTo();
  $("b-back").hidden = !to;
  $("b-back").dataset.title = to ? `Back to "${boardName(to) ?? "the board"}"%` : "Back%";
  keyTitles();
}

type ContentKind = "board" | "note" | "link" | "image" | "video" | "file" | "dir" | "folder";
const KIND_ORDER: ContentKind[] = ["note", "link", "image", "video", "file", "dir", "folder", "board"];
const KIND_ICON: Record<ContentKind, keyof typeof icons> = { note: "note", link: "link", image: "image", video: "video", file: "file", dir: "dir", folder: "dir", board: "boards" };
const KIND_WORDS: Record<ContentKind, [string, string]> = {
  note: ["note", "notes"], link: ["link", "links"], image: ["picture", "pictures"], video: ["video", "videos"],
  file: ["file", "files"], dir: ["folder on disk", "folders on disk"], folder: ["folder", "folders"], board: ["board", "boards"],
};
/** What a folder holds (all levels): [kind, how many], in a fixed order, only kinds that occur. */
function folderContents(id: string): [ContentKind, number][] {
  const count = new Map<ContentKind, number>();
  for (const p of descendants(id)) {
    const k: ContentKind = isVideo(p) ? "video" : boardRef(p) ? "board" : (p.kind as ContentKind);
    count.set(k, (count.get(k) ?? 0) + 1);
  }
  return KIND_ORDER.filter((k) => count.has(k)).map((k) => [k, count.get(k)!]);
}

const rendered = new Map<string, string>(); // pin id → render key
const renderKey = (p: Pin) => JSON.stringify([p.on, p.updated, p.title, p.text, p.url, p.path, p.asset, p.color, p.folded, p.w, p.h, p.by, p.kind === "link" && grid.tube, p.kind === "folder" ? JSON.stringify(folderContents(p.id)) : loadingLinks.has(p.id), boardRef(p) ? [peeks.get(boardRef(p)!), boardName(boardRef(p)!)] : 0, p.remind ? [p.remind, badge(p), p.remind.clock && alarmCard(p)] : 0]);
const marks = (p: Pin) => `${S.selected.has(p.id) ? " selected" : ""}${S.connectFrom === p.id || sticking?.includes(p.id) ? " connect-from" : ""}`;

/** Draws a card's subpins in it, below its content. */
function renderSubs(el: HTMLElement, subs: Pin[]) {
  let box = el.querySelector<HTMLElement>(":scope > .subs");
  el.classList.toggle("has-subs", subs.length > 0);
  if (!subs.length) return box?.remove();
  if (!box) el.append((box = h("div", { class: "subs" })));
  const have = new Map(([...box.children] as HTMLElement[]).map((c) => [c.dataset.id!, c]));
  subs.forEach((p, i) => {
    let c = have.get(p.id);
    have.delete(p.id);
    if (!c) {
      c = h("div", { "data-id": p.id });
      rendered.delete(p.id);
    }
    if (box!.children[i] !== c) box!.insertBefore(c, box!.children[i] ?? null);
    const key = renderKey(p);
    if (rendered.get(p.id) !== key) {
      c.innerHTML = subInner(p);
      rendered.set(p.id, key);
    }
    c.className = `subpin k-${p.kind}${marks(p)}`;
    c.dataset.color = p.color ?? defaultColor[p.kind];
    if (!floating.has(p.id)) c.style.translate = "";
  });
  for (const c of have.values()) c.remove();
}

function render() {
  const b = S.board;
  if (!b) return;
  $("board-name").textContent = b.name;
  document.title = `${b.name} — Recolo`;
  const keep = new Set<string>();
  const shown = b.pins.filter((p) => !p.inbox && !hidden(p));
  // Subpins are drawn in their card.
  const vis = shown.filter((p) => !p.on);
  const subs = new Map<string, Pin[]>();
  for (const p of shown) if (p.on) subs.set(p.on, [...(subs.get(p.on) ?? []), p]);
  // Unfolded folders underneath, deeper ones above their parents; then the rest.
  vis.sort((a, c) => {
    const fa = a.kind === "folder" && !a.folded ? 0 : 1, fc = c.kind === "folder" && !c.folded ? 0 : 1;
    return fa - fc || depth(a) - depth(c);
  });
  vis.forEach((p, i) => {
    keep.add(p.id);
    let el = pinsEl.querySelector<HTMLElement>(`:scope > [data-id="${p.id}"]`);
    const key = renderKey(p);
    if (!el) {
      el = h("div", { "data-id": p.id });
      pinsEl.append(el);
    }
    if (rendered.get(p.id) !== key) {
      const box = el.querySelector(":scope > .subs");
      el.innerHTML = inner(p);
      if (box) el.append(box);
      rendered.set(p.id, key);
    }
    el.className = `pin k-${p.kind}${boardRef(p) ? " k-board" : ""}${p.folded ? " folded" : ""}${marks(p)}`;
    el.dataset.color = p.color ?? defaultColor[p.kind];
    renderSubs(el, subs.get(p.id) ?? []);
    place(el, p);
    // Unfolded folders lie under the string; everything else on top of it.
    el.style.zIndex = String(p.kind === "folder" && !p.folded ? i + 1 : 1000 + i);
  });
  for (const el of [...pinsEl.children] as HTMLElement[]) {
    const id = el.dataset.id!;
    if (!keep.has(id)) el.remove();
  }
  for (const p of shown) keep.add(p.id);
  for (const id of rendered.keys()) if (!keep.has(id)) rendered.delete(id);
  for (const id of [...S.selected]) if (!keep.has(id)) S.selected.delete(id);
  drawStrings();
  const fresh = b.pins.map((p) => boardRef(p)).filter((r): r is string => !!r && !peeks.has(r));
  if (fresh.length) {
    fresh.forEach((r) => peeks.set(r, undefined as unknown as null)); // asked for once
    loadPeeks(fresh);
  }
  $("empty").hidden = vis.length > 0;
  const inbox = b.pins.filter((p) => p.inbox);
  $("b-tray").hidden = inbox.length === 0;
  $("b-tray").title = "Pins waiting for a spot";
  $("b-tray").querySelector("span")!.textContent = inbox.some((p) => p.by === "claude") ? "From Claude" : "Waiting";
  $("tray-count").textContent = String(inbox.length);
  if (trayOpen) renderTray();
}

function place(el: HTMLElement, p: Pin) {
  if (p.on) return; // its card says where
  el.style.translate = "";
  el.style.left = `${p.x}px`;
  el.style.top = `${p.y}px`;
  if (p.kind === "folder") {
    el.style.width = `${p.folded ? FOLDED_W : p.w}px`;
    el.style.height = `${p.folded ? FOLDED_H : p.h ?? FOLDER_H}px`;
  } else {
    el.style.width = `${p.w}px`;
    el.style.height = "";
  }
  el.style.setProperty("--tilt", `${tilt(p)}deg`);
}

let rubber: { x1: number; y1: number; x2: number; y2: number } | null = null;

/** A sagging string from a to b. `trim` shortens both ends (so it stops at a pushpin's rim).
 * `ends.d`: the string without the bit under an arrowhead; heads: where they point (see arrowHead). */
function stringPath(a: { x: number; y: number }, b: { x: number; y: number }, trim = 0) {
  const dx = b.x - a.x, dy = b.y - a.y;
  const sag = Math.min(90, Math.hypot(dx, dy) * 0.18);
  const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2 + sag;
  const toward = (p: { x: number; y: number }) => {
    const l = Math.hypot(mx - p.x, my - p.y);
    return l > trim * 2 ? { x: p.x + ((mx - p.x) / l) * trim, y: p.y + ((my - p.y) / l) * trim } : p;
  };
  const s = trim ? toward(a) : a, e = trim ? toward(b) : b;
  // at(t): a point on the string (a quadratic curve; t = 0.5 is the middle).
  const at = (t: number) => ({ x: (1 - t) ** 2 * a.x + 2 * (1 - t) * t * mx + t * t * b.x, y: (1 - t) ** 2 * a.y + 2 * (1 - t) * t * my + t * t * b.y });
  return { d: `M${s.x},${s.y} Q${mx},${my} ${e.x},${e.y}`, mid: at(0.5), at };
}

const HEAD = 21;
/** Arrowheads on the string from a to b (`at`): `from` / `to`: which ends get one. The tip sits at the
 * pushpin's rim, or, with the strings behind the cards, where the string goes under the card. */
function arrowHeads(at: (t: number) => { x: number; y: number }, arrow: { from: boolean; to: boolean }, cardFrom: Box | null, cardTo: Box | null, trim: number): { d: string; line: string } {
  // Along the string from one end: the first spot that's `far` away from the end and outside `card`.
  const walk = (end: 0 | 1, far: number, card: Box | null) => {
    const e = at(end), t = (i: number) => (end ? 1 - i / 200 : i / 200);
    let i = 0;
    for (; i < 100; i++) {
      const p = at(t(i));
      if (card && p.x > card.x && p.x < card.x + card.w && p.y > card.y && p.y < card.y + card.h) continue;
      if (Math.hypot(p.x - e.x, p.y - e.y) >= far) break;
    }
    return i;
  };
  let d = "", t0 = 0, t1 = 1;
  for (const end of [0, 1] as const) {
    if (!(end ? arrow.to : arrow.from)) {
      const i = walk(end, trim, null) / 200;
      if (end) t1 = 1 - i;
      else t0 = i;
      continue;
    }
    const i = walk(end, 9, end ? cardTo : cardFrom), t = (k: number) => (end ? 1 - k / 200 : k / 200);
    const tip = at(t(i));
    let j = i;
    while (j < 100 && Math.hypot(at(t(j)).x - tip.x, at(t(j)).y - tip.y) < HEAD) j++;
    const back = at(t(j)), l = Math.hypot(tip.x - back.x, tip.y - back.y) || 1;
    const ux = (tip.x - back.x) / l, uy = (tip.y - back.y) / l, bx = tip.x - ux * HEAD, by = tip.y - uy * HEAD, w = HEAD * 0.45;
    d += `M${tip.x},${tip.y}L${bx - uy * w},${by + ux * w}L${bx + ux * 4},${by + uy * 4}L${bx + uy * w},${by - ux * w}Z`;
    if (end) t1 = t(j);
    else t0 = t(j);
  }
  // The string itself between the heads (a piece of the same curve).
  const steps = 24;
  let line = "";
  for (let k = 0; k <= steps; k++) {
    const p = at(t0 + ((t1 - t0) * k) / steps);
    line += `${k ? "L" : "M"}${p.x},${p.y}`;
  }
  return { d, line };
}

type Box = { x: number; y: number; w: number; h: number };
const overlap = (p: Box, q: Box) => Math.max(0, Math.min(p.x + p.w, q.x + q.w) - Math.max(p.x, q.x)) * Math.max(0, Math.min(p.y + p.h, q.y + q.h) - Math.max(p.y, q.y));

/** Where a string's label goes: the middle if it's free, else the free spot along the string nearest
 * to the middle, so it sits in the space between cards instead of on top of one. Nothing free: the
 * spot that covers the least. */
function labelSpot(at: (t: number) => { x: number; y: number }, w: number, h: number, obstacles: Box[]): { x: number; y: number } {
  let best = at(0.5), bestCover = Infinity;
  for (const t of [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.18, 0.82]) {
    const p = at(t);
    const box = { x: p.x - w / 2, y: p.y - h / 2, w, h };
    const cover = obstacles.reduce((sum, o) => sum + overlap(box, o), 0);
    if (cover === 0) return p;
    if (cover < bestCover) {
      best = p;
      bestCover = cover;
    }
  }
  return best;
}

// ---------- strings on top / behind / hidden ----------
type StringMode = "top" | "behind" | "hidden";
const STRING_MODES: StringMode[] = ["top", "behind", "hidden"];
function savedStringMode(): StringMode {
  try {
    const m = localStorage.getItem("pb.strings");
    if (m === "top" || m === "behind" || m === "hidden") return m;
  } catch {}
  return "top";
}
let stringMode: StringMode = savedStringMode();

function setStringMode(m: StringMode, quiet = false) {
  stringMode = m;
  document.documentElement.dataset.strings = m;
  try {
    localStorage.setItem("pb.strings", m);
  } catch {}
  document.querySelectorAll<HTMLElement>("[data-sm]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.sm === m)));
  if (m === "hidden") S.edge = null;
  if (S.board) drawStrings();
  if (!quiet) toast(m === "top" ? "Strings on top" : m === "behind" ? "Strings behind the pins" : "Strings hidden");
}

/** Where the text on these cards is, line by line: boxes in each card's own (untilted) coordinates,
 * plus the card's tilt. Cached per card while its text, size and tilt stay the same, so dragging
 * stays cheap. */
type TextLines = { x: number; y: number; w: number; h: number; tilt: number; boxes: Box[] };
const textCache = new Map<string, { key: string; tilt: number; boxes: Box[] }>();
function textLines(pins: Pin[]): TextLines[] {
  const out: TextLines[] = [];
  for (const p of pins) {
    if (p.kind === "folder" && !p.folded) continue; // an open folder's pins are measured themselves
    const el = pinsEl.querySelector<HTMLElement>(`[data-id="${p.id}"]`);
    if (!el) continue;
    const W = el.offsetWidth, H = el.offsetHeight;
    const tilt = parseFloat(getComputedStyle(el).getPropertyValue("--tilt")) || 0;
    const key = `${W}x${H}@${tilt}|${el.textContent}`;
    let c = textCache.get(p.id);
    if (!c || c.key !== key) {
      // Undo what's on screen right now (zoom, and the card's own rotation/scale) to get card coordinates.
      const m = new DOMMatrix(getComputedStyle(el).transform === "none" ? undefined : getComputedStyle(el).transform);
      const ang = Math.atan2(m.b, m.a), sc = Math.hypot(m.a, m.b) * S.view.z;
      const cos = Math.cos(-ang), sin = Math.sin(-ang);
      const card = el.getBoundingClientRect();
      const cx = card.left + card.width / 2, cy = card.top + card.height / 2;
      const boxes: Box[] = [];
      const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      const range = document.createRange();
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        if (!n.textContent?.trim()) continue;
        const host = n.parentElement;
        if (!host || host.closest("[hidden]") || getComputedStyle(host).visibility === "hidden") continue;
        range.selectNodeContents(n);
        for (const r of range.getClientRects()) {
          const dx = r.left + r.width / 2 - cx, dy = r.top + r.height / 2 - cy;
          const mx = (dx * cos - dy * sin) / sc + W / 2, my = (dx * sin + dy * cos) / sc + H / 2;
          // A tilted line's screen box is a bit bigger than the line; take the tilt back out.
          const s = Math.abs(Math.sin(ang)), k = Math.abs(Math.cos(ang));
          const h = Math.max(1, (r.height - s * r.width) / (k || 1)) / sc, w = r.width / sc;
          // Clipped (scrolled-away) text doesn't count.
          const l = Math.max(0, mx - w / 2), t = Math.max(0, my - h / 2);
          const rw = Math.min(W, mx + w / 2) - l, rh = Math.min(H, my + h / 2) - t;
          if (rw > 1 && rh > 1) boxes.push({ x: l, y: t, w: rw, h: rh });
        }
      }
      c = { key, tilt, boxes };
      textCache.set(p.id, c);
    }
    if (c.boxes.length) out.push({ x: p.x, y: p.y, w: W, h: H, tilt: c.tilt, boxes: c.boxes });
  }
  return out;
}

/** Pins being dragged right now (with what's in them), whose strings are drawn in the live layer. */
let live: Set<string> | null = null;
/** The live layer's outline during a drag: snapped to a coarse grid and only ever growing, so the
 * graphics chip keeps its tiles from frame to frame instead of making new ones for every move. */
let liveBounds: Box | null = null;
/** Strings that just stopped moving: they don't fade over text while they move (that mask would have
 * to be worked out again for every frame), so after the drop their fade comes in softly. `begin` is a
 * time on the string layer's SVG clock, so redrawing in the meantime doesn't restart it. */
let settle: { ids: Set<string>; begin: number; until: number } | null = null;
const SETTLE_S = 0.25;

/** Call before drawStrings() when a drag ends: lets the moved strings' fade come in softly. */
function settleLive() {
  if (!live?.size) return;
  settle = { ids: live, begin: svg.getCurrentTime(), until: performance.now() + SETTLE_S * 1000 + 100 };
}

/** Draws every string again (and ends a drag's live drawing). */
function drawStrings() {
  live = null;
  liveBounds = null;
  sizeCache = null;
  liveSvg.innerHTML = "";
  liveSvg.classList.remove("on");
  paintStrings("all");
}

/** While dragging: the first call hides the strings tied to `moving` in the main layer (just those
 * lines, nothing else is drawn again); every call redraws them in the live layer (and the string
 * being pulled from a pushpin). */
function drawLive(moving: Set<string>) {
  if (!live) {
    live = moving;
    sizeCache ??= new Map();
    liveSvg.classList.add("on");
    for (const layer of [svg, tagsSvg, hitsSvg])
      for (const el of layer.querySelectorAll("[data-ends]")) {
        const [a, b] = el.getAttribute("data-ends")!.split(" ");
        if (moving.has(a) || moving.has(b)) el.setAttribute("visibility", "hidden");
      }
  }
  paintStrings("live");
}

function paintStrings(mode: "all" | "live") {
  const b = S.board!;
  const moving = live ?? new Set<string>();
  const groups = new Map<string, { a: { x: number; y: number; id: string }; b: { x: number; y: number; id: string }; edges: Edge[] }>();
  for (const e of b.edges) {
    const a = anchor(e.from), c = anchor(e.to);
    if (!a || !c || a.id === c.id) continue;
    if (mode === "live" && !moving.has(a.id) && !moving.has(c.id)) continue;
    const key = [a.id, c.id].sort().join("|");
    const g = groups.get(key) ?? { a, b: c, edges: [] };
    g.edges.push(e);
    groups.set(key, g);
  }
  let out = "", tags = "", hits = "";
  // Labels keep off the cards (open folder windows don't count: strings inside them cross them anyway)
  // and off each other.
  const obstacles: Box[] = b.pins.filter((p) => !p.inbox && !p.on && !hidden(p) && !(p.kind === "folder" && !p.folded)).map(rect);
  // Strings on top that cross text are faded there (Settings → Board): a mask that's dark over each
  // line of text, blurred so the string fades out gradually instead of breaking off. The selected
  // string stays fully visible. While dragging, the cards that move don't fade the strings that stay
  // (they're drawn again on drop), and the moving strings use what was measured before the drag.
  let lines: TextLines[] = [];
  if (stringMode === "top" && grid.fade && groups.size && mode !== "live") {
    lines = textLines(b.pins.filter((p) => !p.inbox && !p.on && !hidden(p)));
  }
  const settling = settle && performance.now() < settle.until ? settle : (settle = null);
  let fade = "";
  if (lines.length) {
    const PAD = 4, SOFT = 5, BIG = 1e6, M = 4 * SOFT + 20;
    const x0 = Math.min(...lines.map((c) => c.x)) - M, y0 = Math.min(...lines.map((c) => c.y)) - M;
    const x1 = Math.max(...lines.map((c) => c.x + c.w)) + M, y1 = Math.max(...lines.map((c) => c.y + c.h)) + M;
    const dark = lines
      .map(
        (c) =>
          `<g transform="translate(${c.x},${c.y}) rotate(${c.tilt},${c.w / 2},${c.h / 2})">` +
          c.boxes.map((r) => `<rect x="${r.x - PAD}" y="${r.y - PAD / 2}" width="${r.w + 2 * PAD}" height="${r.h + PAD}" rx="${PAD}"/>`).join("") +
          `</g>`,
      )
      .join("");
    const mask = (id: string, extra = "") =>
      `<mask id="${id}" maskUnits="userSpaceOnUse" x="${-BIG}" y="${-BIG}" width="${2 * BIG}" height="${2 * BIG}">` +
      `<rect x="${-BIG}" y="${-BIG}" width="${2 * BIG}" height="${2 * BIG}" fill="#fff"/><g filter="url(#fade-soft)" fill="#262626">${extra}${dark}</g></mask>`;
    fade =
      `<filter id="fade-soft" filterUnits="userSpaceOnUse" x="${x0}" y="${y0}" width="${x1 - x0}" height="${y1 - y0}"><feGaussianBlur stdDeviation="${SOFT}"/></filter>` +
      mask("over-text") +
      (settling ? mask("over-text-settle", `<animate attributeName="opacity" from="0" to="1" begin="${settling.begin}s" dur="${SETTLE_S}s" fill="freeze"/>`) : "");
  }
  let settled = "";
  let selected = "";
  for (const g of groups.values()) {
    // On top of the cards the string stops at the pushpin's rim, so it looks tied around the pin.
    const path = stringPath(g.a, g.b, stringMode === "top" ? 8 : 0), at = path.at;
    // Arrowheads, seen from g.a to g.b (strings into a folded folder are drawn as one).
    const points = { from: false, to: false };
    for (const e of g.edges) {
      if (!e.arrow || e.arrow === "none") continue;
      const same = anchor(e.from)!.id === g.a.id;
      if (e.arrow === "both" || (e.arrow === "to") === same) points.to = true;
      if (e.arrow === "both" || (e.arrow === "from") === same) points.from = true;
    }
    const card = (id: string) => (stringMode === "behind" && byId(id) ? rect(byId(id)!) : null);
    const heads = points.from || points.to ? arrowHeads(at, points, card(g.a.id), card(g.b.id), stringMode === "top" ? 8 : 0) : null;
    const d = heads?.line ?? path.d;
    const sel = g.edges.some((e) => e.id === S.edge);
    const ids = g.edges.map((e) => e.id).join(" ");
    // data-ends: the pins it's tied to (a drag hides it here while it's drawn in the live layer).
    const ends = `data-ends="${g.a.id} ${g.b.id}"`;
    hits += `<path class="hit" d="${d}" data-edges="${ids}" ${ends}/>`;
    const pair = (cls: string) => `<path class="shadow" d="${d}" ${ends}/><path class="${cls}" d="${d}" ${ends}/>` + (heads && stringMode === "top" ? `<path class="head shadow" d="${heads.d}" ${ends}/><path class="${cls.replace("string", "head")}" d="${heads.d}" ${ends}/>` : "");
    // Behind the cards the heads still go over them, or a string that comes in at a flat angle would
    // hide half of its head under the card it points at.
    if (heads && stringMode !== "top") tags += `<path class="head${sel ? " sel" : ""}" d="${heads.d}" ${ends}/>`;
    if (sel) selected += pair("string sel");
    else if (settling && (settling.ids.has(g.a.id) || settling.ids.has(g.b.id))) settled += pair("string");
    else out += pair("string");
    const labels = g.edges.map((e) => e.label).filter(Boolean) as string[];
    const text = labels.length ? labels.join(", ") : g.edges.length > 1 ? `×${g.edges.length}` : "";
    if (text) {
      const w = Math.min(220, text.length * 7 + 18);
      const spot = labelSpot(at, w, 22, obstacles);
      obstacles.push({ x: spot.x - w / 2, y: spot.y - 11, w, h: 22 });
      tags += `<g class="tag" data-edges="${ids}" ${ends} transform="translate(${spot.x - w / 2},${spot.y - 11})"><rect width="${w}" height="22" rx="11"/><text x="${w / 2}" y="15">${esc(text)}</text></g>`;
    }
  }
  out = fade ? `${fade}<g mask="url(#over-text)">${out}</g>${settled ? `<g mask="url(#over-text-settle)">${settled}</g>` : ""}${selected}` : out + settled + selected;
  if (mode === "live") {
    if (rubber) out += `<path class="string rubber" d="${stringPath({ x: rubber.x1, y: rubber.y1 }, { x: rubber.x2, y: rubber.y2 }).d}"/>`;
    const ends: { x: number; y: number }[] = [...groups.values()].flatMap((g) => [g.a, g.b]);
    if (rubber) ends.push({ x: rubber.x1, y: rubber.y1 }, { x: rubber.x2, y: rubber.y2 });
    if (ends.length) {
      const G = 256, M = 120; // (M: the strings' sag, shadows and labels)
      const lx = Math.floor((Math.min(...ends.map((p) => p.x)) - M) / G) * G, ly = Math.floor((Math.min(...ends.map((p) => p.y)) - M) / G) * G;
      const hx = Math.ceil((Math.max(...ends.map((p) => p.x)) + M) / G) * G, hy = Math.ceil((Math.max(...ends.map((p) => p.y)) + M) / G) * G;
      const o = liveBounds;
      liveBounds = o ? { x: Math.min(o.x, lx), y: Math.min(o.y, ly), w: Math.max(o.x + o.w, hx) - Math.min(o.x, lx), h: Math.max(o.y + o.h, hy) - Math.min(o.y, ly) } : { x: lx, y: ly, w: hx - lx, h: hy - ly };
      const lb = liveBounds;
      out = `<rect class="bounds" x="${lb.x}" y="${lb.y}" width="${lb.w}" height="${lb.h}" fill="transparent"/>` + out;
    }
    // The moving strings' labels ride along on top (their click areas come back on drop).
    liveSvg.innerHTML = out + `<g class="live-tags">${tags}</g>`;
    if (S.edge && groups.size && [...groups.values()].some((g) => g.edges.some((e) => e.id === S.edge))) edgeTools();
    return;
  }
  if (rubber && mode === "all") out += `<path class="string rubber" d="${stringPath({ x: rubber.x1, y: rubber.y1 }, { x: rubber.x2, y: rubber.y2 }).d}"/>`;
  svg.innerHTML = out;
  hitsSvg.innerHTML = hits;
  tagsSvg.innerHTML = tags;
  edgeTools();
}

const NEXT_ARROW: Record<Arrow, Arrow> = { none: "to", to: "from", from: "both", both: "none" };

/** The little "Remove string / Label" bar on a selected string. */
function edgeTools() {
  document.getElementById("edge-tools")?.remove();
  if (!S.edge || !S.board) return;
  const e = S.board.edges.find((x) => x.id === S.edge);
  if (!e) return (S.edge = null);
  const a = anchor(e.from), c = anchor(e.to);
  if (!a || !c) return;
  const { mid } = stringPath(a, c);
  const bar = h("div", { id: "edge-tools", class: "hud" });
  bar.innerHTML = `<button data-l>Label…</button><button data-w title="Arrowhead: one end, the other, both, none">Arrow</button><button data-r>Cut string</button>`;
  bar.querySelector("[data-w]")!.addEventListener("click", () => run(() => api.connect(S.board!.id, e.from, e.to, undefined, NEXT_ARROW[e.arrow ?? "none"])));
  bar.style.left = `${mid.x}px`;
  bar.style.top = `${mid.y + 18}px`;
  bar.querySelector("[data-r]")!.addEventListener("click", () => run(() => api.disconnect(S.board!.id, e.id)).then(() => (S.edge = null)));
  bar.querySelector("[data-l]")!.addEventListener("click", async () => {
    const v = await dialog("Label the string", [{ name: "label", label: "Label", value: e.label ?? "" }]);
    if (v) run(() => api.connect(S.board!.id, e.from, e.to, v.label));
  });
  baked.append(bar);
}

// ---------- talking to the backend ----------
interface RunOpts {
  /** false: don't put this on the undo list (undo/redo themselves). */
  record?: boolean;
  /** Steps with the same key in a row become one undo step (a drag + drop into a folder, arrow nudges). */
  merge?: string;
}

async function run<T extends { board: Board }>(f: () => Promise<T>, opts: RunOpts = {}): Promise<T | null> {
  S.busy++;
  const base = S.base;
  try {
    const r = await f();
    if (opts.record !== false && base && r.board.id === base.id) record(base, r.board, opts.merge ?? groupKey);
    setBoard(r.board);
    return r;
  } catch (err) {
    toast(String(err), "error");
    if (S.board) reload();
    return null;
  } finally {
    S.busy--;
  }
}

// ---------- undo / redo ----------
// Every change made through run() is compared with the board as it was saved before, and the
// pins and lines that differ are kept (before and after). Undo puts the "before" versions back
// through put_back, redo the "after" ones. Only those ids are touched, so changes the CLI or
// Claude make to other pins in between stay.
type Snap = { pins: Map<string, Pin | null>; edges: Map<string, Edge | null> };
interface Step { label: string; before: Snap; after: Snap; key?: string; t: number }
const history = new Map<string, { undo: Step[]; redo: Step[] }>();
let groupKey: string | undefined;

function hist(board = S.board?.id ?? "") {
  let x = history.get(board);
  if (!x) history.set(board, (x = { undo: [], redo: [] }));
  return x;
}

/** The Undo and Redo buttons (touch screens have no Ctrl+Z): greyed out when there's nothing to do. */
function undoButtons() {
  const hs = hist();
  for (const [id, steps, name] of [["b-undo", hs.undo, "Undo"], ["b-redo", hs.redo, "Redo"]] as const) {
    const b = $(id) as HTMLButtonElement, st = steps[steps.length - 1];
    b.disabled = !st;
    b.title = b.ariaLabel = st ? `${name} ${st.label}` : name;
  }
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function stepLabel(st: Step): string {
  const added = [...st.before.pins].filter(([, v]) => !v).length;
  const removed = [...st.after.pins].filter(([, v]) => !v).length;
  if (added && !removed) return added === 1 ? "add pin" : `add ${added} pins`;
  if (removed && !added) return removed === 1 ? "remove pin" : `remove ${removed} pins`;
  if (!st.before.pins.size) return "string";
  const keys = new Set<string>();
  for (const [id, a] of st.before.pins) {
    const b = st.after.pins.get(id);
    if (!a || !b) continue;
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)]) as Set<keyof Pin>) {
      if (k !== "updated" && (a[k] || b[k]) && !same(a[k], b[k])) keys.add(k); // absent, false and "" count as the same
    }
  }
  if ([...keys].every((k) => k === "x" || k === "y")) return "move";
  if (keys.has("on")) return "subpin";
  if (keys.has("parent")) return "move into folder";
  if (keys.has("folded")) return "fold";
  if (keys.has("color") && keys.size === 1) return "colour";
  if (keys.has("remind")) return "reminder";
  if ((keys.has("w") || keys.has("h")) && [...keys].every((k) => ["w", "h", "x", "y"].includes(k))) return "resize";
  return "edit";
}

function record(a: Board, b: Board, key?: string) {
  const st: Step = { label: "", before: { pins: new Map(), edges: new Map() }, after: { pins: new Map(), edges: new Map() }, key, t: Date.now() };
  const ap = new Map(a.pins.map((p) => [p.id, p])), bp = new Map(b.pins.map((p) => [p.id, p]));
  for (const id of new Set([...ap.keys(), ...bp.keys()])) {
    const x = ap.get(id) ?? null, y = bp.get(id) ?? null;
    if (same(x, y)) continue;
    st.before.pins.set(id, x && structuredClone(x));
    st.after.pins.set(id, y && structuredClone(y));
  }
  const ae = new Map(a.edges.map((e) => [e.id, e])), be = new Map(b.edges.map((e) => [e.id, e]));
  for (const id of new Set([...ae.keys(), ...be.keys()])) {
    const x = ae.get(id) ?? null, y = be.get(id) ?? null;
    if (same(x, y)) continue;
    st.before.edges.set(id, x && { ...x });
    st.after.edges.set(id, y && { ...y });
  }
  if (!st.before.pins.size && !st.before.edges.size) return;
  const hs = hist(b.id);
  const last = hs.undo[hs.undo.length - 1];
  if (key && last?.key === key && st.t - last.t < 30000) {
    // Same gesture: keep the oldest "before" and the newest "after" of every id.
    for (const k of ["pins", "edges"] as const) {
      for (const [id, v] of st.before[k] as Map<string, any>) if (!last.before[k].has(id)) (last.before[k] as Map<string, any>).set(id, v);
      for (const [id, v] of st.after[k] as Map<string, any>) (last.after[k] as Map<string, any>).set(id, v);
      for (const [id, v] of [...last.before[k]] as [string, any][]) if (same(v, last.after[k].get(id))) { last.before[k].delete(id); last.after[k].delete(id); }
    }
    last.t = st.t;
    if (!last.before.pins.size && !last.before.edges.size) hs.undo.pop();
    else last.label = stepLabel(last);
  } else {
    st.label = stepLabel(st);
    hs.undo.push(st);
    if (hs.undo.length > 100) hs.undo.shift();
  }
  hs.redo = [];
  undoButtons();
}

/** Runs several changes as one undo step. */
async function grouped<T>(f: () => Promise<T>): Promise<T> {
  const outer = groupKey;
  groupKey = outer ?? `g${Date.now()}${Math.random()}`;
  try {
    return await f();
  } finally {
    groupKey = outer;
  }
}

async function applySnap(target: Snap) {
  const b = S.board!.id;
  const pins = [...target.pins.values()].filter(Boolean) as Pin[];
  const dropPins = [...target.pins].filter(([, v]) => !v).map(([k]) => k);
  const edges = [...target.edges.values()].filter(Boolean) as Edge[];
  const dropEdges = [...target.edges].filter(([, v]) => !v).map(([k]) => k);
  const r = await run(() => api.putBack(b, pins, dropPins, edges, dropEdges), { record: false });
  if (r) select(topLevel(pins.filter((p) => !p.inbox && !hidden(p)).map((p) => p.id)));
  return !!r;
}

async function undo() {
  if (!S.board) return;
  const hs = hist();
  const st = hs.undo.pop();
  if (!st) return toast("Nothing to undo");
  if (await applySnap(st.before)) hs.redo.push(st);
  else hs.undo.push(st);
  undoButtons();
}

async function redo() {
  if (!S.board) return;
  const hs = hist();
  const st = hs.redo.pop();
  if (!st) return toast("Nothing to redo");
  if (await applySnap(st.after)) hs.undo.push(st);
  else hs.redo.push(st);
  undoButtons();
}

let lastRem = "";
function setBoard(b: Board) {
  const newBoard = S.board?.id !== b.id;
  if (!newBoard && S.board && b.rev < S.board.rev) return; // an older answer
  S.board = b;
  S.base = structuredClone(b);
  floating.clear();
  updateTrash();
  if (newBoard) {
    undoButtons();
    if (!keepTrail) trail = [];
    if (sound.id && !sound.id.startsWith(`${b.id}/`)) stopSound();
    rendered.clear();
    pinsEl.innerHTML = "";
    S.selected.clear();
    S.edge = null;
    try {
      localStorage.setItem("pb.board", b.id);
    } catch {}
  }
  // Reminders set, changed, or gone with their pin.
  const rem = b.id + JSON.stringify(b.pins.filter((p) => p.remind).map((p) => [p.id, p.title, p.text, p.remind]));
  if (rem !== lastRem) {
    lastRem = rem;
    reloadReminders();
  }
  render();
  if (newBoard) {
    let v: typeof S.view | null = null;
    try {
      v = JSON.parse(localStorage.getItem(`pb.view.${b.id}`) ?? "null");
    } catch {}
    if (v && Number.isFinite(v.z)) {
      S.view = v;
      applyView();
    } else requestAnimationFrame(fit);
    loadPeeks();
    updateBack();
  }
}

async function reload() {
  if (!S.board) return;
  try {
    const b = await api.openBoard(S.board.id);
    if (b.rev !== S.board.rev || b.id !== S.board.id) setBoard(b);
  } catch (err) {
    toast(String(err), "error");
  }
}

async function openBoard(id?: string) {
  try {
    setBoard(await api.openBoard(id));
    refreshBoards();
  } catch (err) {
    toast(String(err), "error");
  }
}

async function refreshBoards() {
  try {
    S.boards = await api.listBoards();
    updateBack();
    if (boardsOpen) renderBoards();
  } catch {}
}

// ---------- adding things ----------
/** New notes and the undo key of their creation: the first text typed joins that step. */
const freshNotes = new Map<string, string>();

async function addNote(at = centre(), parent?: string) {
  const key = `note${Date.now()}${Math.random()}`;
  const r = await run(() => api.addPin(S.board!.id, { kind: "note", text: "", x: at.x - 110, y: at.y - 60, parent }), { merge: key });
  if (r?.pin) {
    freshNotes.set(r.pin.id, key);
    select([r.pin.id]);
    editNote(r.pin.id);
  }
}

async function addLink(at = centre(), url = "") {
  const v = await dialog("Pin a web link", [
    { name: "url", label: "Address", type: "url", value: url, placeholder: "https://…" },
    { name: "title", label: "Title (optional)" },
  ], "Pin");
  if (!v || !v.url.trim()) return;
  const u = /^[a-z][a-z0-9+.-]*:/i.test(v.url.trim()) ? v.url.trim() : `https://${v.url.trim()}`;
  pinLink({ url: u, title: v.title, x: at.x - 130, y: at.y - 50 });
}

/** Pins a web link and (Settings → Board) loads its preview: title, description, picture. Both are
 * one undo step. */
async function pinLink(pin: Omit<NewPin, "kind">) {
  const merge = groupKey ?? `link${Date.now()}${Math.random()}`;
  const r = await run(() => api.addPin(S.board!.id, { kind: "link", ...pin }), { merge });
  if (r?.pin && grid.previews && /^https?:/i.test(pin.url ?? "")) loadPreviews([r.pin.id], { merge });
}

const loadingLinks = new Set<string>();
/** Loads the previews of links, one after the other. Without `say`, a page without one is fine. */
async function loadPreviews(ids: string[], opts: { merge?: string; again?: boolean; say?: boolean } = {}) {
  const board = S.board!.id;
  let failed = "";
  ids.forEach((id) => loadingLinks.add(id));
  render();
  for (const id of ids) {
    let c: Change | null = null;
    try {
      c = await api.linkPreview(board, id, !!opts.again);
    } catch (err) {
      failed ||= String(err);
    }
    loadingLinks.delete(id);
    if (S.board?.id !== board) continue;
    // Loading took a while: only what the preview changed counts for undo, not what was done meanwhile.
    if (c && c.board.rev >= S.board.rev) await run(async () => c!, { merge: opts.merge });
    else if (c) await reload();
    render();
  }
  if (failed && opts.say) toast(`No preview: ${failed}`, "error");
}

let pictureFor = "";
$("file-link").addEventListener("change", (e) => {
  const input = e.target as HTMLInputElement, file = input.files?.[0], id = pictureFor;
  input.value = "";
  if (!file || !S.board) return;
  const board = S.board.id, reader = new FileReader();
  reader.onload = () => run(() => api.linkPicture(board, id, file.name, String(reader.result)));
  reader.readAsDataURL(file);
});

/** Where we run: the desktop app, the Android app, or a browser (the server's page / dev preview). */
let platform: "desktop" | "android" | "web" = "web";

/** The File button: desktop app → the system's file dialog, pinning the files where they are (a
 * link to them on this computer). Phones and the server page → the file chooser, copying the files
 * into the board (so they travel with it). */
async function addFiles(at = centre()) {
  if (platform === "desktop") {
    try {
      const paths = await api.pickPaths("Pin files", false);
      if (paths.length) run(() => api.addPaths(S.board!.id, paths, at.x - 120, at.y - 40));
    } catch (err) {
      toast(`No file dialog (${err}); type the path instead.`, "error");
      addPath(at);
    }
    return;
  }
  uploadFiles(at);
}

/** Desktop: a folder on this computer, chosen in the system's dialog. */
async function addFolder(at = centre()) {
  try {
    const paths = await api.pickPaths("Pin folders", true);
    if (paths.length) run(() => api.addPaths(S.board!.id, paths, at.x - 120, at.y - 40));
  } catch (err) {
    toast(String(err), "error");
  }
}

/** Desktop: files copied into the board (they sync to your other devices, unlike pinned paths). */
async function copyFilesIn(at = centre()) {
  try {
    const paths = await api.pickPaths("Copy files into the board", false);
    if (paths.length) run(() => api.importLocal(S.board!.id, paths, at.x - 120, at.y - 40));
  } catch (err) {
    toast(String(err), "error");
  }
}

/** The page's file chooser (phones, the server page): copies the chosen files into the board. */
let uploadAt = { x: 0, y: 0 };
function uploadFiles(at = centre()) {
  uploadAt = at;
  ($("file-any") as HTMLInputElement).click();
}
async function importFiles(files: File[], at: { x: number; y: number }, parent?: string) {
  if (!files.length || !S.board) return;
  const board = S.board.id;
  const big = files.length > 1 || files.some((f) => f.size > 8 << 20);
  if (big) toast(`Copying ${files.length === 1 ? `"${files[0].name}"` : `${files.length} files`} into the board…`, "info");
  await grouped(async () => {
    for (const [i, f] of files.entries()) await run(() => api.importFile(board, f, at.x - 120 + i * 30, at.y - 40 + i * 30, parent));
  });
}

async function addPath(at = centre()) {
  const v = await dialog("Pin a file or folder", [
    { name: "path", label: "Path on this computer", placeholder: "/home/you/Projects/thing  or  C:\\Users\\you\\file.pdf" },
  ], "Pin", "Tip: you can also drop files and folders onto the board.");
  if (!v || !v.path.trim()) return;
  run(() => api.addPaths(S.board!.id, [v.path.trim()], at.x - 120, at.y - 40));
}

function readAsDataUrl(f: Blob): Promise<string> {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error);
    r.readAsDataURL(f);
  });
}

async function addImages(files: File[], at = centre(), parent?: string) {
  let i = 0;
  for (const f of files) {
    if (!f.type.startsWith("image/")) continue;
    // Big ones take the way files take (in parts), not one huge message.
    if (f.size > 8 << 20) {
      await importFiles([f], { x: at.x - 10 + i * 30, y: at.y - 60 + i * 30 }, parent);
      i++;
      continue;
    }
    const data = await readAsDataUrl(f);
    await run(() => api.importImage(S.board!.id, f.name || "pasted.png", data, at.x - 130 + i * 30, at.y - 100 + i * 30, parent));
    i++;
  }
}

async function newFolder() {
  const ids = topLevel([...S.selected]);
  const v = await dialog(ids.length ? `Folder for ${ids.length} pin${ids.length === 1 ? "" : "s"}` : "New folder", [{ name: "name", label: "Name", value: "" }], "Make folder");
  if (!v || !v.name.trim()) return;
  const c = centre();
  const r = await run(() => api.makeFolder(S.board!.id, v.name.trim(), ids, c.x - 240, c.y - 160));
  if (r?.pin) select([r.pin.id]);
}

// ---------- selection, editing ----------
function select(ids: string[], add = false) {
  if (!add) S.selected.clear();
  for (const id of ids) S.selected.add(id);
  S.edge = null;
  for (const el of pinsEl.querySelectorAll<HTMLElement>("[data-id]")) el.classList.toggle("selected", S.selected.has(el.dataset.id!));
  edgeTools();
  svg.querySelectorAll(".string.sel").forEach((x) => x.classList.remove("sel"));
}

/** Selected pins minus those whose folder or card is selected too (it takes them along). */
function topLevel(ids: string[]): string[] {
  const set = new Set(ids);
  return ids.filter((id) => {
    const on = byId(id)?.on;
    if (on && set.has(on)) return false;
    let f = byId(id)?.parent;
    while (f) {
      if (set.has(f)) return false;
      f = byId(f)?.parent;
    }
    return true;
  });
}

function editNote(id: string) {
  const p = byId(id);
  const el = pinsEl.querySelector<HTMLElement>(p?.on ? `.subpin[data-id="${id}"]` : `[data-id="${id}"] .paper`);
  if (!p || !el) return;
  const ta = h("textarea", { class: "note-edit", "aria-label": "Note text", placeholder: p.on ? "Subpin" : "Write here.  - [ ] makes a checkbox" });
  ta.value = p.text ?? "";
  const body = el.querySelector(".body");
  if (body) body.replaceWith(ta);
  else el.querySelector(".sp-text")?.append(ta);
  ta.focus();
  const grow = () => {
    ta.style.height = "auto";
    ta.style.height = `${Math.max(p.on ? 26 : 90, ta.scrollHeight + 2)}px`;
  };
  grow();
  ta.addEventListener("input", grow);
  let done = false;
  const finish = (save: boolean) => {
    if (done) return;
    done = true;
    rendered.delete(id);
    const merge = freshNotes.get(id);
    freshNotes.delete(id);
    // A subpin left empty goes again.
    if (p.on && !p.title && !(save ? ta.value : p.text ?? "").trim()) run(() => api.removePins(S.board!.id, [id]), { merge });
    else if (save && ta.value !== (p.text ?? "")) run(() => api.updatePin(S.board!.id, id, { text: ta.value }), { merge });
    else if (!save && !p.text && !p.title) run(() => api.removePins(S.board!.id, [id]), { merge });
    else render();
  };
  ta.addEventListener("blur", () => finish(true));
  // Enter ends a subpin. (Phone keyboards may still be composing the word: then only the line break
  // itself says that it was Enter.)
  let shift = false;
  if (p.on)
    ta.addEventListener("beforeinput", (e) => {
      if (shift || (e.inputType !== "insertLineBreak" && e.inputType !== "insertParagraph")) return;
      e.preventDefault();
      finish(true);
    });
  ta.addEventListener("keydown", (e) => {
    e.stopPropagation();
    shift = e.shiftKey;
    if (e.key === "Escape") finish(false);
    if (e.key === "Enter" && !e.isComposing && (e.ctrlKey || e.metaKey || (p.on && !e.shiftKey))) {
      e.preventDefault();
      finish(true);
    }
  });
  ta.addEventListener("pointerdown", (e) => e.stopPropagation());
}

/** A new subpin on a pin (or beside the subpin `id`), ready to write in. */
async function addSub(id: string) {
  const p = byId(id);
  if (!p || p.kind === "folder") return;
  const key = `sub${Date.now()}${Math.random()}`;
  const r = await run(() => api.addPin(S.board!.id, { kind: "note", text: "", on: p.on ?? id }), { merge: key });
  if (!r?.pin) return;
  freshNotes.set(r.pin.id, key);
  select([r.pin.id]);
  editNote(r.pin.id);
}

/** Pins waiting for a click on the pin they become subpins of. */
let sticking: string[] | null = null;
function startStick(ids: string[]) {
  if (S.connect) stopConnect();
  sticking = ids;
  document.getElementById("connect-bar")?.remove();
  const bar = h("div", { id: "connect-bar", class: "hud", role: "status" }, `<span>${touchUi() ? "Tap" : "Click"} the pin to stick ${ids.length === 1 ? "it" : "them"} to</span><button>Cancel</button>`);
  bar.querySelector("button")!.addEventListener("click", stopStick);
  document.body.append(bar);
  render();
}
function stopStick() {
  sticking = null;
  document.getElementById("connect-bar")?.remove();
  render();
}
async function stickTo(host: string) {
  const ids = sticking!, b = S.board!.id;
  const to = byId(host)?.on ?? host;
  if (byId(to)?.kind === "folder") return toast("Subpins go on the other pins, not on folders");
  stopStick();
  await grouped(async () => {
    for (const id of ids) if (id !== to && byId(id)?.on !== to) await run(() => api.setOn(b, id, to));
  });
}

async function editPin(id: string) {
  const p = byId(id);
  if (!p) return;
  if (boardRef(p)) return renameBoard(boardRef(p)!);
  if (p.remind?.clock) return remindPin(id);
  const f = [{ name: "title", label: p.kind === "folder" ? "Name" : "Title", value: p.title ?? "" }];
  if (p.kind === "note") f.push({ name: "text", label: "Text", value: p.text ?? "", type: "textarea" } as any);
  if (p.kind === "link") f.push({ name: "text", label: "Description", value: p.text ?? "", type: "textarea" } as any);
  if (p.kind === "link" || (p.kind === "image" && !p.asset)) f.push({ name: "url", label: "Address", value: p.url ?? "" });
  if ((p.kind === "file" && !p.asset) || p.kind === "dir") f.push({ name: "path", label: "Path", value: p.path ?? "" });
  const v = await dialog(`Edit ${p.kind}`, f, "Save");
  if (!v) return;
  if (p.kind !== "link" || v.url.trim() === (p.url ?? "")) return void run(() => api.updatePin(S.board!.id, id, v));
  // Another address: the old page's picture goes, and what came from that page (left as it was) is
  // replaced by the new one's.
  const merge = `edit${Date.now()}`, again = !!p.asset && v.title === (p.title ?? "") && v.text === (p.text ?? "");
  if ((await run(() => api.updatePin(S.board!.id, id, { ...v, asset: "" }), { merge })) && grid.previews) loadPreviews([id], { merge, again });
}

async function removeSelected() {
  const ids = [...S.selected];
  if (!ids.length || !S.board) return;
  const board = S.board.id;
  const r = await run(() => api.removePins(board, ids));
  if (r) {
    refreshBoards();
    const boards = r.removed.pins.filter((p) => boardRef(p)).length;
    toast(`Removed ${boards === 1 && ids.length === 1 ? `the pin of "${label(r.removed.pins[0])}" (the board stays in your boards list)` : ids.length === 1 ? `"${label(r.removed.pins.find((p) => p.id === ids[0]))}"` : `${ids.length} pins`}`, "info", { label: "Undo", run: undo });
  }
}

// ---------- trash (deletion history) ----------
// Every removal (here, `recolo rm`, Claude, other devices) lands in the board's trash for 30 days.
// The can sits in the bottom-left corner: click it (or T) for the list, drop pins on it to remove them.
let trashWin: HTMLElement | null = null;

/** Whether the screen point is over the trash can. */
function onTrash(x: number, y: number): boolean {
  const r = $("trash").querySelector(".bin")!.getBoundingClientRect();
  return r.width > 0 && x >= r.left - 6 && x <= r.right + 6 && y >= r.top - 6 && y <= r.bottom + 6;
}

/** The small icon for a pin's kind (what lies in the bin). */
function kindIcon(p?: Pin): string {
  if (!p) return "";
  if (isVideo(p)) return icons.video;
  if (isAudio(p)) return icons.sound;
  if (boardRef(p)) return icons.boards;
  if (p.remind?.clock) return icons.alarm;
  return ({ note: icons.note, link: icons.link, image: icons.image, file: icons.file, dir: icons.dir, folder: icons.dir } as Record<string, string>)[p.kind] ?? icons.note;
}

/** The trash can, drawn like a desktop icon: a see-through bin with the last removed thing in it. */
function binSvg(last?: Pin): string {
  const stuff = last
    ? `<g class="bin-stuff">${kindIcon(last).replace("<svg ", '<svg x="17" y="2" width="30" height="30" ')}</g>`
    : "";
  return `<svg viewBox="0 0 64 64" aria-hidden="true"><defs>
<linearGradient id="bin-front" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#dfe9f3" stop-opacity=".75"/><stop offset=".35" stop-color="#ffffff" stop-opacity=".45"/><stop offset=".7" stop-color="#c3d3e3" stop-opacity=".55"/><stop offset="1" stop-color="#8ea4ba" stop-opacity=".8"/></linearGradient>
<linearGradient id="bin-back" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#7f93a8" stop-opacity=".55"/><stop offset="1" stop-color="#4c5f73" stop-opacity=".7"/></linearGradient></defs>
<ellipse cx="32" cy="60" rx="17" ry="2.6" fill="#000" opacity=".28"/>
<path d="M9 15 L15 57 Q32 62 49 57 L55 15 Z" fill="url(#bin-back)"/>
${stuff}
<path d="M9 15 Q32 21 55 15 L49 57 Q32 62 15 57 Z" fill="url(#bin-front)" stroke="#55687c" stroke-width="1.2" stroke-linejoin="round"/>
<path d="M20 24 L22.5 55 M32 25.5 L32 58 M44 24 L41.5 55" stroke="#ffffff" stroke-opacity=".55" stroke-width="1.6" fill="none"/>
<path d="M20 24 L22.5 55 M32 25.5 L32 58 M44 24 L41.5 55" stroke="#55687c" stroke-opacity=".35" stroke-width=".7" fill="none" transform="translate(1 0)"/>
<ellipse cx="32" cy="15" rx="23" ry="4.2" fill="none" stroke="#55687c" stroke-width="1.6"/>
<ellipse cx="32" cy="15" rx="21.5" ry="3" fill="none" stroke="#ffffff" stroke-opacity=".8" stroke-width="1"/>
<path d="M13 20 Q15 40 18 54" stroke="#fff" stroke-opacity=".7" stroke-width="2.2" fill="none" stroke-linecap="round"/></svg>`;
}

let trashLast: string | null = null;
function updateTrash() {
  const trash = S.board?.trash ?? [];
  const last = trash[trash.length - 1];
  const el = $("trash");
  el.dataset.title = trash.length
    ? `Trash%: ${trash.length} removal${trash.length === 1 ? "" : "s"}, click to put them back; drag pins here to remove them`
    : "Trash%: empty; drag pins here to remove them";
  keyTitles();
  el.classList.toggle("full", !!last);
  el.dataset.kind = last?.pins[0]?.kind ?? "";
  const key = last ? `${S.board!.id}/${last.id}` : "";
  if (key !== trashLast) {
    el.querySelector(".bin")!.innerHTML = binSvg(last?.pins[0]);
    // Something new went in: it drops into the bin.
    if (last && trashLast && trashLast.split("/")[0] === S.board!.id) {
      el.classList.remove("dropped");
      void el.offsetWidth;
      el.classList.add("dropped");
    }
    trashLast = key;
  }
  if (trashWin?.isConnected) renderTrash();
}

const WHO: Record<string, string> = { app: "in the app", cli: "with recolo (command line)", claude: "by Claude", web: "on the server's web page" };

function ago(t: number): string {
  const s = (Date.now() - t) / 1000;
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  const d = new Date(t), today = new Date();
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === today.toDateString()) return `today ${time}`;
  if (d.toDateString() === new Date(Date.now() - 864e5).toDateString()) return `yesterday ${time}`;
  return `${d.toLocaleDateString([], { day: "numeric", month: "short" })} ${time}`;
}

function renderTrash() {
  const list = trashWin?.querySelector(".trash-list");
  if (!list || !S.board) return;
  const items = [...(S.board.trash ?? [])].reverse();
  trashWin!.querySelector<HTMLButtonElement>("#t-empty")!.disabled = !items.length;
  list.innerHTML = items.length
    ? items
        .map((t) => {
          const first = t.pins[0];
          const more = t.pins.length > 1 ? ` <span class="t-more">+ ${t.pins.length - 1} more</span>` : "";
          const icon = kindIcon(first);
          const who = t.by ? WHO[t.by] ?? `on ${t.by}` : "";
          return `<li data-t="${t.id}"><span class="t-icon">${icon}</span><span class="t-what"><b>${esc(label(first))}</b>${more}<small>${esc(ago(t.at))}${who ? ` · ${esc(who)}` : ""}</small></span>` +
            `<button data-restore>Put back</button><button data-purge title="Delete for good">Delete</button></li>`;
        })
        .join("")
    : `<li class="t-none">The trash is empty.</li>`;
}

/** A button that asks once more ("Sure?") before doing something that can't be undone. */
function twoStep(b: HTMLButtonElement, ask: string, f: () => void) {
  if (b.dataset.sure) return f();
  const was = b.textContent;
  b.dataset.sure = "1";
  b.textContent = ask;
  b.classList.add("sure");
  setTimeout(() => {
    if (!b.isConnected) return;
    delete b.dataset.sure;
    b.textContent = was;
    b.classList.remove("sure");
  }, 3000);
}

function showTrash() {
  if (!S.board) return;
  if (trashWin?.isConnected) return closeDialog();
  dialog("Trash", [], "Close", `<ul class="trash-list"></ul><div class="t-foot"><small>Removed pins stay here for 30 days.</small><button id="t-empty">Empty trash</button></div>`, { cancel: false, wide: true });
  trashWin = document.querySelector<HTMLElement>(".pb-dialog");
  if (!trashWin) return;
  trashWin.classList.add("trash-win");
  renderTrash();
  const board = S.board.id;
  trashWin.addEventListener("click", async (e) => {
    const b = (e.target as Element).closest("button");
    const id = b?.closest<HTMLElement>("li[data-t]")?.dataset.t;
    if (!b) return;
    if (b.id === "t-empty") return twoStep(b, "Sure? Can't undo", () => run(() => api.trashPurge(board, null), { record: false }));
    if (!id) return;
    if (b.matches("[data-purge]")) return twoStep(b, "Sure?", () => run(() => api.trashPurge(board, [id]), { record: false }));
    if (b.matches("[data-restore]")) {
      const t = S.board?.trash?.find((x) => x.id === id);
      const r = await run(() => api.trashRestore(board, id));
      if (r && t) {
        const back = t.pins.map((p) => p.id).filter((pid) => byId(pid));
        select(back);
        toast(`Put back "${label(t.pins[0])}"${t.pins.length > 1 ? ` and ${t.pins.length - 1} more` : ""}`, "info", { label: "Show", run: () => fitTo(back.map(byId).filter((p): p is Pin => !!p && !hidden(p))) });
      }
    }
  });
}

function label(p?: Pin) {
  if (!p) return "";
  if (boardRef(p) && !p.title) return boardName(boardRef(p)!) ?? "Board";
  if (p.remind?.clock) return p.title || "Alarm";
  return p.title || (p.text ?? "").split("\n").find((l) => l.trim())?.replace(/^\s*[-*] \[.\]\s?/, "").slice(0, 40) || domain(p.url) || baseName(p.path) || plainAsset(p.asset) || p.kind;
}


async function toggleCheck(id: string, line: number, on: boolean) {
  const p = byId(id);
  if (!p) return;
  const lines = (p.text ?? "").split("\n");
  lines[line] = lines[line].replace(/\[( |x|X)\]/, on ? "[x]" : "[ ]");
  run(() => api.updatePin(S.board!.id, id, { text: lines.join("\n") }));
}

function openPin(id: string) {
  const p = byId(id);
  if (!p) return;
  if (p.remind?.clock) return remindPin(id);
  if (p.kind === "note") return editNote(id);
  if (p.kind === "folder") return run(() => api.fold(S.board!.id, id, !p.folded));
  if (p.kind === "image") return viewPicture(id);
  if (isVideo(p)) return playVideo(id);
  if (isAudio(p)) return playSound(id);
  if (boardRef(p)) return enterBoard(boardRef(p)!);
  if (grid.tube && youtube(p.url)) return playTube(id);
  openExternal(id);
}

// ---------- sounds: one plays at a time, shown on its card ----------
const sound = { el: new Audio(), id: "" };
function playSound(id: string) {
  const p = byId(id), key = `${S.board!.id}/${id}`;
  if (!p) return;
  if (sound.id === key) return sound.el.paused ? void sound.el.play().catch(() => {}) : sound.el.pause();
  stopSound();
  sound.id = key;
  sound.el.src = videoSrc(p);
  sound.el.play().catch(() => {});
}
function stopSound() {
  sound.el.pause();
  sound.id = "";
  showSound();
}
function showSound() {
  pinsEl.querySelectorAll<HTMLElement>(".card.audio").forEach((card) => {
    const on = sound.id === `${S.board?.id}/${(card.closest(CARD) as HTMLElement).dataset.id}`;
    const btn = card.querySelector<HTMLElement>("[data-listen]")!, playing = on && !sound.el.paused;
    if (!on && !card.classList.contains("on")) return;
    card.classList.toggle("on", on);
    btn.textContent = playing ? "❚❚" : "▶";
    btn.classList.toggle("playing", playing);
    btn.title = playing ? "Pause" : "Play";
    btn.setAttribute("aria-label", btn.title);
    const p = byId((card.closest(CARD) as HTMLElement).dataset.id!), secs = p ? soundName(p).secs : 0;
    const at = sound.el.currentTime, all = Number.isFinite(sound.el.duration) ? sound.el.duration : Math.max(secs, at);
    card.querySelector<HTMLElement>(".a-bar i")!.style.width = on && all ? `${(at / all) * 100}%` : "0";
    card.querySelector<HTMLElement>(".a-time")!.innerHTML = on ? `${minSec(at)}${all ? ` / ${minSec(all)}` : ""}` : secs ? minSec(secs) : icons.sound;
  });
}
["play", "pause", "timeupdate", "durationchange"].forEach((e) => sound.el.addEventListener(e, showSound));
sound.el.addEventListener("ended", stopSound);
sound.el.addEventListener("error", () => {
  if (!sound.id) return;
  const id = sound.id.split("/").pop()!;
  stopSound();
  toast("Can't play this sound here.", "error", { label: "Open in app", run: () => openExternal(id) });
});

/** A YouTube link's video, played over the board. */
function playTube(id: string) {
  const p = byId(id), t = youtube(p?.url);
  if (!p || !t) return;
  if (android?.youtube) return android.youtube(t.id, t.start, label(p));
  openTube(t, label(p), (second) => api.openVideo(t.id, second).catch((e) => toast(String(e), "error")));
}

/** Opens the pin with the system's program (browser, file manager, picture viewer…). */
function openExternal(id: string) {
  const asset = byId(id)?.asset;
  if (android && asset) {
    const wrong = android.openFile(S.board!.id, asset);
    if (wrong) toast(wrong, "error");
    return;
  }
  api.openPin(S.board!.id, id).catch((e) => toast(String(e), "error"));
}

/** The in-app picture viewer, going through the board's pictures top to bottom, left to right. */
function viewPicture(id: string) {
  const b = S.board!;
  const pics = b.pins
    .filter((p) => p.kind === "image" && !p.inbox && !hidden(p))
    .sort((a, c) => a.y - c.y || a.x - c.x)
    .map((p) => ({ id: p.id, src: p.asset ? assetUrlNow(b.id, p.asset) : p.url ?? "", title: p.title || p.asset || domain(p.url) || "Picture", local: p.asset ? { board: b.id, file: p.asset } : undefined }));
  openViewer(pics, pics.findIndex((p) => p.id === id), openExternal, (last) => {
    // Back on the board, the picture you ended on is selected.
    if (byId(last)) select([last]);
  });
}

function boardItems(ref: string) {
  const here = S.board!, k = peeks.get(ref), sub = k?.sub_of === here.id;
  // A board can't become a part of one that is inside it.
  let up: string | undefined = here.id;
  for (let i = 0; up && up !== ref && i < 64; i++) up = S.boards.find((b) => b.id === up)?.sub_of ?? (up === here.id ? here.sub_of : undefined);
  const set = async (parent: string | null, said: string) => {
    try {
      const b = await api.setSubOf(ref, parent);
      await Promise.all([refreshBoards(), loadPeeks([ref])]);
      toast(`"${b.name}" ${said}`);
    } catch (err) {
      toast(String(err), "error");
    }
  };
  return [
    { label: "Open the board", icon: icons.boards, hint: keyHint("open"), run: () => enterBoard(ref) },
    !k ? null : sub ? { label: "Make it a board of its own", run: () => set(null, "is a board of its own now; this pin still leads to it") }
      : up === ref ? null : { label: "Make it a sub-board of this one", run: () => set(here.id, `is a part of "${here.name}" now`) },
  ];
}

function linkItems(id: string) {
  const links = [...S.selected].filter((i) => byId(i)?.kind === "link" && !boardRef(byId(i))), many = links.length > 1, has = !!byId(id)?.asset;
  return [
    { label: many ? `Load ${links.length} previews` : has ? "Load the preview again" : "Load a preview", icon: icons.image, run: () => loadPreviews(links, { again: !many && has, say: true, merge: `preview${Date.now()}` }) },
    many ? null : { label: has ? "Another picture…" : "Choose a picture…", run: () => ((pictureFor = id), $("file-link").click()) },
    !many && has ? { label: "Remove the picture", run: () => run(() => api.updatePin(S.board!.id, id, { asset: "" })) } : null,
  ];
}

function pinMenu(id: string, x: number, y: number) {
  const p = byId(id);
  if (!p) return;
  if (!S.selected.has(id)) select([id]);
  const b = S.board!.id;
  const swatches = `<span class="mi-icon"></span><span class="swatches">${COLORS.map((c) => `<button class="sw c-${c}" data-c="${c}" title="${c}" aria-label="${c}"></button>`).join("")}</span>`;
  const items = [
    p.kind === "note" && !p.remind?.clock ? { label: "Edit text", icon: icons.note, hint: keyHint("open"), run: () => editNote(id) } : null,
    ...(boardRef(p) ? boardItems(boardRef(p)!) : p.kind === "link" ? [...(youtube(p.url) ? [{ label: "Play here", icon: icons.video, run: () => playTube(id) }] : []), { label: youtube(p.url) ? "Open in browser" : "Open link", icon: icons.link, run: () => openExternal(id) }, ...linkItems(id)] : []),
    p.kind === "image" ? { label: "View", icon: icons.image, hint: keyHint("open"), run: () => viewPicture(id) } : null,
    p.kind === "file" || p.kind === "dir" || p.kind === "image"
      ? { label: platform === "android" && p.asset ? "Open in another app" : p.kind === "image" ? "Open in default app" : "Open", icon: p.kind === "dir" ? icons.dir : icons.file, run: () => openExternal(id) }
      : null,
    (p.kind === "file" || p.kind === "dir" || (p.kind === "image" && p.asset)) && inTauri && platform === "desktop"
      ? { label: "Open containing folder", icon: icons.dir, run: () => api.revealPin(b, id).catch((e) => toast(String(e), "error")) }
      : null,
    p.kind === "folder" ? { label: p.folded ? "Unfold" : "Fold", icon: icons.dir, run: () => run(() => api.fold(b, id, !p.folded)) } : null,
    { label: boardRef(p) ? "Rename the board…" : "Edit…", hint: keyHint("edit"), run: () => editPin(id) },
    p.kind !== "folder" ? { label: S.selected.size > 1 ? "Duplicate pins" : "Duplicate", hint: keyHint("duplicate"), run: duplicate } : null,
    { label: "Copy as text", hint: "Ctrl+C", run: copySelected },
    canSave(p) ? { label: platform === "android" ? "Save to Downloads" : "Save a copy…", hint: keyHint("save"), run: () => saveCopy(id) } : null,
    p.remind?.clock ? { label: p.remind.off ? "Switch on" : "Switch off", icon: icons.alarm, run: () => switchAlarm(id, !!p.remind!.off) }
      : { label: p.remind ? "Change the reminder…" : "Remind me…", icon: icons.alarm, hint: keyHint("remind"), run: () => remindPin(id) },
    p.remind && !p.remind.clock ? { label: "Remove the reminder", run: () => run(() => api.setReminder(b, id, null)) } : null,
    { label: "String to…", icon: icons.string, run: () => startConnect(id) },
    (() => {
      const n = S.board!.edges.filter((e) => e.from === id || e.to === id).length;
      return n ? { label: n === 1 ? "Cut its string" : `Cut its ${n} strings`, run: () => cutStrings(id) } : null;
    })(),
    p.kind !== "folder" ? { label: "Add a subpin", icon: icons.subpin, hint: keyHint("subpin"), run: () => addSub(id) } : null,
    p.on ? { label: "Take it off the card", run: () => run(() => api.setOn(b, id, null)) } : null,
    p.kind !== "folder" ? { label: p.on ? "Move to another pin…" : "Make it a subpin of…", run: () => startStick(topLevel([...S.selected]).filter((i) => byId(i)?.kind !== "folder")) } : null,
    p.parent && !p.on ? { label: "Take out of folder", run: () => run(() => api.setParent(b, id, null)) } : null,
    S.selected.size > 1 ? { label: `Folder around ${S.selected.size} pins…`, icon: icons.newFolder, hint: keyHint("folder"), run: newFolder } : null,
    { divider: true },
    ...aiItems(id),
    { divider: true },
    { html: swatches },
    { divider: true },
    { label: S.selected.size > 1 ? `Remove ${S.selected.size} pins` : "Remove", hint: keyHint("remove"), run: removeSelected },
  ].filter(Boolean) as any[];
  const ul = menu(x, y, items);
  ul.querySelectorAll<HTMLButtonElement>(".sw").forEach((s) =>
    s.addEventListener("click", () => {
      closeMenu();
      grouped(async () => {
        for (const sid of [...S.selected]) await run(() => api.updatePin(b, sid, { color: s.dataset.c }));
      });
    }),
  );
}

/** "AI access" in a pin's menu: what AI assistants (the MCP server) may do with the selected pins. */
function aiItems(id: string) {
  const p = byId(id)!;
  const ids = S.selected.has(id) ? [...S.selected] : [id];
  const cur = p.ai ?? "open";
  const shared = !!S.board?.ai_share;
  const opt = (rule: "open" | "read_only" | "hidden", label: string, icon: string) => ({
    label: `${cur === rule ? "✓ " : ""}${label}`,
    icon,
    run: () => run(() => api.setAi(S.board!.id, ids, rule)).then(() => {
      if (!shared && rule !== "open") toast("Saved. This board isn't shared with AI at all right now (Boards panel → AI).");
    }),
  });
  return [
    { label: shared ? "AI access" : "AI access (board not shared)", disabled: true },
    opt("open", "AI can read and change it", icons.ai),
    opt("read_only", "AI can only read it", icons.lock),
    opt("hidden", "Hidden from AI", icons.eyeOff),
  ];
}

/** Shares a board with AI assistants or stops sharing it. */
async function setShare(board: string, share: boolean) {
  try {
    const r = await api.setBoardAi(board, share);
    if (r.board.id === S.board?.id) setBoard(r.board);
    toast(share ? `"${r.board.name}" is shared with AI assistants (hidden pins stay hidden)` : `"${r.board.name}" is no longer shared with AI assistants`);
    refreshBoards();
  } catch (err) {
    toast(String(err), "error");
  }
}

/** Shift+F10 / the Menu key: the menu of the selected pin (or the board's), where it is. */
function keyMenu() {
  const id = [...S.selected][0];
  const el = id ? pinsEl.querySelector<HTMLElement>(`[data-id="${id}"]`) : null;
  if (id && el) {
    const r = el.getBoundingClientRect();
    return pinMenu(id, Math.max(8, r.left + 20), Math.max(8, r.top + 20));
  }
  const at = mouseAt ?? { x: innerWidth / 2, y: innerHeight / 2 };
  planeMenu(at.x, at.y);
}

/** C: the selection's pushpins take the next colour. */
function nextColour() {
  const ids = [...S.selected];
  const cur = byId(ids[0])?.color ?? "red";
  const next = COLORS[(COLORS.indexOf(cur as (typeof COLORS)[number]) + 1) % COLORS.length];
  grouped(async () => {
    for (const id of ids) await run(() => api.updatePin(S.board!.id, id, { color: next }));
  });
}

/** Pins a board: a new sub-board, or one that's there already. */
function pinBoard(at = centre()) {
  closeMenu();
  document.getElementById("pin-board")?.remove();
  const here = S.board!;
  const others = S.boards.filter((b) => b.id !== here.id);
  const win = h("div", { id: "pin-board", class: "window active pb-dialog", role: "dialog", "aria-label": "Pin a board" });
  win.innerHTML = `<div class="title-bar"><div class="title-bar-text">Pin a board</div><div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body has-space"><form><label for="pb-name">A new sub-board, a part of "${esc(here.name)}"</label><div class="bl-new"><input id="pb-name" placeholder="Name" autocomplete="off"/><button class="default">Make it</button></div></form>
    ${others.length ? `<p class="pb-or">Or a board you have:</p><ul class="board-list" role="listbox" aria-label="Your boards">${others.map((b) => `<li role="option" tabindex="0" aria-selected="false" data-id="${esc(b.id)}"><span class="bl-icon">${icons.boards}</span><span class="bl-name">${esc(b.name)}</span><span class="bl-count">${b.pins}</span></li>`).join("")}</ul>` : ""}</div>`;
  const shade = h("div", { class: "shade" });
  const close = () => {
    win.remove();
    shade.remove();
  };
  const spot = { x: at.x - 130, y: at.y - 90 };
  const pick = (id: string) => {
    close();
    run(() => api.addPin(here.id, { kind: "link", url: BOARD_URL + id, ...spot })).then((r) => r?.pin && select([r.pin.id]));
  };
  win.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    const name = win.querySelector<HTMLInputElement>("#pb-name")!.value.trim();
    if (!name) return;
    close();
    const r = await run(() => api.makeSubBoard(here.id, name, spot.x, spot.y));
    if (r?.pin) select([r.pin.id]);
    refreshBoards();
  });
  win.querySelectorAll<HTMLElement>("li[data-id]").forEach((li) => li.addEventListener("click", () => pick(li.dataset.id!)));
  win.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const li = (e.target as Element).closest<HTMLElement>("li[data-id]");
    if (e.key === "Escape") close();
    if (li && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      pick(li.dataset.id!);
    }
  });
  win.querySelector("[data-x]")!.addEventListener("click", close);
  shade.addEventListener("pointerdown", close);
  document.body.append(shade, win);
  win.querySelector<HTMLInputElement>("#pb-name")!.focus();
}

/** Sets or changes a pin's reminder (an alarm: its time and name). */
async function remindPin(id: string) {
  closeMenu();
  const p = byId(id);
  if (!p) return;
  const b = S.board!.id;
  const v = await askReminder(label(p), p.remind, !!p.remind?.clock, p.title);
  if (!v) return;
  await grouped(async () => {
    if (p.remind?.clock && v.title !== (p.title ?? "")) await run(() => api.updatePin(b, id, { title: v.title }));
    await run(() => api.setReminder(b, id, v.remind));
  });
  if (v.remind && !v.remind.clock) toast(`Reminds you ${when(next(v.remind)!)}`);
}

/** A new alarm on the cork. */
async function addAlarm(at = centre()) {
  closeMenu();
  const b = S.board!.id;
  const v = await askReminder("", undefined, true);
  if (!v?.remind) return;
  const r = await run(() => api.addPin(b, { kind: "note", title: v.title || undefined, color: "blue", x: at.x - 110, y: at.y - 50, w: 220, remind: v.remind! }));
  if (r?.pin) select([r.pin.id]);
  toast(`Rings ${when(next(v.remind)!)}`);
}

function switchAlarm(id: string, on: boolean) {
  const r = byId(id)?.remind;
  if (r) run(() => api.setReminder(S.board!.id, id, switched(r, on)));
}

/** The + in the toolbar: what doesn't have a button of its own. */
$("b-more").addEventListener("click", () => {
  const r = $("b-more").getBoundingClientRect();
  menu(r.left, innerWidth <= 560 ? r.top - 162 : r.bottom + 4, [{ label: "Voice note…", icon: icons.mic, hint: keyHint("voice"), run: () => voiceNote() }, { label: "Alarm…", icon: icons.alarm, hint: keyHint("remind"), run: () => addAlarm() }, { label: "Board…", icon: icons.boards, hint: keyHint("subboard"), run: () => pinBoard() }, { label: "3D view", icon: icons.cube, hint: keyHint("scene"), run: () => show3d() }]);
});

/** The board as a framed corkboard to walk around (scene.ts); a click on a pin there goes to it here. */
function show3d() {
  closeMenu();
  if (!S.board || document.querySelector(".pb-dialog, #viewer")) return;
  const cards = S.board.pins.filter((p) => !p.inbox && !p.on && !hidden(p)).map((p): Card | null => {
    const el = pinsEl.querySelector<HTMLElement>(`:scope > .pin[data-id="${CSS.escape(p.id)}"]`);
    let depth = 0;
    for (let f = p.parent ? byId(p.parent) : undefined; f && depth < 8; f = f.parent ? byId(f.parent) : undefined) depth++;
    return el && { id: p.id, el, ...sized(rect(p)), depth, kind: p.kind };
  }).filter((c): c is Card => !!c);
  // In the order they lie on the board, so equal heights cover each other the same way.
  const order = new Map([...pinsEl.children].map((el, i) => [el, (Number((el as HTMLElement).style.zIndex) || 0) * 1e5 + i]));
  cards.sort((a, b) => order.get(a.el)! - order.get(b.el)!);
  openScene({
    name: S.board.name, cards, strings: svg, tags: document.getElementById("tags") as unknown as SVGSVGElement,
    isKey: (e) => commandOf(e) === "scene",
    open: (id) => goToPin(S.board!.id, id),
  });
}
const sized = (r: { x: number; y: number; w?: number; h?: number }) => ({ x: r.x, y: r.y, w: r.w ?? 220, h: r.h ?? 120 });
$("b-back").addEventListener("click", goBack);

/** Ctrl+PgDn / PgUp: the next / previous board in the list. */
async function nextBoard(step: number) {
  if (!S.boards.length) await refreshBoards();
  // Sub-boards are reached through their board, not one by one here.
  const list = S.boards.filter((b) => !b.sub_of || b.id === S.board?.id);
  const i = list.findIndex((b) => b.id === S.board?.id);
  if (list.length < 2) return;
  openBoard(list[(i + step + list.length) % list.length].id);
}

/** Pictures and files the board carries can be saved (downloaded). */
const canSave = (p?: Pin) => !!p && (p.kind === "image" || (p.kind === "file" && !!p.asset));

async function saveCopy(id: string) {
  const p = byId(id);
  if (!S.board || !canSave(p)) return toast("Only pictures and files kept in the board can be saved.", "info");
  try {
    const where = await api.saveCopy(S.board.id, p!);
    if (where) toast(`Saved to ${where}`);
  } catch (err) {
    toast(String(err), "error");
  }
}

// ---------- search (all boards) ----------
let searchWin: HTMLElement | null = null;
let searchSeq = 0;

function showSearch() {
  if (searchWin?.isConnected) {
    searchWin.querySelector<HTMLInputElement>("#search-q")!.select();
    return;
  }
  closeMenu();
  const win = h("div", { id: "search", class: "window active pb-panel", role: "dialog", "aria-label": "Search all boards" });
  win.innerHTML = `<div class="title-bar"><div class="title-bar-text">Search all boards</div><div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body"><input id="search-q" type="search" placeholder="Words to find (notes, titles, links, files)" aria-label="Search all boards" autocomplete="off"/>
    <ul class="search-hits"></ul></div>`;
  document.body.append(win);
  searchWin = win;
  const q = win.querySelector<HTMLInputElement>("#search-q")!;
  const close = () => {
    win.remove();
    searchWin = null;
    plane.focus();
  };
  win.querySelector("[data-x]")!.addEventListener("click", close);
  let t = 0;
  q.addEventListener("input", () => {
    clearTimeout(t);
    t = window.setTimeout(() => runSearch(q.value), 150);
  });
  win.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const hits = [...win.querySelectorAll<HTMLElement>(".search-hits li[data-pin]")];
    const cur = hits.findIndex((x) => x.classList.contains("on"));
    if (e.key === "Escape") close();
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = hits[Math.max(0, Math.min(hits.length - 1, cur + (e.key === "ArrowDown" ? 1 : -1)))];
      hits.forEach((x) => x.classList.toggle("on", x === next));
      next?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter") {
      e.preventDefault();
      (hits[cur] ?? hits[0])?.click();
    }
  });
  win.addEventListener("click", (e) => {
    const li = (e.target as Element).closest<HTMLElement>("li[data-pin]");
    if (li) {
      close();
      goToPin(li.dataset.board!, li.dataset.pin!);
    }
  });
  q.focus();
}

async function runSearch(text: string) {
  const list = searchWin?.querySelector(".search-hits");
  if (!list) return;
  const seq = ++searchSeq;
  if (!text.trim()) {
    list.innerHTML = "";
    return;
  }
  let found: Found[] = [];
  try {
    found = await api.search(text);
  } catch (err) {
    list.innerHTML = `<li class="none">${esc(String(err))}</li>`;
    return;
  }
  if (seq !== searchSeq) return; // an older answer
  if (!found.length) {
    list.innerHTML = `<li class="none">Nothing found.</li>`;
    return;
  }
  // This board first, then the others; at most 200 hits.
  found.sort((a, b) => Number(b.board === S.board?.id) - Number(a.board === S.board?.id) || a.board_name.localeCompare(b.board_name));
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  let lastBoard = "";
  list.innerHTML = found
    .slice(0, 200)
    .map((f) => {
      const head = f.board !== lastBoard ? `<li class="board">${esc(f.board_name)}</li>` : "";
      lastBoard = f.board;
      const p = f.pin;
      const hay = [p.title, p.text, p.url, p.path].filter(Boolean).join(" · ").replace(/\s+/g, " ");
      const i = Math.max(0, hay.toLowerCase().indexOf(words[0] ?? ""));
      const snip = (i > 30 ? "…" : "") + hay.slice(Math.max(0, i - 30), i + 90);
      return `${head}<li data-board="${esc(f.board)}" data-pin="${esc(p.id)}"><span class="s-icon">${kindIcon(p)}</span><span class="s-what"><b>${esc(label(p))}</b><small>${esc(snip)}</small></span></li>`;
    })
    .join("") + (found.length > 200 ? `<li class="none">…and ${found.length - 200} more. Add a word to narrow it down.</li>` : "");
}

/** Opens a pin's board and shows the pin (or the folded folder / tray it's in). */
async function goToPin(board: string, id: string) {
  if (S.board?.id !== board) await openBoard(board);
  const p = byId(id);
  if (!p) return toast("That pin isn't there any more.", "info");
  if (p.inbox || inTray(p)) {
    toggleTray(true);
    return;
  }
  // Inside a folded folder: show the outermost folded one.
  let shown: Pin = p;
  for (let q: Pin | undefined = p; q?.parent; ) {
    q = byId(q.parent);
    if (q?.folded) shown = q;
  }
  select([shown.id]);
  fitTo([byId(shown.on ?? "") ?? shown]);
  if (shown !== p) toast(`It's in the folded folder "${label(shown)}"`, "info", { label: "Unfold", run: () => run(() => api.fold(S.board!.id, shown.id, false)).then(() => select([p.id])) });
}

// ---------- things shared from other apps (Android) ----------
/** A free spot near a point, so things that come one by one don't pile up. */
function freeSpot(c: { x: number; y: number }): { x: number; y: number } {
  const taken = S.board!.pins.filter((p) => !p.parent && !p.inbox && !hidden(p)).map(rect);
  const w = 240, h = 120;
  for (let i = 0; i < 30; i++) {
    // Rows below and above the middle in turn: 0, +1, -1, +2, -2 ...
    const row = Math.ceil(i / 2) * (i % 2 ? 1 : -1);
    const box = { x: c.x - w / 2, y: c.y - h / 2 + row * (h + 20), w, h };
    if (!taken.some((r) => overlap(box, { x: r.x - 10, y: r.y - 10, w: r.w + 20, h: r.h + 20 }) > 0)) return { x: box.x, y: box.y };
  }
  return { x: c.x - w / 2, y: c.y - h / 2 };
}

/** V: speak (on Android in the system's window), then say where the note goes. */
async function voiceNote() {
  closeMenu();
  if (document.querySelector(".pb-dialog")) return;
  if (android?.listen) return android.listen();
  const it = await listen();
  if (it) await placeSpoken(it, 0);
}

let placing = false;
/** Texts spoken with Recolo closed, or not answered last time: one after the other. */
async function placeWaiting() {
  if (placing || !S.board) return;
  placing = true;
  try {
    for (let list = waiting(); list.length; list = waiting()) {
      // Another window is open: ask once it's closed.
      while (document.querySelector(".pb-dialog, #viewer")) await new Promise((r) => setTimeout(r, 700));
      if (!(await placeSpoken({ text: list[0].text }, list.length - 1, new Date(list[0].at)))) return;
      keepWaiting(waiting().slice(1));
    }
  } finally {
    placing = false;
  }
}

/** The board, folder or note someone named, this board's first. */
async function findPlace(name: string): Promise<{ board: string; folder?: string; note?: { id: string; title: string } } | null> {
  const v = loadVoice(), want = plain(name, v);
  if (!want) return null;
  const is = (s?: string) => !!s && plain(s, v) === want;
  const here = S.board!.id;
  const found = (await api.search(plain(name, v, true)).catch(() => [])).filter((f) => !f.pin.inbox).sort((a, b) => Number(b.board === here) - Number(a.board === here));
  const folder = found.find((f) => f.pin.kind === "folder" && is(f.pin.title));
  // A note goes by its title, or by its first line when it has none ("Shopping:" over a checklist).
  const first = (p: Pin) => p.title || p.text?.split("\n")[0];
  const note = found.find((f) => f.pin.kind === "note" && !f.pin.remind?.clock && is(first(f.pin)));
  const asFolder = folder && { board: folder.board, folder: folder.pin.id };
  const asNote = note && { board: note.board, note: { id: note.pin.id, title: first(note.pin)! } };
  const board = S.boards.find((b) => is(b.name));
  if (asFolder?.board === here || asNote?.board === here) return asNote?.board === here ? asNote : asFolder!;
  return board ? { board: board.id } : asNote ?? asFolder ?? null;
}

/** Works out what was meant, asks where it goes and puts it there; false if that didn't work. */
async function placeSpoken(it: Spoken, more: number, said = new Date()): Promise<boolean> {
  await refreshBoards();
  const here = S.board!.id, prefs = loadVoice();
  let guess: Guess | undefined;
  if (it.text) {
    let meant = understand(it.text, prefs, said);
    const place = meant.target ? await findPlace(meant.target) : null;
    if (meant.what === "open") {
      if (place) {
        const id = place.folder ?? place.note?.id;
        if (id) await goToPin(place.board, id);
        else if (place.board !== here) await openBoard(place.board);
        return true;
      }
      meant = { what: "note", text: it.text };
    }
    if (meant.what === "search") {
      showSearch();
      const box = document.querySelector<HTMLInputElement>("#search-q")!;
      box.value = meant.text;
      box.dispatchEvent(new Event("input", { bubbles: true }));
      return true;
    }
    guess = { meant, board: here, ...place, ...(meant.target && !place && { missing: meant.target }) };
    // "Put the kettle on the stove": no such place, so it's just a note.
    it = { text: meant.what === "add" && !place ? it.text : meant.text };
  }
  const what = guess?.meant.what ?? "note", r = guess?.meant.remind;
  const clear = what === "alarm" || (what === "remind" ? !!r : what === "add" ? !guess!.missing : what === "list");
  const a: Answer = prefs.ask === "always" || (prefs.ask === "unclear" && !clear)
    ? await askPlace(it, S.boards, here, more, guess)
    : { what: clear ? "place" : "later", board: guess?.board ?? here, folder: guess?.folder, note: guess?.note?.id, text: it.text, ...(r && { at: r.at, repeat: r.repeat }) };
  if (a.what === "drop") return true;
  const later = a.what === "later", folder = later ? undefined : a.folder, note = later ? undefined : a.note;
  const lines = (a.text ?? "").split("\n").map((l) => l.trim()).filter(Boolean);
  const remind: Remind | undefined = a.at ? { at: a.at, ...(a.repeat && a.repeat !== "once" && { repeat: a.repeat }), ...(what === "alarm" && { clock: true, loud: true }) } : undefined;
  const pin: NewPin = what === "alarm" && remind
    ? { kind: "note", title: a.text || undefined, color: "blue", w: 220, remind }
    // Several things at once are a checklist, on a board as well.
    : { kind: "note", text: what === "list" || (what === "add" && lines.length > 1) ? lines.map((l) => `- [ ] ${l}`).join("\n") : a.text, ...(remind && { remind }) };
  const put = async (board: string, at?: { x: number; y: number }) => {
    if (note) {
      const old = (await api.openBoard(board)).pins.find((p) => p.id === note);
      if (!old) throw "That note isn't there any more.";
      // As checkboxes if the note has some.
      const box = /^\s*[-*] \[[ xX]\]/m.test(old.text ?? "") ? "- [ ] " : "";
      return api.updatePin(board, note, { text: [old.text?.trimEnd(), ...lines.map((l) => box + l)].filter(Boolean).join("\n") });
    }
    const c = it.audio
      ? await api.importFile(board, it.audio, at?.x ?? 0, at?.y ?? 0, folder)
      : await api.addPin(board, { ...pin, ...(folder ? { parent: folder } : at) });
    return later ? api.updatePin(board, c.pin!.id, { inbox: true }) : c;
  };
  const name = S.boards.find((b) => b.id === a.board)?.name ?? "the board";
  const tell = remind ? `${remind.clock ? "Rings" : "Reminds you"} ${when(next(remind) ?? remind.at)}. ` : "";
  if (a.board === here) {
    const done = await run(() => put(a.board, freeSpot(centre())));
    if (!done) return false;
    if (later) toast(`${tell}It waits in the tray.`, "info", { label: "Show", run: () => toggleTray(true) });
    else {
      if (tell) toast(tell.trim());
      goToPin(a.board, note ?? done.pin!.id);
    }
    return true;
  }
  try {
    // Below everything on that board.
    const there = (await api.openBoard(a.board)).pins.filter((p) => !p.parent && !p.inbox && !p.on);
    const at = there.length ? { x: Math.min(...there.map((p) => p.x)), y: Math.max(...there.map((p) => p.y + (p.h ?? 200))) + 40 } : { x: 0, y: 0 };
    const c = await put(a.board, at);
    toast(`${tell}${later ? `It waits in the tray of "${name}".` : `Put on "${name}".`}`, "info", { label: "Show", run: () => goToPin(a.board, note ?? c.pin!.id) });
    refreshBoards();
    reloadReminders();
    return true;
  } catch (e) {
    toast(String(e), "error");
    return false;
  }
}

async function takeShared() {
  let items: Shared[] = [];
  try {
    items = await api.takeShared();
  } catch {
    return;
  }
  const spoken = items.filter((it) => it.voice && it.text.trim()).map((it) => ({ text: it.text.trim(), at: it.at || Date.now() }));
  if (spoken.length) keepWaiting([...waiting(), ...spoken]);
  items = items.filter((it) => !it.voice);
  if (waiting().length) placeWaiting();
  if (!items.length || !S.board) return;
  // Exported boards become boards, the rest is pinned.
  const boardFiles = items.flatMap((it) => it.files.filter((f) => isBoardFile(f.name)));
  if (boardFiles.length) {
    items = items.map((it) => ({ ...it, files: it.files.filter((f) => !isBoardFile(f.name)) })).filter((it) => it.files.length || (it.text.trim() && !isBoardFile(it.text.trim())));
    if (!items.length) {
      for (const f of boardFiles) await importBoard(f.path);
      return;
    }
  }
  const board = S.board.id;
  const c = centre();
  const spot = () => freeSpot(c);
  await grouped(async () => {
    for (const it of items) {
      // Shared links often come as "Some title https://…".
      const url = it.text.match(/https?:\/\/\S+/)?.[0];
      // Each file in its own free spot (the cards differ in size, so measure after each one).
      for (const f of it.files) {
        const at = spot();
        await run(() => api.importLocal(board, [f.path], at.x, at.y));
        await new Promise(requestAnimationFrame);
      }
      if (url && (!it.files.length || it.text.trim() !== url)) {
        const title = (it.subject || it.text.replace(url, "")).trim().replace(/[\s\-–|:]+$/, "");
        const at = spot();
        await pinLink({ url, title: title || undefined, x: at.x, y: at.y });
      } else if (it.text.trim() && !it.files.length) {
        const at = spot();
        await run(() => api.addPin(board, { kind: "note", text: it.subject && !it.text.includes(it.subject) ? `${it.subject}\n${it.text}` : it.text, x: at.x, y: at.y }));
      }
    }
  });
  toast(items.length === 1 ? "Added what you shared" : `Added ${items.length} shared things`);
  for (const f of boardFiles) await importBoard(f.path);
}

function planeMenu(x: number, y: number) {
  const at = toWorld(x, y);
  menu(x, y, [
    { label: "Note here", icon: icons.note, hint: keyHint("note"), run: () => addNote(at) },
    { label: "Link here…", icon: icons.link, run: () => addLink(at) },
    { label: "Picture…", icon: icons.image, run: () => pickImages(at) },
    { label: platform === "desktop" ? "File on this computer…" : "File…", icon: icons.file, run: () => addFiles(at) },
    platform === "desktop" ? { label: "Folder on this computer…", icon: icons.dir, run: () => addFolder(at) } : null,
    platform === "desktop" ? { label: "Copy files into the board…", icon: icons.file, run: () => copyFilesIn(at) } : null,
    { label: "Alarm here…", icon: icons.alarm, run: () => addAlarm(at) },
    { label: "Board here…", icon: icons.boards, hint: keyHint("subboard"), run: () => pinBoard(at) },
    { label: "Folder here…", icon: icons.newFolder, run: async () => {
      const v = await dialog("New folder", [{ name: "name", label: "Name" }], "Make folder");
      if (v?.name.trim()) run(() => api.makeFolder(S.board!.id, v.name.trim(), [], at.x, at.y));
    } },
    { divider: true },
    { label: "Show everything", icon: icons.fit, hint: keyHint("fit"), run: fit },
    { divider: true },
    undoItem("undo"),
    undoItem("redo"),
    { label: "Keyboard shortcuts", hint: keyHint("keys"), run: showKeys },
    { label: "Settings…", icon: icons.gear, run: () => showSettings() },
  ].filter(Boolean) as any[]);
}

function undoItem(which: "undo" | "redo") {
  const hs = hist();
  const st = which === "undo" ? hs.undo[hs.undo.length - 1] : hs.redo[hs.redo.length - 1];
  const name = which === "undo" ? "Undo" : "Redo";
  return st
    ? { label: `${name} ${st.label}`, hint: keyHint(which), run: which === "undo" ? undo : redo }
    : { label: name, hint: keyHint(which), disabled: true };
}

let pickAt = centre();
function pickImages(at = centre()) {
  pickAt = at;
  ($("file-image") as HTMLInputElement).click();
}
$("file-any").addEventListener("change", (e) => {
  const input = e.target as HTMLInputElement;
  importFiles([...(input.files ?? [])], uploadAt);
  input.value = "";
});
$("file-image").addEventListener("change", (e) => {
  const input = e.target as HTMLInputElement;
  addImages([...(input.files ?? [])], pickAt);
  input.value = "";
});

// ---------- connect mode ----------
/** A string started from a pushpin (click or tap): ends after one string, or with Esc / a click on the cork. */
let connectOnce = false;
/** What gets tied: strings, or strings with an arrowhead at the second pin (until the app is closed). */
let tieArrows = false;
function setTie(arrows: boolean) {
  tieArrows = arrows;
  $("b-connect").innerHTML = `${arrows ? icons.arrow : icons.string}<span>${arrows ? "Arrow" : "String"}</span>`;
  connectBar();
}
/** While strings are tied: what to do, and the choice between strings and arrows. */
function connectBar() {
  document.getElementById("connect-bar")?.remove();
  if (!S.connect) return;
  const click = touchUi() ? "Tap" : "Click";
  const say = S.connectFrom ? `${click} the pin ${tieArrows ? "it points at" : "to tie it to"}` : `${click} two pins`;
  const bar = h("div", { id: "connect-bar", class: "hud", role: "status" });
  bar.innerHTML = `<span>${say}</span><span class="seg" role="group" aria-label="What to tie"><button data-tie="" aria-pressed="${!tieArrows}" title="Tied already: cuts the string">String</button><button data-tie="1" aria-pressed="${tieArrows}" title="Tied already: turns into an arrow, or is cut if it is one">Arrow</button></span><button data-done>${connectOnce ? "Cancel" : "Done"}</button>`;
  bar.addEventListener("click", (e) => {
    const b = (e.target as Element).closest("button");
    if (b?.dataset.tie !== undefined) setTie(!!b.dataset.tie);
    else if (b?.dataset.done !== undefined) stopConnect();
  });
  document.body.append(bar);
}
function startConnect(from?: string, once = false) {
  sticking = null;
  if (stringMode === "hidden") setStringMode("top");
  S.connect = true;
  S.connectFrom = from ?? null;
  connectOnce = once;
  $("b-connect").setAttribute("aria-pressed", "true");
  connectBar();
  render();
}
function stopConnect() {
  connectOnce = false;
  S.connect = false;
  S.connectFrom = null;
  $("b-connect").setAttribute("aria-pressed", "false");
  connectBar();
  render();
}
function connectClick(id: string) {
  if (!S.connectFrom) {
    S.connectFrom = id;
    connectBar();
    return render();
  }
  if (S.connectFrom !== id) toggleString(S.connectFrom, id);
  S.connectFrom = null;
  if (connectOnce) return stopConnect();
  connectBar();
  render();
}

/** The string between two pins (either direction), if there is one. */
function edgeBetween(a: string, b: string): Edge | undefined {
  return S.board?.edges.find((e) => (e.from === a && e.to === b) || (e.from === b && e.to === a));
}

/** Ties a string (or arrow, see tieArrows) between two pins, or cuts it when they are already tied. */
async function toggleString(a: string, b: string) {
  const board = S.board!.id;
  const e = edgeBetween(a, b);
  const arrow: Arrow | undefined = tieArrows ? "to" : undefined;
  // Arrows: a plain string, or one pointing the other way, turns into this arrow instead of being cut.
  const there = e && (e.arrow === "both" || e.arrow === (e.from === a ? "to" : "from"));
  if (!e || (arrow && !there)) return run(() => api.connect(board, a, b, undefined, arrow));
  return cutString(e.id);
}

async function cutString(id: string) {
  const board = S.board!.id;
  const r = await run(() => api.disconnect(board, id));
  if (r) toast("String cut", "info", { label: "Undo", run: undo });
}

/** Cuts every string of a pin, as one undo step. */
async function cutStrings(id: string) {
  const board = S.board!.id;
  const ids = S.board!.edges.filter((e) => e.from === id || e.to === id).map((e) => e.id);
  if (!ids.length) return;
  await grouped(async () => {
    for (const eid of ids) await run(() => api.disconnect(board, eid));
  });
  S.edge = null;
  toast(ids.length === 1 ? "String cut" : `${ids.length} strings cut`, "info", { label: "Undo", run: undo });
}

/** Right-click on a string or its label. */
function stringMenu(edgeId: string, x: number, y: number) {
  const e = S.board?.edges.find((x) => x.id === edgeId);
  if (!e) return;
  S.edge = edgeId;
  S.selected.clear();
  render();
  menu(x, y, [
    { label: "Label…", run: async () => {
      const v = await dialog("Label the string", [{ name: "label", label: "Label", value: e.label ?? "" }]);
      if (v) run(() => api.connect(S.board!.id, e.from, e.to, v.label));
    } },
    { label: "Change the arrow", icon: icons.arrow, run: () => run(() => api.connect(S.board!.id, e.from, e.to, undefined, NEXT_ARROW[e.arrow ?? "none"])) },
    { label: "Cut string", hint: keyHint("remove"), icon: icons.string, run: () => cutString(e.id) },
  ]);
}

// ---------- pointer handling ----------
type Drag =
  | { kind: "pan"; sx: number; sy: number; vx: number; vy: number; armed?: boolean }
  | { kind: "pins"; tick?: HTMLInputElement | null; sx: number; sy: number; start: Map<string, { x: number; y: number }>; moved: boolean; id: string; additive: boolean }
  | { kind: "string"; from: string; sx: number; sy: number }
  | { kind: "resize"; id: string; sx: number; sy: number; w: number; h: number }
  | { kind: "box"; sx: number; sy: number; add: boolean };

let drag: Drag | null = null;
/** A pin on screen: a card, or a subpin on one. */
const CARD = ".pin, .subpin";
const pointers = new Map<number, { x: number; y: number }>();
let pinch: { d: number; z: number; cx: number; cy: number } | null = null;
let longPress = 0;
let lastClick = { id: "", t: 0 };
let lastCork = { t: 0, x: 0, y: 0 };
let spaceDown = false;

function interactive(t: EventTarget | null) {
  // Buttons on the board (Unfold, the string's Label / Cut bar, a folder's fold button) handle their own clicks.
  // (A checkbox's text on a subpin is most of that pin: it can be dragged by it; pointerup ticks it.)
  return t instanceof Element && !t.closest(".subpin .check label") && !!t.closest("input, textarea, a, select, label, button, [contenteditable], [data-remind], .audio.on [data-seek], video[controls]");
}

plane.addEventListener("pointerdown", (e) => {
  closeMenu();
  // The first finger of a new touch (or any mouse press): no other finger can be down, so anything
  // still in the list is a finger whose "lifted" never arrived (Android: a system gesture or an app
  // switch mid-pinch). Left there, every later touch counted as a pinch with a phantom finger and
  // zooming stayed broken until a restart.
  if (e.isPrimary) {
    pointers.clear();
    pinch = null;
  }
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (pointers.size === 2) {
    // Two fingers: pinch to zoom (and stop whatever one finger started).
    const [a, b] = [...pointers.values()];
    pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), z: S.view.z, cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2 };
    drag = { kind: "pan", sx: pinch.cx, sy: pinch.cy, vx: S.view.x, vy: S.view.y };
    clearTimeout(longPress);
    return;
  }
  // Middle button, or Space held: pan, even over pins.
  if (e.button === 1 || (spaceDown && e.button === 0)) {
    e.preventDefault(); // (this also cancels the mousedown event that would follow)
    if (e.button === 1) middlePressed = true;
    capture(e.pointerId);
    drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: S.view.x, vy: S.view.y };
    return;
  }
  if (e.button === 2 || interactive(e.target)) return;
  const t = e.target as Element;
  const hit = t.closest?.("path.hit, g.tag") as SVGElement | null;
  if (hit) {
    S.edge = hit.dataset.edges!.split(" ")[0];
    S.selected.clear();
    render();
    return;
  }
  const pinEl = t.closest?.(CARD) as HTMLElement | null;
  const id = pinEl?.dataset.id;
  capture(e.pointerId);
  if (id && S.connect) {
    connectClick(id);
    return;
  }
  if (sticking) {
    if (id) stickTo(id);
    else stopStick();
    return;
  }
  // A string started from a pushpin, then a click on the cork: never mind.
  if (!id && S.connect && connectOnce) stopConnect();
  // Touch: remember a tap on a pushpin (pointerup starts a string from it).
  pushTap = id && t.closest("[data-pushpin]") && e.pointerType !== "mouse" ? { id, x: e.clientX, y: e.clientY, t: Date.now() } : null;
  if (id && t.closest("[data-grip]")) {
    const p = byId(id)!;
    drag = { kind: "resize", id, sx: e.clientX, sy: e.clientY, w: p.w, h: p.h ?? FOLDER_H };
    return;
  }
  if (id && t.closest("[data-pushpin]") && e.pointerType === "mouse") {
    drag = { kind: "string", from: id, sx: e.clientX, sy: e.clientY };
    return;
  }
  if (id) {
    const p = byId(id)!;
    // Unfolded folders are grabbed by the title bar; their middle is board space.
    if (p.kind === "folder" && !p.folded && !t.closest("[data-grab]")) {
      startPanOrBox(e);
      return;
    }
    if (!S.selected.has(id)) select([id], e.shiftKey || e.ctrlKey || e.metaKey);
    else if (e.shiftKey || e.ctrlKey || e.metaKey) {
      S.selected.delete(id);
      select([...S.selected]);
      return;
    }
    const start = new Map<string, { x: number; y: number }>();
    const moving = new Set<string>();
    for (const sid of topLevel([...S.selected])) {
      moving.add(sid);
      const sp = byId(sid);
      (sp?.kind === "folder" ? descendants(sid) : subsOf(sid)).forEach((k) => moving.add(k.id));
    }
    for (const mid of moving) {
      const mp = byId(mid);
      // (A subpin dragged by itself starts where it is on its card.)
      if (mp) start.set(mid, mp.on && !moving.has(mp.on) ? { x: Math.round(rect(mp).x), y: Math.round(rect(mp).y) } : { x: mp.x, y: mp.y });
    }
    const tick = t.closest(".subpin .check label")?.parentElement?.querySelector("input");
    drag = { kind: "pins", tick, sx: e.clientX, sy: e.clientY, start, moved: false, id, additive: e.shiftKey || e.ctrlKey || e.metaKey };
    if (e.pointerType !== "mouse") {
      longPress = window.setTimeout(() => {
        if (drag?.kind === "pins" && !drag.moved) {
          drag = null;
          pinMenu(id, e.clientX, e.clientY);
        }
      }, 550);
    }
    return;
  }
  startPanOrBox(e);
});

function startPanOrBox(e: PointerEvent) {
  if (e.shiftKey) {
    drag = { kind: "box", sx: e.clientX, sy: e.clientY, add: true };
    return;
  }
  if (!S.connect) select([]);
  drag = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: S.view.x, vy: S.view.y };
  // Held still for a moment: dragging now draws a selection box (instead of panning); on touch,
  // letting go without moving opens the menu.
  if ((e.button === 0 && grid.hold) || e.pointerType !== "mouse") {
    longPress = window.setTimeout(() => {
      if (drag?.kind === "pan" && Math.hypot(S.view.x - drag.vx, S.view.y - drag.vy) < 6) {
        drag.armed = true;
        plane.classList.add("box-armed");
        if (e.pointerType !== "mouse") navigator.vibrate?.(12);
      }
    }, 400);
  }
}

plane.addEventListener("pointermove", (e) => {
  if (pointers.has(e.pointerId)) pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (pinch && pointers.size >= 2) {
    const [a, b] = [...pointers.values()];
    const d = Math.hypot(a.x - b.x, a.y - b.y);
    const cx = (a.x + b.x) / 2, cy = (a.y + b.y) / 2;
    const factor = (pinch.z * (d / pinch.d)) / S.view.z;
    S.view.x += cx - pinch.cx;
    S.view.y += cy - pinch.cy;
    pinch.cx = cx;
    pinch.cy = cy;
    zoomAt(cx, cy, factor, true);
    return;
  }
  if (!drag) return;
  switch (drag.kind) {
    case "pan":
      if (drag.armed) {
        // Long press, then drag: a selection box from where the finger / mouse went down.
        if (Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) > 6) {
          plane.classList.remove("box-armed");
          drag = { kind: "box", sx: drag.sx, sy: drag.sy, add: false };
        }
        break;
      }
      S.view.x = drag.vx + e.clientX - drag.sx;
      S.view.y = drag.vy + e.clientY - drag.sy;
      if (Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) > 6) clearTimeout(longPress);
      viewSoon();
      break;
    case "pins":
    case "string":
    case "resize":
      // At most once per frame (phones send more moves than they show frames).
      moveEv = e;
      if (!moveRaf) moveRaf = requestAnimationFrame(flushMove);
      break;
    case "box": {
      const x = Math.min(e.clientX, drag.sx), y = Math.min(e.clientY, drag.sy);
      Object.assign(marquee.style, { left: `${x}px`, top: `${y}px`, width: `${Math.abs(e.clientX - drag.sx)}px`, height: `${Math.abs(e.clientY - drag.sy)}px` });
      marquee.hidden = false;
      break;
    }
  }
});

let moveEv: PointerEvent | null = null;
let moveRaf = 0;
/** Applies the latest pointer move of a drag (see the pointermove handler). */
function flushMove() {
  cancelAnimationFrame(moveRaf);
  moveRaf = 0;
  const e = moveEv;
  moveEv = null;
  if (e && drag) dragMove(e);
}

function dragMove(e: PointerEvent) {
  if (!drag) return;
  switch (drag.kind) {
    case "pins": {
      if (!drag.moved && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 4) return;
      if (!drag.moved) {
        sizeCache ??= new Map();
        for (const id of drag.start.keys()) {
          const p = byId(id);
          if (!p?.on || drag.start.has(p.on)) continue;
          rect(p); // its size, while it's on the card
          floating.add(id);
          pinsEl.querySelector(`[data-id="${p.on}"]`)?.classList.add("sub-out");
        }
      }
      const { dx, dy } = dragDelta(drag, e);
      drag.moved = true;
      clearTimeout(longPress);
      for (const [id, s] of drag.start) {
        const p = byId(id);
        if (!p) continue;
        p.x = Math.round(s.x + dx);
        p.y = Math.round(s.y + dy);
        if (p.on && !floating.has(id)) continue; // moves with its card
        const el = pinsEl.querySelector<HTMLElement>(`[data-id="${id}"]`);
        if (el && p.on) {
          el.style.translate = `${p.x - s.x}px ${p.y - s.y}px`;
          el.classList.add("dragging");
        } else if (el) {
          // Moved by the compositor (translate), not by layout: left/top stay until the drop.
          el.style.translate = `${p.x - parseFloat(el.style.left || "0")}px ${p.y - parseFloat(el.style.top || "0")}px`;
          el.classList.add("dragging");
        }
      }
      const overTrash = onTrash(e.clientX, e.clientY);
      $("trash").classList.toggle("drop-target", overTrash);
      if (overTrash) pinsEl.querySelectorAll(".drop-target").forEach((x) => x.classList.remove("drop-target"));
      else highlightDrop(e.clientX, e.clientY, drag.id);
      drawLive(new Set(drag.start.keys()));
      break;
    }
    case "string": {
      const a = anchor(drag.from)!;
      const w = toWorld(e.clientX, e.clientY);
      rubber = { x1: a.x, y1: a.y, x2: w.x, y2: w.y };
      drawLive(new Set());
      break;
    }
    case "resize": {
      const p = byId(drag.id)!;
      const z = S.view.z;
      // With the grid on, the dragged corner snaps to it (Alt: freely), never below the smallest size.
      const edge = (from: number, size: number, min: number) => {
        if (!grid.on || e.altKey) return Math.max(min, Math.round(size));
        const g = grid.size, to = Math.max(Math.round((from + size) / g), Math.ceil((from + min) / g)) * g;
        return to - from;
      };
      p.w = edge(p.x, drag.w + (e.clientX - drag.sx) / z, 220);
      p.h = edge(p.y, drag.h + (e.clientY - drag.sy) / z, 140);
      place(pinsEl.querySelector<HTMLElement>(`[data-id="${drag.id}"]`)!, p);
      // Only the folder's own strings move (its pushpin sits in the middle of its top edge).
      drawLive(new Set([drag.id]));
      break;
    }
  }
}

/** How far dragged pins move (board units, whole numbers). Unless Alt is held, the dragged pins (as
 * one block) snap to the cards around them: in line with their edges or centres, or a small gap
 * beside them (blue guide lines show it). Where nothing is near, the grabbed pin's corner snaps to
 * the grid (when it's on); the others keep their places around it. */
function dragDelta(d: { sx: number; sy: number; start: Map<string, { x: number; y: number }>; id: string }, e: PointerEvent): { dx: number; dy: number } {
  let dx = Math.round((e.clientX - d.sx) / S.view.z), dy = Math.round((e.clientY - d.sy) / S.view.z);
  let snapX = false, snapY = false, guides: Guide[] = [];
  if (grid.pins && !e.altKey) {
    const roots = topLevel([...d.start.keys()]);
    const boxes = roots.flatMap((id) => {
      const p = byId(id), s0 = d.start.get(id)!;
      return p ? [{ ...rect(p), x: s0.x + dx, y: s0.y + dy }] : [];
    });
    if (boxes.length) {
      const x = Math.min(...boxes.map((r) => r.x)), y = Math.min(...boxes.map((r) => r.y));
      const block = { x, y, w: Math.max(...boxes.map((r) => r.x + r.w)) - x, h: Math.max(...boxes.map((r) => r.y + r.h)) - y };
      // Only the cards next to it: the same folder (or the board), not moving, on the board.
      const parent = byId(d.id)?.parent ?? null;
      const others = S.board!.pins
        .filter((p) => (p.parent ?? null) === parent && !p.on && !d.start.has(p.id) && !p.inbox && !hidden(p))
        .map(rect);
      const r = smartSnap(block, others, SNAP_PX / S.view.z);
      if (r.dx !== null) (dx = Math.round(dx + r.dx)), (snapX = true);
      if (r.dy !== null) (dy = Math.round(dy + r.dy)), (snapY = true);
      guides = r.guides;
    }
  }
  const anchor = d.start.get(d.id);
  if (grid.on && !e.altKey && anchor) {
    if (!snapX) dx = Math.round((anchor.x + dx) / grid.size) * grid.size - anchor.x;
    if (!snapY) dy = Math.round((anchor.y + dy) / grid.size) * grid.size - anchor.y;
  }
  showGuides(guides);
  return { dx, dy };
}

function showGuides(gs: Guide[]) {
  const T = 6; // the gap marker's end ticks
  guidesSvg.innerHTML = gs
    .map((g) => {
      if (!g.gap) return `<path d="M${g.x1} ${g.y1}L${g.x2} ${g.y2}"/>`;
      const across = g.y1 === g.y2; // a horizontal gap: ticks go up and down
      const tick = (x: number, y: number) => (across ? `M${x} ${y - T}L${x} ${y + T}` : `M${x - T} ${y}L${x + T} ${y}`);
      return `<path class="gap" d="M${g.x1} ${g.y1}L${g.x2} ${g.y2}${tick(g.x1, g.y1)}${tick(g.x2, g.y2)}"/>`;
    })
    .join("");
}

/** The unfolded folder (or folded folder card) under the pointer, for dropping into. */
function dropFolder(sx: number, sy: number, dragged: string, keepSelected = false): Pin | null {
  const w = toWorld(sx, sy);
  const banned = new Set([dragged, ...descendants(dragged).map((p) => p.id), ...(keepSelected ? [] : S.selected)]);
  const hits = S.board!.pins.filter((p) => p.kind === "folder" && !p.inbox && !hidden(p) && !banned.has(p.id)).filter((p) => {
    const r = rect(p);
    return w.x >= r.x && w.x <= r.x + r.w && w.y >= r.y && w.y <= r.y + r.h;
  });
  hits.sort((a, b) => depth(b) - depth(a));
  return hits[0] ?? null;
}

/** The card under the pointer, for dropping a subpin on. */
function dropCard(sx: number, sy: number, moving: Map<string, unknown>): Pin | null {
  for (const el of document.elementsFromPoint(sx, sy)) {
    const sub = el.closest<HTMLElement>(".subpin"), card = el.closest<HTMLElement>(".pin");
    if (!card || !pinsEl.contains(card) || (sub && floating.has(sub.dataset.id!))) continue;
    const p = byId(card.dataset.id!);
    if (!p || moving.has(p.id) || (p.kind === "folder" && !p.folded)) continue;
    return p.kind === "folder" ? null : p;
  }
  return null;
}

/** Subpins dragged off their card are back on it. */
function endFloat() {
  for (const id of floating) {
    const p = byId(id), was = S.base?.pins.find((q) => q.id === id);
    if (p && was) Object.assign(p, { x: was.x, y: was.y });
  }
  floating.clear();
  pinsEl.querySelectorAll(".sub-out").forEach((x) => x.classList.remove("sub-out"));
}

function highlightDrop(sx: number, sy: number, dragged: string) {
  const card = floating.has(dragged) && drag?.kind === "pins" ? dropCard(sx, sy, drag.start) : null;
  const f = card ? null : dropFolder(sx, sy, dragged);
  pinsEl.querySelectorAll(".drop-target").forEach((x) => x.classList.remove("drop-target"));
  if (card && card.id !== byId(dragged)?.on) pinsEl.querySelector(`[data-id="${card.id}"]`)?.classList.add("drop-target");
  if (f && f.id !== byId(dragged)?.parent) pinsEl.querySelector(`[data-id="${f.id}"]`)?.classList.add("drop-target");
}

let pushTap: { id: string; x: number; y: number; t: number } | null = null;

plane.addEventListener("pointerup", async (e) => {
  // A tap (not a drag or a long press) on a pushpin: start a string from that pin.
  const tap = pushTap;
  pushTap = null;
  if (tap && !S.connect && Date.now() - tap.t < 500 && Math.hypot(e.clientX - tap.x, e.clientY - tap.y) < 8) setTimeout(() => startConnect(tap.id, true));
  pointers.delete(e.pointerId);
  if (pointers.size < 2) pinch = null;
  clearTimeout(longPress);
  if (moveRaf) flushMove(); // the last move first
  const d = drag;
  drag = null;
  if (!d || !S.board) return;
  const b = S.board.id;
  switch (d.kind) {
    case "pins": {
      pinsEl.querySelectorAll(".dragging, .drop-target").forEach((x) => x.classList.remove("dragging", "drop-target"));
      // Where the drag left them, for real now (not just shifted on screen), with all strings redrawn.
      if (d.moved && !onTrash(e.clientX, e.clientY)) {
        for (const id of d.start.keys()) {
          const p = byId(id), el = pinsEl.querySelector<HTMLElement>(`[data-id="${id}"]`);
          if (p && el) place(el, p);
        }
        settleLive();
        drawStrings();
      }
      if (!d.moved) {
        // A plain click (no drag) on one pin of a multi-selection selects just that pin.
        if (!d.additive && S.selected.size > 1) select([d.id]);
        const tick = d.tick;
        if (tick) return tick.click();
        const now = Date.now();
        if (lastClick.id === d.id && now - lastClick.t < 400) {
          lastClick = { id: "", t: 0 };
          openPin(d.id);
        } else lastClick = { id: d.id, t: now };
        return;
      }
      // Dropped on the trash can: removed (they keep the spot they had before the drag).
      if (onTrash(e.clientX, e.clientY)) {
        $("trash").classList.remove("drop-target");
        showGuides([]);
        for (const [id, s] of d.start) {
          const p = byId(id);
          if (p) Object.assign(p, s);
        }
        endFloat();
        render();
        removeSelected();
        break;
      }
      const roots = topLevel([...S.selected]).filter((id) => d.start.has(id));
      const { dx, dy } = dragDelta(d, e);
      showGuides([]);
      // Subpins: onto the card they're dropped on; elsewhere they become pins of their own.
      const card = roots.some((id) => floating.has(id)) ? dropCard(e.clientX, e.clientY, d.start) : null;
      const stuck = card ? roots.filter((id) => floating.has(id)) : [];
      const free = roots.filter((id) => !stuck.includes(id));
      const moves = free.map((id) => ({ id, x: d.start.get(id)!.x + dx, y: d.start.get(id)!.y + dy }));
      const target = dropFolder(e.clientX, e.clientY, d.id);
      await grouped(async () => {
        for (const id of stuck) if (byId(id)?.on !== card!.id) await run(() => api.setOn(b, id, card!.id));
        if (!moves.length || !(await run(() => api.movePins(b, moves)))) return;
        // Into a folder, or out of the one it was in.
        for (const id of free) {
          const p = byId(id);
          if (!p) continue;
          if (target && target.id !== p.parent) await run(() => api.setParent(b, id, target.id));
          else if (!target && p.parent) await run(() => api.setParent(b, id, null));
        }
      });
      endFloat();
      render();
      break;
    }
    case "pan": {
      plane.classList.remove("box-armed");
      // Touch: a long press without moving opens the menu (on letting go).
      if (d.armed) {
        if (e.pointerType !== "mouse") planeMenu(e.clientX, e.clientY);
        break;
      }
      // Double-click on bare cork: a new note there.
      if (e.pointerType !== "mouse" || e.button !== 0 || Math.hypot(e.clientX - d.sx, e.clientY - d.sy) > 4) break;
      const now = Date.now();
      if (now - lastCork.t < 400 && Math.hypot(e.clientX - lastCork.x, e.clientY - lastCork.y) < 8 && !S.connect) {
        lastCork.t = 0;
        addNote(toWorld(e.clientX, e.clientY));
      } else lastCork = { t: now, x: e.clientX, y: e.clientY };
      break;
    }
    case "string": {
      rubber = null;
      drawStrings();
      const el = document.elementFromPoint(e.clientX, e.clientY)?.closest(CARD) as HTMLElement | null;
      const to = el?.dataset.id;
      if (to && to !== d.from) toggleString(d.from, to);
      else if (Math.hypot(e.clientX - d.sx, e.clientY - d.sy) < 5) startConnect(d.from, true); // a click on the pushpin
      break;
    }
    case "resize": {
      const p = byId(d.id)!;
      settleLive();
      drawStrings();
      run(() => api.updatePin(b, d.id, { w: p.w, h: p.h }));
      break;
    }
    case "box": {
      marquee.hidden = true;
      const a = toWorld(Math.min(e.clientX, d.sx), Math.min(e.clientY, d.sy));
      const c = toWorld(Math.max(e.clientX, d.sx), Math.max(e.clientY, d.sy));
      const ids = S.board.pins
        .filter((p) => !p.inbox && !p.on && !hidden(p))
        .filter((p) => {
          const r = rect(p);
          return r.x >= a.x && r.y >= a.y && r.x + r.w <= c.x && r.y + r.h <= c.y;
        })
        .map((p) => p.id);
      select(ids, d.add);
      break;
    }
  }
});

/** Keeps a pointer's events coming to the board (fails quietly for a pointer the browser no longer has). */
function capture(id: number) {
  try {
    plane.setPointerCapture(id);
  } catch {}
}

// Going to the background mid-touch: the fingers' "lifted" may never come.
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    pointers.clear();
    pinch = null;
  }
});

plane.addEventListener("pointercancel", (e) => {
  pointers.delete(e.pointerId);
  pinch = null;
  cancelAnimationFrame(moveRaf);
  moveRaf = 0;
  moveEv = null;
  // A drag the system took away (e.g. a gesture): the pins go back where they were.
  if (drag?.kind === "pins" && drag.moved) {
    for (const [id, s0] of drag.start) {
      const p = byId(id), el = pinsEl.querySelector<HTMLElement>(`[data-id="${id}"]`);
      if (p) Object.assign(p, s0);
      if (p && el) {
        place(el, p);
        el.classList.remove("dragging");
      }
    }
    endFloat();
    render();
  }
  if (drag?.kind === "resize") {
    const p = byId(drag.id), el = pinsEl.querySelector<HTMLElement>(`[data-id="${drag.id}"]`);
    if (p) Object.assign(p, { w: drag.w, h: drag.h });
    if (p && el) place(el, p);
  }
  const hadDrag = !!drag;
  drag = null;
  if (hadDrag && S.board) drawStrings();
  plane.classList.remove("box-armed");
  rubber = null;
  marquee.hidden = true;
  showGuides([]);
  $("trash").classList.remove("drop-target");
  clearTimeout(longPress);
});

plane.addEventListener("wheel", (e) => {
  if ((e.target as Element).closest?.("textarea")) return;
  e.preventDefault();
  if (e.shiftKey && !e.ctrlKey) {
    S.view.x -= e.deltaY || e.deltaX;
    return applyView();
  }
  const delta = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
  zoomAt(e.clientX, e.clientY, Math.exp(-delta * (e.ctrlKey ? 0.01 : 0.0015)));
}, { passive: false });

plane.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (interactive(e.target) && !(e.target as Element).closest("label")) return;
  const hit = (e.target as Element).closest?.("path.hit, g.tag") as SVGElement | null;
  if (hit) return stringMenu(hit.dataset.edges!.split(" ")[0], e.clientX, e.clientY);
  const id = ((e.target as Element).closest(CARD) as HTMLElement | null)?.dataset.id;
  if (id) pinMenu(id, e.clientX, e.clientY);
  else planeMenu(e.clientX, e.clientY);
});

// ---------- videos the engine can't play: ffmpeg conversion (settings) ----------
let settings: Settings | null = null;
/** Video pins ("board/id") that play their converted copy. */
const transcoded = new Set<string>();
/** Conversions running now ("board/id" → 0..1). */
const converting = new Map<string, number>();
const vkey = (id: string) => `${S.board!.id}/${id}`;
const vidOf = (id: string) => pinsEl.querySelector<HTMLElement>(`[data-id="${id}"] .vid`);

function showSettings(tab?: string) {
  openSettings((s) => {
    settings = s;
    // Re-check the videos that couldn't play, with the new settings.
    pinsEl.querySelectorAll<HTMLElement>(".vid.failed").forEach((v) => videoFailed((v.closest(CARD) as HTMLElement).dataset.id!));
  }, tab);
}

/** The note on a video card that can't play (buttons: convert, convert+play, settings, open). */
function videoNote(id: string, text: string, buttons: ("convert" | "play" | "settings" | "ext" | "save")[]) {
  const el = vidOf(id)?.querySelector<HTMLElement>(".v-err");
  if (!el) return;
  const b = {
    convert: `<button data-convert>Convert to play here</button>`,
    play: `<button data-convert data-convert-play>▶ Convert and play</button>`,
    settings: `<button data-settings>Settings…</button>`,
    ext: `<button data-ext>${platform === "android" ? "Open in another app" : "Open in default app"}</button>`,
    save: `<button data-save>Save a copy</button>`,
  };
  el.innerHTML = `<span>${esc(text)}</span><span class="v-btns">${buttons.map((k) => b[k]).join("")}</span>`;
}

function showProgress(id: string) {
  const el = vidOf(id)?.querySelector<HTMLElement>(".v-err");
  const done = converting.get(vkey(id)) ?? 0;
  if (el) el.innerHTML = `<span>Converting… ${Math.round(done * 100)} %</span><div role="progressbar" class="v-prog"><div style="width:${Math.round(done * 100)}%"></div></div>`;
}

async function videoFailed(id: string) {
  if (!S.board) return;
  const key = vkey(id);
  if (transcoded.has(key)) return videoNote(id, "Can't play this video here, even converted.", ["ext"]);
  if (converting.has(key)) return showProgress(id);
  // The picture is missing, the sound may still play.
  const silent = vidOf(id)?.classList.contains("nopic") ? "The picture of this video can't be shown here." : "";
  // No ffmpeg on phones or in a browser.
  if (platform === "android") return videoNote(id, silent || "This phone can't play this format.", ["ext"]);
  if (apiMod.onServer) return videoNote(id, silent || "Your browser can't play this format.", byId(id)?.asset ? ["save"] : []);
  const v = settings?.video;
  if (!v?.transcode) return videoNote(id, "Can't play this format here. Converting it with ffmpeg can be switched on in Settings.", ["ext", "settings"]);
  if (await api.videoCached(S.board.id, id).catch(() => false)) {
    transcoded.add(key);
    rendered.delete(id);
    return render();
  }
  if (v.when === "background") return convertVideo(id);
  videoNote(id, "Can't play this format here.", [v.when === "play" ? "play" : "convert", "ext"]);
}

/** Converts a video pin with ffmpeg, then switches its card to the copy (and plays it if asked). */
async function convertVideo(id: string, thenPlay = false) {
  const b = S.board!.id, key = `${b}/${id}`;
  if (converting.has(key)) return;
  converting.set(key, 0);
  showProgress(id);
  try {
    await api.videoConvert(b, id);
    converting.delete(key);
    transcoded.add(key);
    if (S.board?.id !== b) return;
    rendered.delete(id);
    render();
    if (thenPlay) playInCard(id);
  } catch (err) {
    converting.delete(key);
    videoNote(id, String(err), ["ext"]);
  }
}

function playInCard(id: string) {
  const vid = vidOf(id), v = vid?.querySelector("video");
  if (!v) return;
  v.controls = true;
  v.muted = false;
  vid!.querySelector("[data-play]")?.remove();
  v.play().catch(() => {});
}

/** Double-click on a video: the full-window player (converting first when the settings say so). */
async function playVideo(id: string) {
  const p = byId(id);
  if (!p) return;
  const key = vkey(id);
  const failed = vidOf(id)?.classList.contains("failed");
  if (failed && !transcoded.has(key) && settings?.video.transcode && settings.video.when !== "button") {
    await convertVideo(id);
    if (!transcoded.has(key)) return;
  }
  openPlayer({ id, src: videoSrc(p, transcoded.has(key)), title: fileName(p) }, openExternal);
}

onVideoProgress(({ board, id, done }) => {
  if (!converting.has(`${board}/${id}`)) return;
  converting.set(`${board}/${id}`, done);
  if (S.board?.id === board) showProgress(id);
});
api.getSettings().then((s) => (settings = s)).catch(() => {});

// A video the engine can't decode: say so in its card, with a way out.
pinsEl.addEventListener("error", (e) => {
  if (!(e.target instanceof HTMLVideoElement)) return;
  e.target.closest(".vid")?.classList.add("failed");
  const id = (e.target.closest(CARD) as HTMLElement | null)?.dataset.id;
  if (id) videoFailed(id);
}, true);

// Some formats play as sound only, without an error.
pinsEl.addEventListener("loadedmetadata", (e) => {
  if (!(e.target instanceof HTMLVideoElement) || e.target.videoWidth) return;
  const vid = e.target.closest(".vid"), id = (e.target.closest(CARD) as HTMLElement | null)?.dataset.id;
  vid?.classList.add("nopic");
  if (id) videoFailed(id);
}, true);

// Clicks inside cards: checkboxes, fold buttons, links.
pinsEl.addEventListener("change", (e) => {
  const t = e.target as HTMLInputElement;
  if (t.type === "checkbox" && t.dataset.line) {
    const id = (t.closest(CARD) as HTMLElement).dataset.id!;
    toggleCheck(id, Number(t.dataset.line), t.checked);
  }
  if (t.dataset.alarm !== undefined) switchAlarm((t.closest(CARD) as HTMLElement).dataset.id!, t.checked);
});
// (Ticked by pointerup, see interactive().)
pinsEl.addEventListener("click", (e) => {
  if (e.isTrusted && (e.target as Element).closest(".subpin .check label")) e.preventDefault();
}, true);
pinsEl.addEventListener("click", (e) => {
  const t = e.target as Element;
  const id = (t.closest(CARD) as HTMLElement | null)?.dataset.id;
  if (!id) return;
  if (t.closest("[data-fold]")) run(() => api.fold(S.board!.id, id, true));
  if (t.closest("[data-remind]")) remindPin(id);
  if (t.closest("[data-ext]")) openExternal(id);
  if (t.closest("[data-tube]")) playTube(id);
  if (t.closest("[data-listen]")) playSound(id);
  const seek = t.closest<HTMLElement>("[data-seek]");
  const p = byId(id), long = Number.isFinite(sound.el.duration) ? sound.el.duration : p ? soundName(p).secs : 0;
  if (seek && long && sound.id === `${S.board!.id}/${id}`) {
    const r = seek.getBoundingClientRect();
    sound.el.currentTime = (long * (e.clientX - r.left)) / r.width;
  }
  if (t.closest("[data-save]")) saveCopy(id);
  if (t.closest("[data-convert]")) convertVideo(id, !!t.closest("[data-convert-play]"));
  if (t.closest("[data-settings]")) showSettings("Videos");
  const gifBtn = t.closest<HTMLButtonElement>("[data-gif]");
  if (gifBtn) {
    const img = gifBtn.parentElement!.querySelector("img")!;
    const paused = !gifBtn.parentElement!.classList.contains("gif-paused");
    gifButton(img, gifBtn, paused);
    setPaused(S.board!.id, id, paused);
  }
  const play = t.closest("[data-play]");
  if (play) {
    // Play in the card, with the player's own controls; the card can still be dragged by its title.
    const v = play.parentElement!.querySelector("video")!;
    v.controls = true;
    v.muted = false;
    play.remove();
    v.play().catch(() => {});
  }
  if (t.closest("[data-unfold]")) run(() => api.fold(S.board!.id, id, false));
});

// ---------- keyboard, paste ----------
const mod = (e: KeyboardEvent) => e.ctrlKey || e.metaKey;
const typing = (t: EventTarget | null) => t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || (t instanceof HTMLElement && t.isContentEditable);

/** Arrow keys move the selection; a burst of presses is one save and one undo step. */
let nudgeTimer = 0;
function nudge(dx: number, dy: number) {
  const ids = topLevel([...S.selected]).filter((id) => !byId(id)?.on); // (subpins stay on their card)
  const moved = new Set<string>();
  for (const id of ids) {
    moved.add(id);
    (byId(id)?.kind === "folder" ? descendants(id) : subsOf(id)).forEach((k) => moved.add(k.id));
  }
  for (const id of moved) {
    const p = byId(id);
    if (!p) continue;
    p.x += dx;
    p.y += dy;
    const el = pinsEl.querySelector<HTMLElement>(`[data-id="${id}"]`);
    if (el) place(el, p);
  }
  drawStrings();
  clearTimeout(nudgeTimer);
  const b = S.board!.id;
  nudgeTimer = window.setTimeout(() => {
    const moves = ids.map((id) => byId(id)).filter(Boolean).map((p) => ({ id: p!.id, x: p!.x, y: p!.y }));
    if (moves.length) run(() => api.movePins(b, moves), { merge: `nudge:${ids.join(",")}` });
  }, 350);
}

async function duplicate() {
  if (!S.board) return;
  const src = topLevel([...S.selected]).map(byId).filter((p): p is Pin => !!p && p.kind !== "folder");
  if (!src.length) return toast(S.selected.size ? "Folders can't be duplicated yet" : "Select something to duplicate first");
  const b = S.board.id;
  const made: string[] = [];
  await grouped(async () => {
    for (const p of src) {
      const copy = (q: Pin, at: Partial<NewPin>) =>
        run(() => api.addPin(b, { kind: q.kind, title: q.title, text: q.text, url: q.url, path: q.path, asset: q.asset, color: q.color, w: q.w, remind: q.remind?.clock ? q.remind : undefined, ...at }));
      const subs = subsOf(p.id);
      const r = await copy(p, p.on ? { on: p.on } : { parent: p.parent, x: p.x + 24, y: p.y + 24 });
      if (!r?.pin) continue;
      made.push(r.pin.id);
      for (const q of subs) await copy(q, { on: r.pin.id });
    }
  });
  select(made);
}

/** What a pin says, as plain text (for the clipboard). */
function pinText(p: Pin): string {
  switch (p.kind) {
    case "note": return [p.title, p.text].filter(Boolean).join("\n");
    case "link": return boardRef(p) ? label(p) : p.title && p.title !== p.url ? `${p.title} ${p.url}` : p.url ?? "";
    case "file": case "dir": return p.path ?? "";
    case "image": return p.url || p.title || p.asset || "";
    default: return p.title ?? "";
  }
}

async function copySelected(): Promise<boolean> {
  const ps = [...S.selected].map(byId).filter((p): p is Pin => !!p);
  if (!ps.length) return false;
  try {
    await navigator.clipboard.writeText(ps.map(pinText).filter(Boolean).join("\n\n"));
    toast(ps.length === 1 ? "Copied" : `Copied ${ps.length} pins as text`);
    return true;
  } catch (err) {
    toast(`Couldn't copy: ${err}`, "error");
    return false;
  }
}

/** Tab / Shift+Tab: next or previous pin (top to bottom, left to right), brought into view. */
function cycle(back: boolean) {
  const vis = S.board!.pins.filter((p) => !p.inbox && !hidden(p)).sort((a, b) => a.y - b.y || a.x - b.x);
  if (!vis.length) return;
  const cur = vis.findIndex((p) => S.selected.has(p.id));
  const next = vis[cur < 0 ? (back ? vis.length - 1 : 0) : (cur + (back ? -1 : 1) + vis.length) % vis.length];
  select([next.id]);
  reveal(next);
}

/** Pans (without zooming) so the pin is inside the window. */
function reveal(p: Pin) {
  const r = rect(p), z = S.view.z;
  const sx = r.x * z + S.view.x, sy = r.y * z + S.view.y, pw = plane.clientWidth, ph = plane.clientHeight;
  if (sx < 20 || sy < 70 || sx + r.w * z > pw - 20 || sy + r.h * z > ph - 20) {
    S.view.x = pw / 2 - (r.x + r.w / 2) * z;
    S.view.y = ph / 2 - (r.y + r.h / 2) * z;
    applyView();
  }
}

function showKeys() {
  const all: [string[], string][] = [...COMMANDS.map((c): [string[], string] => [[...keysOf(c.id).map(showKey), ...(c.also ? [c.also] : [])], c.what]), ...FIXED];
  const rows = all.filter(([k]) => k.length).map(([k, v]) => `<tr data-find="${esc(`${k.join(" ")} ${v}`.toLowerCase())}"><td>${k.map((x) => `<kbd>${esc(x)}</kbd>`).join(" ")}</td><td>${esc(v)}</td></tr>`).join("");
  const search = `<input id="keys-find" type="search" placeholder="Search, e.g. zoom, folder, Ctrl" aria-label="Search the shortcuts" autocomplete="off"/>`;
  dialog("Keyboard and mouse", [], "Close", `${search}<table class="keys">${rows}</table><p class="keys-none" hidden>Nothing found.</p><p class="keys-change">The keys can be changed in Settings → Shortcuts.</p>`, { cancel: false, wide: true });
  const find = document.getElementById("keys-find") as HTMLInputElement | null;
  if (!find) return;
  // Every word typed must appear in the row (keys or what they do).
  find.addEventListener("input", () => {
    const words = find.value.toLowerCase().split(/\s+/).filter(Boolean);
    let shown = 0;
    document.querySelectorAll<HTMLElement>(".keys tr[data-find]").forEach((tr) => {
      const hit = words.every((w) => tr.dataset.find!.includes(w));
      tr.hidden = !hit;
      if (hit) shown++;
    });
    document.querySelector<HTMLElement>(".keys-none")!.hidden = shown > 0;
  });
  find.addEventListener("keydown", (e) => {
    // Enter would close the list (the dialog's own key handler); Esc still closes it.
    if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
    }
  });
  find.focus();
}

function toggleGrid() {
  saveGrid({ ...grid, on: !grid.on });
  toast(grid.on ? "Grid on: pins snap to the lines" : "Grid off");
}

/** Esc during a drag: put everything back where it was. */
function cancelDrag(): boolean {
  if (!drag) return false;
  const d = drag;
  drag = null;
  if (d.kind === "pins") {
    for (const [id, st] of d.start) {
      const p = byId(id);
      if (p) Object.assign(p, st);
    }
    endFloat();
    pinsEl.querySelectorAll(".dragging, .drop-target").forEach((x) => x.classList.remove("dragging", "drop-target"));
  } else if (d.kind === "resize") {
    const p = byId(d.id);
    if (p) Object.assign(p, { w: d.w, h: d.h });
  } else if (d.kind === "pan") {
    S.view.x = d.vx;
    S.view.y = d.vy;
    applyView();
  } else if (d.kind === "box") marquee.hidden = true;
  rubber = null;
  render();
  return true;
}

document.addEventListener("keydown", (e) => {
  if (typing(e.target) || !S.board) return;
  if (document.querySelector(".shade") && e.key !== "Escape") return; // a dialog is open
  const k = e.key;
  const lower = k.length === 1 ? k.toLowerCase() : k;
  if (k === " ") {
    if (!e.repeat) {
      spaceDown = true;
      plane.classList.add("space-pan");
    }
    e.preventDefault();
    return;
  }
  if (k === "Escape") {
    if (cancelDrag()) return;
    closeMenu();
    closeDialog();
    if (S.connect) stopConnect();
    else if (sticking) stopStick();
    else if (boardsOpen) toggleBoards(false);
    else if (trayOpen) toggleTray(false);
    else select([]);
    return;
  }
  if (mod(e) && (lower.toLowerCase() === "c" || lower.toLowerCase() === "x")) {
    // Let the browser copy text the user selected on a card.
    if (String(getSelection() ?? "").trim() || !S.selected.size) return;
    e.preventDefault();
    copySelected().then((ok) => {
      if (ok && lower.toLowerCase() === "x") removeSelected();
    });
    return;
  }
  const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
  if (arrows[k] && !mod(e) && !e.altKey) {
    e.preventDefault();
    const [dx, dy] = arrows[k];
    if (S.selected.size) nudge(dx * (e.shiftKey ? 50 : 10), dy * (e.shiftKey ? 50 : 10));
    else {
      S.view.x -= dx * (e.shiftKey ? 300 : 80);
      S.view.y -= dy * (e.shiftKey ? 300 : 80);
      applyView();
    }
    return;
  }
  if (k === "Tab" && !mod(e) && !e.altKey) {
    e.preventDefault();
    cycle(e.shiftKey);
    return;
  }
  const id = commandOf(e);
  if (id && ACTIONS[id]() !== false) e.preventDefault();
});

/** What the commands in keys.ts do. false: nothing to do right now, the key keeps its usual meaning. */
const ACTIONS: Record<string, () => unknown> = {
  undo,
  redo,
  note: () => addNote(),
  open: () => (S.selected.size === 1 ? openPin([...S.selected][0]) : false),
  edit: () => (S.selected.size === 1 ? editPin([...S.selected][0]) : S.selected.size ? false : renameBoard()),
  remove: () => {
    if (S.selected.size) return removeSelected();
    if (!S.edge) return false;
    const id = S.edge;
    run(() => api.disconnect(S.board!.id, id)).then(() => (S.edge = null));
  },
  trash: () => showTrash(),
  link: () => addLink(),
  picture: () => pickImages(),
  file: () => ($("b-path").hidden ? false : addFiles()),
  save: () => (S.selected.size === 1 ? saveCopy([...S.selected][0]) : undefined),
  search: () => showSearch(),
  folder: () => newFolder(),
  string: () => (S.connect && !connectOnce && tieArrows ? setTie(false) : (S.connect || setTie(false), $("b-connect").click())),
  arrow: () => (S.connect && !tieArrows ? setTie(true) : (S.connect || setTie(true), $("b-connect").click())),
  colour: () => (S.selected.size ? nextColour() : false),
  voice: () => voiceNote(),
  remind: () => (S.selected.size === 1 ? remindPin([...S.selected][0]) : S.selected.size ? false : addAlarm()),
  menu: () => keyMenu(),
  duplicate: () => duplicate(),
  subpin: () => (S.selected.size === 1 ? addSub([...S.selected][0]) : false),
  all: () => select(S.board!.pins.filter((p) => !p.inbox && !p.on && !hidden(p)).map((p) => p.id)),
  zoomin: () => zoomAt(innerWidth / 2, innerHeight / 2, 1.2),
  zoomout: () => zoomAt(innerWidth / 2, innerHeight / 2, 1 / 1.2),
  fit: () => fit(),
  zoom100: () => zoomAt(innerWidth / 2, innerHeight / 2, 1 / S.view.z),
  fitsel: () => (S.selected.size ? fitTo([...S.selected].map(byId).filter((p): p is Pin => !!p && !hidden(p))) : false),
  strings: () => setStringMode(STRING_MODES[(STRING_MODES.indexOf(stringMode) + 1) % 3]),
  grid: () => toggleGrid(),
  boards: () => toggleBoards(),
  subboard: () => pinBoard(),
  back: () => (backTo() ? goBack() : false),
  next: () => nextBoard(1),
  prev: () => nextBoard(-1),
  export: () => exportBoard(),
  import: () => chooseBoardFile(),
  tray: () => ($("b-tray").hidden ? false : toggleTray()),
  scene: () => show3d(),
  theme: () => $("b-theme").click(),
  settings: () => showSettings(),
  keys: () => showKeys(),
};

/** Tooltips name the key: data-key says the command, `(…)` goes where the title has a "%". */
function keyTitles() {
  document.querySelectorAll<HTMLElement>("[data-key]").forEach((el) => {
    const k = keyHint(el.dataset.key!);
    el.title = el.dataset.title!.replace("%", k ? ` (${k})` : "");
  });
  const n = keyHint("note");
  $("empty-key").innerHTML = n ? `Press <b style="display:inline;font-size:inherit">${esc(n)}</b> for a note, p` : "P";
}
keyTitles();
addEventListener("pb-keys", keyTitles);

document.addEventListener("keyup", (e) => {
  if (e.key === " ") {
    spaceDown = false;
    plane.classList.remove("space-pan");
  }
});
// Lost focus while Space was down (alt-tab): don't stay in pan mode.
addEventListener("blur", () => {
  spaceDown = false;
  plane.classList.remove("space-pan");
});
// Middle click would paste the X11 primary selection (as a new pin) or start autoscroll.
// Chromium may deliver that paste a moment later, so after a middle press pastes are ignored
// until a paste key (Ctrl+V, Cmd+V, Shift+Insert) is pressed.
let middlePressed = false;
plane.addEventListener("mousedown", (e) => {
  if (e.button === 1) {
    middlePressed = true;
    e.preventDefault();
  }
});
document.addEventListener("keydown", (e) => {
  if ((mod(e) && e.key.toLowerCase() === "v") || (e.shiftKey && e.key === "Insert")) middlePressed = false;
}, true);
plane.addEventListener("auxclick", (e) => {
  if (e.button === 1) e.preventDefault();
});

// Where the mouse is over the board (for Ctrl+V): none on touch screens or when it left the board.
let mouseAt: { x: number; y: number } | null = null;
plane.addEventListener("pointermove", (e) => {
  mouseAt = e.pointerType === "mouse" ? { x: e.clientX, y: e.clientY } : null;
});
plane.addEventListener("pointerleave", () => (mouseAt = null));

/** Where pasted things go: at the mouse (inside a folder if it points at an open one), else the middle. */
function pasteSpot(): { at: { x: number; y: number }; parent?: string } {
  if (!mouseAt) return { at: centre() };
  return { at: toWorld(mouseAt.x, mouseAt.y), parent: dropFolder(mouseAt.x, mouseAt.y, "", true)?.id };
}

document.addEventListener("paste", async (e) => {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || !S.board) return;
  if (middlePressed) return e.preventDefault(); // the X11 middle-click paste, not one the user asked for
  const files = [...(e.clipboardData?.files ?? [])].filter((f) => f.type.startsWith("image/"));
  const { at, parent } = pasteSpot();
  if (files.length) {
    e.preventDefault();
    return addImages(files, at, parent);
  }
  const text = e.clipboardData?.getData("text/plain")?.trim();
  if (!text) return;
  e.preventDefault();
  // At the mouse, the new pin's corner sits right where it points (in the middle: centred on it).
  const [dx, dy] = mouseAt ? [-20, -10] : [-110, -60];
  if (/^https?:\/\/\S+$/i.test(text)) pinLink({ url: text, x: at.x + dx, y: at.y + dy, parent });
  else if (/^(\/|~\/|[A-Za-z]:\\)\S/.test(text) && !text.includes("\n")) run(() => api.addPaths(S.board!.id, [text], at.x + dx, at.y + dy, parent));
  else run(() => api.addPin(S.board!.id, { kind: "note", text, x: at.x + dx, y: at.y + dy, parent }));
});

// Files dragged in from the desktop.
onFileDrop(
  (paths, x, y) => {
    if (!S.board) return;
    const at = toWorld(x, y);
    const f = dropFolder(x, y, "");
    // Links dragged from a browser come through here too, as web addresses (our winit-gtk4 patch).
    const urls = paths.filter((p) => /^https?:\/\//i.test(p));
    const boardFiles = paths.filter(isBoardFile);
    const files = paths.filter((p) => !urls.includes(p) && !boardFiles.includes(p));
    grouped(async () => {
      for (const [i, url] of urls.entries()) {
        const image = /\.(png|jpe?g|gif|webp|avif|svg|bmp)(\?|#|$)/i.test(url);
        const spot = { url, x: at.x - 130 + i * 30, y: at.y - 50 + i * 30, parent: f?.id };
        if (image) await run(() => api.addPin(S.board!.id, { kind: "image", ...spot }));
        else await pinLink(spot);
      }
      if (files.length) await run(() => api.addPaths(S.board!.id, files, at.x - 120, at.y - 40, f?.id));
    }).then(async () => {
      for (const p of boardFiles) await importBoard(p);
    });
  },
  (on) => ($("drop-hint").hidden = !on),
);
// Drops the page sees itself: links, pictures and text dragged from a browser (Firefox gives
// text/uri-list, text/x-moz-url and text/html), and in a plain browser also picture files.
// In the desktop app, files dragged from the file manager come through onFileDrop above instead.
plane.addEventListener("dragover", (e) => e.preventDefault());
plane.addEventListener("drop", (e) => {
  e.preventDefault();
  const dt = e.dataTransfer;
  if (!dt || !S.board) return;
  const at = toWorld(e.clientX, e.clientY);
  const parent = dropFolder(e.clientX, e.clientY, "")?.id;
  const files = [...dt.files];
  if (files.length || dt.types.includes("Files")) {
    if (inTauri) return;
    addImages(files, at).then(async () => {
      for (const f of files) if (isBoardFile(f.name)) await importBoard(f);
    });
    return;
  }
  const d = droppedLink(dt);
  if (d?.image) run(() => api.addPin(S.board!.id, { kind: "image", url: d.url, title: d.title, x: at.x - 130, y: at.y - 100, parent }));
  else if (d) pinLink({ url: d.url, title: d.title, x: at.x - 130, y: at.y - 50, parent });
  else {
    const text = dt.getData("text/plain").trim();
    if (text) run(() => api.addPin(S.board!.id, { kind: "note", text, x: at.x - 110, y: at.y - 60, parent }));
  }
});

/** The web address (and its title) in a drag from a browser; `image` when a picture was dragged. */
function droppedLink(dt: DataTransfer): { url: string; title?: string; image: boolean } | null {
  const web = (u?: string) => (u && /^https?:\/\/\S+$/i.test(u.trim()) ? u.trim() : "");
  const uriList = dt.getData("text/uri-list").split(/\r?\n/).find((l) => l.trim() && !l.startsWith("#"));
  const [mozUrl, mozTitle] = dt.getData("text/x-moz-url").split(/\r?\n/);
  const url = web(uriList) || web(mozUrl) || web(dt.getData("text/plain"));
  if (!url) return null;
  let title = mozTitle?.trim() && mozTitle.trim() !== url ? mozTitle.trim() : undefined;
  let image = /\.(png|jpe?g|gif|webp|avif|svg|bmp)(\?|#|$)/i.test(url);
  const html = dt.getData("text/html");
  if (html) {
    const doc = new DOMParser().parseFromString(html, "text/html");
    const a = doc.querySelector("a"), img = doc.querySelector("img");
    if (!title && a?.textContent?.trim()) title = a.textContent.trim().slice(0, 200);
    if (!title && img?.alt?.trim()) title = img.alt.trim().slice(0, 200);
    if (img && !a) image = true;
  }
  return { url, title, image };
}

// ---------- boards panel ----------
let boardsOpen = false;
const boardsWin = h("div", { id: "boards", class: "window glass active pb-panel", hidden: "" });
document.body.append(boardsWin);

function toggleBoards(on = !boardsOpen) {
  boardsOpen = on;
  boardsWin.hidden = !on;
  $("b-boards").setAttribute("aria-expanded", String(on));
  if (on) {
    toggleTray(false);
    refreshBoards().then(renderBoards);
    renderBoards();
  }
}

/** The boards with their sub-boards below them. */
function boardTree(): { b: BoardSummary; level: number }[] {
  const out: { b: BoardSummary; level: number }[] = [], done = new Set<string>();
  const add = (b: BoardSummary, level: number) => {
    if (done.has(b.id)) return;
    done.add(b.id);
    out.push({ b, level });
    for (const c of S.boards) if (c.sub_of === b.id) add(c, level + 1);
  };
  for (const b of S.boards) if (!b.sub_of) add(b, 0);
  for (const b of S.boards) add(b, 0); // two boards inside each other (made on two devices)
  return out;
}

function renderBoards() {
  const cur = S.board?.id;
  boardsWin.innerHTML = `
    <div class="title-bar"><div class="title-bar-text">Boards</div>
      <div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body">
      <ul class="board-list" role="listbox" aria-label="Boards">
        ${boardTree().map(({ b, level }) => `<li role="option" aria-selected="${b.id === cur}" data-id="${esc(b.id)}"${level ? ` class="is-sub" style="margin-left:${Math.min(level, 6) * 16}px"` : ""}>
          <span class="bl-icon">${icons.boards}</span>
          <span class="bl-name">${esc(b.name)}${b.default ? ` <small>(default)</small>` : ""}</span>
          <span class="bl-ai" title="Share with AI assistants (MCP)"><input type="checkbox" id="bl-ai-${esc(b.id)}" data-ai="${esc(b.id)}" ${b.ai_share ? "checked" : ""}/><label for="bl-ai-${esc(b.id)}">AI</label></span>
          <span class="bl-count">${b.pins}${b.inbox ? ` <b title="waiting from Claude">+${b.inbox}</b>` : ""}</span></li>`).join("")}
      </ul>
      <form class="bl-new"><input name="n" placeholder="New board name" aria-label="New board name"/><button>Make board</button></form>
      <div class="bl-actions"><button data-a="rename">Rename</button><button data-a="default">Make default</button><button data-a="delete">Delete…</button><button data-a="export" data-key="export" data-title="Save this board with its pictures as one file%">Export…</button><button data-a="import" data-key="import" data-title="Make a new board from an exported file%">Import…</button></div>
    </div>`;
  keyTitles();
  boardsWin.querySelector("[data-x]")!.addEventListener("click", () => toggleBoards(false));
  boardsWin.querySelectorAll<HTMLElement>("li[data-id]").forEach((li) =>
    li.addEventListener("click", (e) => {
      if ((e.target as Element).closest(".bl-ai")) return; // the AI checkbox, not "open this board"
      openBoard(li.dataset.id);
      toggleBoards(false);
    }),
  );
  boardsWin.querySelectorAll<HTMLInputElement>("[data-ai]").forEach((c) =>
    c.addEventListener("change", () => setShare(c.dataset.ai!, c.checked)),
  );
  boardsWin.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    const name = ((e.target as HTMLFormElement).n as HTMLInputElement).value.trim();
    if (!name) return;
    try {
      const b = await api.createBoard(name);
      setBoard(b);
      refreshBoards();
      toggleBoards(false);
    } catch (err) {
      toast(String(err), "error");
    }
  });
  boardsWin.querySelectorAll<HTMLButtonElement>("[data-a]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      const b = S.board;
      if (btn.dataset.a === "import") return chooseBoardFile();
      if (!b) return;
      if (btn.dataset.a === "export") exportBoard();
      if (btn.dataset.a === "rename") renameBoard();
      if (btn.dataset.a === "default") {
        await api.setDefaultBoard(b.id).catch((e) => toast(String(e), "error"));
        refreshBoards();
      }
      if (btn.dataset.a === "delete") {
        if (!(await confirmBox("Delete board", `Move "${b.name}" to the trash folder? Its pins go with it.${S.boards.some((x) => x.sub_of === b.id) ? " Its sub-boards stay, as boards of their own." : ""}`, "Delete"))) return;
        try {
          await api.deleteBoard(b.id);
          S.board = null;
          await openBoard();
          refreshBoards();
        } catch (err) {
          toast(String(err), "error");
        }
      }
    }),
  );
}

/** Boards as single files (.recolo): saving one, and making a new board from one. */
const isBoardFile = (name: string) => /\.recolo$/i.test(name);

async function exportBoard() {
  const b = S.board;
  if (!b) return;
  if (b.pins.some((p) => p.asset)) toast(`Saving "${b.name}"…`);
  try {
    const { path, missing } = await api.exportBoard(b.id);
    if (!path) return $("toast")?.classList.remove("show");
    if (missing) toast(`Saved to ${path}, without ${missing === 1 ? "a picture or file that isn't" : `${missing} pictures or files that aren't`} on this device yet`, "error");
    else toast(`Saved to ${path}`);
  } catch (err) {
    toast(String(err), "error");
  }
}

async function chooseBoardFile() {
  if (platform !== "desktop") return ($("file-board") as HTMLInputElement).click();
  try {
    for (const p of await api.pickPaths("Import a board (.recolo)", false)) await importBoard(p);
  } catch (err) {
    toast(String(err), "error");
  }
}
$("file-board").addEventListener("change", async (e) => {
  const input = e.target as HTMLInputElement, files = [...(input.files ?? [])];
  input.value = "";
  for (const f of files) await importBoard(f);
});

async function importBoard(from: string | File) {
  toast("Importing the board…");
  try {
    const b = await api.importBoard(from);
    toggleBoards(false);
    setBoard(b);
    refreshBoards();
    toast(`Made the board "${b.name}"`);
  } catch (err) {
    toast(String(err), "error");
  }
}

async function renameBoard(id = S.board?.id) {
  const b = id === S.board?.id ? S.board : S.boards.find((x) => x.id === id);
  if (!b) return;
  const v = await dialog("Rename board", [{ name: "name", label: "Name", value: b.name }], "Rename");
  if (!v?.name.trim()) return;
  try {
    const r = await api.renameBoard(b.id, v.name.trim());
    if (r.id === S.board?.id) setBoard(r);
    else await loadPeeks([r.id]);
    refreshBoards();
  } catch (err) {
    toast(String(err), "error");
  }
}

// ---------- Claude's tray ----------
let trayOpen = false;
const trayWin = h("div", { id: "tray", class: "window glass active pb-panel", hidden: "" });
document.body.append(trayWin);

function toggleTray(on = !trayOpen) {
  trayOpen = on;
  trayWin.hidden = !on;
  if (on) {
    toggleBoards(false);
    renderTray();
  }
}

function renderTray() {
  const pins = S.board?.pins.filter((p) => p.inbox) ?? [];
  if (!pins.length && trayOpen) {
    toggleTray(false);
    return;
  }
  const byClaude = pins.filter((p) => p.by === "claude").length;
  trayWin.innerHTML = `
    <div class="title-bar"><div class="title-bar-text">${byClaude ? "From Claude" : "Waiting"}</div>
      <div class="title-bar-controls"><button aria-label="Close" data-x></button></div></div>
    <div class="window-body">
      <p class="tray-hint">${byClaude === pins.length ? "Claude pinned these." : byClaude ? "Pinned by Claude, or put here for later." : "Put here for later."} Drag one onto the board, or place them all.</p>
      <ul class="tray-list">${pins.map((p) => `<li data-id="${p.id}" title="Drag onto the board">
        <span class="mi-icon">${icons[p.kind === "folder" ? "dir" : p.kind] ?? ""}</span>
        <span class="tl-label">${esc(label(p))}${p.kind === "folder" && descendants(p.id).length ? ` <small>(${descendants(p.id).length} pin${descendants(p.id).length === 1 ? "" : "s"} inside)</small>` : subsOf(p.id).length ? ` <small>(+${subsOf(p.id).length})</small>` : ""}</span>
        <button data-place="${p.id}">Place</button><button data-drop="${p.id}" aria-label="Discard" title="Discard">✕</button></li>`).join("")}</ul>
      <section class="dlg-buttons"><button data-all>Place all</button></section>
    </div>`;
  trayWin.querySelector("[data-x]")!.addEventListener("click", () => toggleTray(false));
  const placeAt = (ids: string[], at: { x: number; y: number }) =>
    run(() => api.movePins(S.board!.id, ids.map((id, i) => ({ id, x: at.x - 110 + (i % 4) * 250, y: at.y - 60 + Math.floor(i / 4) * 190 }))));
  trayWin.querySelectorAll<HTMLElement>("[data-place]").forEach((b) => b.addEventListener("click", () => placeAt([b.dataset.place!], centre())));
  // Discarding a waiting folder discards what waits inside it too (one undo step).
  trayWin.querySelectorAll<HTMLElement>("[data-drop]").forEach((b) =>
    b.addEventListener("click", () => run(() => api.removePins(S.board!.id, [b.dataset.drop!, ...descendants(b.dataset.drop!).map((d) => d.id)]))),
  );
  trayWin.querySelector("[data-all]")!.addEventListener("click", () => placeAt(pins.map((p) => p.id), centre()));
  // Drag a pin out onto the board with pointer events: HTML5 drag-and-drop doesn't work with touch,
  // and Tauri turns it off on Windows when it handles file drops itself.
  trayWin.querySelectorAll<HTMLElement>(".tray-list li").forEach((li) =>
    li.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || (e.target as Element).closest("button")) return;
      e.preventDefault();
      const id = li.dataset.id!, b = S.board!.id, sx = e.clientX, sy = e.clientY;
      let ghost: HTMLElement | null = null;
      try {
        li.setPointerCapture(e.pointerId);
      } catch {} // the drag still works without capture as long as the pointer stays over the page
      const move = (ev: PointerEvent) => {
        if (!ghost && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 6) return;
        if (!ghost) {
          ghost = h("div", { class: "tray-ghost" }, esc(label(byId(id))));
          document.body.append(ghost);
        }
        ghost.style.left = `${ev.clientX}px`;
        ghost.style.top = `${ev.clientY}px`;
        highlightDrop(ev.clientX, ev.clientY, id);
      };
      const up = (ev: PointerEvent) => {
        li.removeEventListener("pointermove", move);
        li.removeEventListener("pointerup", up);
        li.removeEventListener("pointercancel", up);
        pinsEl.querySelectorAll(".drop-target").forEach((x) => x.classList.remove("drop-target"));
        if (!ghost) return;
        ghost.remove();
        const over = document.elementFromPoint(ev.clientX, ev.clientY);
        if (ev.type === "pointercancel" || !over || !plane.contains(over)) return;
        const at = toWorld(ev.clientX, ev.clientY);
        const f = dropFolder(ev.clientX, ev.clientY, id);
        grouped(async () => {
          await placeAt([id], at);
          if (f) await run(() => api.setParent(b, id, f.id));
        });
      };
      li.addEventListener("pointermove", move);
      li.addEventListener("pointerup", up);
      li.addEventListener("pointercancel", up);
    }),
  );
}
plane.addEventListener("drop", (e) => {
  const id = e.dataTransfer?.getData("application/x-pin");
  if (id) {
    const at = toWorld(e.clientX, e.clientY);
    run(() => api.movePins(S.board!.id, [{ id, x: at.x - 110, y: at.y - 20 }]));
  }
});

// ---------- buttons ----------
function setThemeIcon() {
  const dark = document.documentElement.dataset.theme === "dark";
  $("b-theme").innerHTML = dark ? icons.sun : icons.moon;
  $("b-theme").setAttribute("aria-label", dark ? "Light theme" : "Dark theme");
}
setThemeIcon();
applyCork();
setStringMode(stringMode, true);
// Clicking the mode that's already on goes to the next one (on phones only that button is shown).
document.querySelectorAll<HTMLElement>("[data-sm]").forEach((b) =>
  b.addEventListener("click", () =>
    setStringMode(b.dataset.sm === stringMode ? STRING_MODES[(STRING_MODES.indexOf(stringMode) + 1) % 3] : (b.dataset.sm as StringMode)),
  ),
);
$("b-settings").addEventListener("click", () => showSettings());
// A button clicked or tapped (not reached with the keyboard) gives up the focus right away: 7.css
// draws a focused button in the highlight colour, so a toolbar button looked pressed until something
// else took the focus (e.g. the String button after tying strings). Keyboard users keep the focus.
document.addEventListener(
  "click",
  (e) => {
    const b = (e.target as Element | null)?.closest?.("button");
    if (b && e.detail > 0 && b.closest(".hud, .pin, #viewer .v-bar")) b.blur();
  },
  true,
);

// Phones: From Claude, theme + settings sit in the top bar's right corner; the bottom toolbar and the
// strings/fit group next to it keep the same height.
const touchUi = () => matchMedia("(pointer: coarse)").matches;
{
  const phone = matchMedia("(max-width: 560px)");
  const tl = document.querySelector<HTMLElement>(".hud-tl")!, tr = document.querySelector<HTMLElement>(".hud-tr")!, br = document.querySelector<HTMLElement>(".hud-br")!, tools = document.querySelector<HTMLElement>(".hud-tools")!;
  const place = () => {
    const into = phone.matches ? tl : tr;
    // Phones: the trash can joins the top bar too (the bottom left holds the toolbar there).
    into.append($("b-tray"), $("b-theme"), $("b-settings"));
    // Phones have no room for more in the bottom row: a small bar of its own above it, on the right.
    const own = [$("b-undo"), $("b-redo"), $("b-grid")];
    if (phone.matches) tools.append(...own);
    else $("z-out").before(...own);
    sizes();
  };
  const sizes = () => {
    document.documentElement.style.setProperty("--br-w", `${br.offsetWidth}px`);
    document.documentElement.style.setProperty("--tr-h", `${tr.offsetHeight}px`);
  };
  phone.addEventListener("change", place);
  new ResizeObserver(sizes).observe(tr);
  new ResizeObserver(sizes).observe(br);
  place();
}

// Pictures that can't be loaded (not synced here yet, or offline): a placeholder card instead of
// the broken-image icon, and another try every 15 s until the picture is there.
document.addEventListener("error", (e) => {
  const img = e.target;
  if (!(img instanceof HTMLImageElement) || !img.parentElement?.matches(".polaroid, .shot")) return;
  img.parentElement.classList.add("missing");
  if (img.dataset.retry) return;
  img.dataset.retry = "1";
  const again = () => {
    if (!img.isConnected || !img.parentElement?.classList.contains("missing")) return;
    const src = img.getAttribute("src");
    if (!src) return;
    // Our own pictures (the app's pinasset:// and the server ignore the query): a fresh address, so
    // the engine really asks again instead of remembering the failure. Web pictures: just reload.
    const ours = !/^https?:\/\//i.test(src) || src.startsWith(location.origin);
    const n = Number(img.dataset.retry) + 1;
    img.dataset.retry = String(n);
    img.setAttribute("src", ours && !src.startsWith("data:") ? `${src.replace(/[?&]r=\d+$/, "")}${src.replace(/[?&]r=\d+$/, "").includes("?") ? "&" : "?"}r=${n}` : src);
    setTimeout(again, 15_000);
  };
  setTimeout(again, 15_000);
}, true);
document.addEventListener("load", (e) => {
  if (!(e.target instanceof HTMLImageElement)) return;
  const img = e.target;
  img.parentElement?.classList.remove("missing");
  // Preview pictures fill their frame; tall ones (products, covers) are shown whole instead.
  if (img.parentElement?.classList.contains("shot")) img.classList.toggle("whole", img.naturalWidth < img.naturalHeight * 1.3);
  // Animated GIFs get a pause button; ones the user paused show their still frame again.
  const btn = img.parentElement?.querySelector<HTMLButtonElement>("[data-gif]");
  const id = (img.closest(CARD) as HTMLElement | null)?.dataset.id;
  if (!btn || !id || !S.board) return;
  const board = S.board.id;
  const asset = byId(id)?.asset;
  isAnimated(img.currentSrc || img.src, asset ? { board, file: asset } : undefined).then((moving) => {
    if (!moving || !img.isConnected) return;
    btn.hidden = false;
    if (isPaused(board, id)) gifButton(img, btn, true);
  });
}, true);

/** Pauses or plays a GIF on the board (the button shows what a click does next). */
function gifButton(img: HTMLImageElement, btn: HTMLButtonElement, paused: boolean) {
  if (paused) freeze(img);
  else unfreeze(img);
  btn.textContent = paused ? "▶" : "⏸";
  btn.title = paused ? "Play" : "Pause";
  btn.setAttribute("aria-label", paused ? "Play the GIF" : "Pause the GIF");
  img.parentElement?.classList.toggle("gif-paused", paused);
}

// The sync state as a dot on the ⚙ button (desktop and phone app, when syncing is set up).
function startSyncDot() {
  const dot = h("i", { class: "sync-dot", hidden: "" });
  $("b-settings").append(dot);
  const showSync = (st: import("./api").SyncStatus) => {
    dot.hidden = st.state === "off";
    dot.dataset.s = st.state;
    $("b-settings").title = st.state === "off" ? "Settings" : `Settings · ${syncLine(st)}`;
  };
  api.syncStatus().then(showSync).catch(() => {});
  watchSync(showSync);
}
$("b-theme").addEventListener("click", () => {
  const t: Theme = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  document.documentElement.dataset.theme = t;
  applyCork();
  try {
    localStorage.setItem("pb.theme", t);
  } catch {}
  setThemeIcon();
});
$("b-boards").addEventListener("click", () => toggleBoards());
$("board-name").addEventListener("click", () => renameBoard());
$("b-note").addEventListener("click", () => addNote());
$("b-link").addEventListener("click", () => addLink());
$("b-image").addEventListener("click", () => pickImages());
$("b-path").addEventListener("click", () => addFiles());
$("b-folder").addEventListener("click", newFolder);
$("b-connect").addEventListener("click", () => (S.connect ? stopConnect() : startConnect(S.selected.size === 1 ? [...S.selected][0] : undefined)));
$("b-tray").addEventListener("click", () => toggleTray());
$("trash").addEventListener("click", showTrash);
$("b-search").addEventListener("click", () => showSearch());
$("trash").addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    showTrash();
  }
});
$("b-keys").addEventListener("click", () => showKeys());
$("z-in").addEventListener("click", () => zoomAt(innerWidth / 2, innerHeight / 2, 1.25));
$("z-out").addEventListener("click", () => zoomAt(innerWidth / 2, innerHeight / 2, 0.8));
$("z-level").addEventListener("click", () => {
  const c = { x: innerWidth / 2, y: innerHeight / 2 };
  zoomAt(c.x, c.y, 1 / S.view.z);
});
$("z-fit").addEventListener("click", fit);
$("b-grid").setAttribute("aria-pressed", String(grid.on));
$("b-grid").addEventListener("click", toggleGrid);
$("b-undo").addEventListener("click", undo);
$("b-redo").addEventListener("click", redo);
document.addEventListener("pointerdown", (e) => {
  const t = e.target as Element;
  if (boardsOpen && !t.closest("#boards, #b-boards, .pb-dialog, .shade")) toggleBoards(false);
});

// ---------- logging in to recolo-server (the web page) ----------
function showLogin() {
  if (document.getElementById("login")) return;
  const shade = h("div", { class: "shade login-shade" });
  const win = h("div", { id: "login", class: "window active pb-dialog", role: "dialog", "aria-label": "Log in" });
  win.innerHTML = `
    <div class="title-bar"><div class="title-bar-text">Recolo on your server</div></div>
    <form class="window-body has-space">
      <p>Log in with a device token. Make one on the server:<br><code>recolo-server token add "browser"</code></p>
      <div class="field-row-stacked"><label for="login-token">Token</label><input id="login-token" type="password" autocomplete="current-password" placeholder="pb_…"/></div>
      <p class="login-err" role="alert"></p>
      <section class="dlg-buttons"><button class="default" type="submit">Log in</button></section>
    </form>`;
  win.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    const err = win.querySelector<HTMLElement>(".login-err")!;
    err.textContent = "";
    try {
      await apiMod.serverLoginWith(win.querySelector<HTMLInputElement>("#login-token")!.value);
      location.reload();
    } catch (x) {
      err.textContent = String(x);
    }
  });
  win.addEventListener("keydown", (e) => e.stopPropagation());
  document.body.append(shade, win);
  win.querySelector<HTMLInputElement>("#login-token")!.focus();
}
addEventListener("pb-login", showLogin);
addEventListener("pb-reload", () => reload());

// ---------- text ----------
/** Menus and windows follow Android's text size; the cards don't, a board is the same size everywhere. */
function textSize() {
  const t = android?.textSize?.() ?? 1;
  document.documentElement.style.setProperty("--text", String(Math.min(1.6, Math.max(0.8, t || 1))));
}
textSize();
document.addEventListener("visibilitychange", () => document.hidden || textSize());
/** Our font (style.css). Cards are measured, so it has to be there before the first one is drawn. */
const fonts = Promise.all([300, 400, 600, 700].map((w) => document.fonts.load(`${w} 12px Selawik`))).catch(() => {});

// ---------- start ----------
(async () => {
  await Promise.all([init(), Promise.race([fonts, new Promise((r) => setTimeout(r, 2000))])]);
  // Slower than that: measured again when it arrives.
  fonts.then(() => {
    textCache.clear();
    if (S.board) drawStrings();
  });
  if (inTauri) platform = (await api.info().catch(() => null))?.engine === "android-webview" ? "android" : "desktop";
  else if (android) platform = "android"; // tests
  // Tests of the desktop-only bits in the browser preview (mock data only, never a server).
  else if (!apiMod.onServer && new URLSearchParams(location.search).has("desktop")) platform = "desktop";
  $("b-path").title = platform === "desktop" ? "Pin files on this computer (right-click the cork for folders, or to copy files into the board)" : "Add files (copied into the board)";
  if (apiMod.onServer && !apiMod.serverLogin) return showLogin();
  document.documentElement.classList.toggle("on-server", apiMod.onServer);
  let last: string | undefined;
  try {
    last = localStorage.getItem("pb.board") ?? undefined;
  } catch {}
  await openBoard(last);
  onBoardChanged(
    (id) => {
      if (id === S.board?.id && !S.busy && !drag) reload();
      else if (peeks.has(id)) loadPeeks([id]);
      refreshBoards();
      if (id !== S.board?.id) reloadReminders(1000);
    },
    () => (refreshBoards(), reloadReminders(1000)),
  );
  startReminders({ label, show: goToPin, saved: (b) => b.id === S.board?.id && setBoard(b) });
  // "today 18:00" becomes red at 18:00, "tomorrow" becomes "today".
  setInterval(() => !drag && S.board?.pins.some((p) => p.remind) && render(), 5000);
  if (!apiMod.onServer) startSyncDot();
  if (platform === "android") {
    // A share arrives while the app comes to the front; a big file takes a moment to copy, so look
    // again a few times.
    const look = () => [0, 1000, 2500, 5000, 9000, 15000].forEach((ms) => setTimeout(takeShared, ms));
    look();
    window.addEventListener("recolo-voice", takeShared);
    tellAndroid();
    document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && look());
  }
  plane.focus();
})();
