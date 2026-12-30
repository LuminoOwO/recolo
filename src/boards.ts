// The boards list (the Boards button, B), in two looks (Settings → Board): "explorer", a window with a
// tree and big miniatures, where a click chooses a board and another click (or Enter) opens it; and
// "start", a menu like the Windows 7 start menu, where a click opens a board right away.

import { api } from "./api";
import { loadGrid } from "./grid";
import { icons } from "./icons";
import type { BoardSummary, Peek } from "./types";
import { esc, h, menu } from "./ui";

export interface BoardsHost {
  boards: () => BoardSummary[];
  current: () => string | undefined;
  refresh: () => Promise<void>;
  open: (id: string) => void;
  create: (name?: string) => void;
  rename: (id: string) => void;
  remove: (id: string) => void;
  makeDefault: (id: string) => void;
  share: (id: string, on: boolean) => void;
  exportBoard: (id: string) => void;
  importBoard: () => void;
  searchPins: (text: string) => void;
  miniature: (k: Peek) => string;
  changed: (time: number) => string;
  /** Called when it opens or closes. */
  shown: (on: boolean) => void;
  /** Puts the keys into the tooltips. */
  keyTitles: () => void;
}

const RECENT = 6; // boards the start menu shows before "All boards"
let host: BoardsHost;
let isOpen = false;
let look: "explorer" | "start" = "explorer";
let chosen: string | undefined;
let query = "";
let all = false; // start menu: every board, with sub-boards
const minis = new Map<string, string>();
const win = h("div", { id: "boards", hidden: "" });

export const boardsOpen = () => isOpen;

export function startBoards(on: BoardsHost) {
  host = on;
  document.body.append(win);
  win.addEventListener("keydown", keydown);
  addEventListener("pb-grid", () => isOpen && loadGrid().boards !== look && build());
}

export function toggleBoards(on = !isOpen) {
  if (on === isOpen) return;
  isOpen = on;
  win.hidden = !on;
  host.shown(on);
  if (!on) return;
  chosen = host.current();
  query = "";
  all = false;
  build();
  host.refresh(); // (calls updateBoards)
  loadMinis();
}

/** The boards with their sub-boards below them. */
function tree(): { b: BoardSummary; level: number }[] {
  const boards = host.boards();
  const out: { b: BoardSummary; level: number }[] = [], done = new Set<string>();
  const add = (b: BoardSummary, level: number) => {
    if (done.has(b.id)) return;
    done.add(b.id);
    out.push({ b, level });
    for (const c of boards) if (c.sub_of === b.id) add(c, level + 1);
  };
  for (const b of boards) if (!b.sub_of) add(b, 0);
  for (const b of boards) add(b, 0); // two boards inside each other (made on two devices)
  return out;
}

const find = (id?: string) => host.boards().find((b) => b.id === id);
const plural = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
const mini = (id: string) => `<span class="mini">${minis.get(id) ?? ""}</span>`;
const waiting = (b: BoardSummary) => (b.inbox ? ` <b class="bl-new-pins" title="Waiting for a place">+${b.inbox}</b>` : "");

async function loadMinis(only?: string[]) {
  try {
    for (const k of await api.peekBoards(only ?? host.boards().map((b) => b.id))) minis.set(k.id, host.miniature(k));
  } catch {
    return;
  }
  if (isOpen) fill();
}

/** The boards changed (names, pins, new ones); `id`: the pins of this one did. */
export function updateBoards(id?: string) {
  if (!isOpen) return;
  if (id) return void loadMinis([id]);
  if (!find(chosen)) chosen = host.current();
  fill();
  const fresh = host.boards().filter((b) => !minis.has(b.id)).map((b) => b.id);
  if (fresh.length) loadMinis(fresh);
}

/** What the list shows now. */
function shown(): { b: BoardSummary; level: number }[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length) return tree().filter(({ b }) => words.every((w) => b.name.toLowerCase().includes(w))).map(({ b }) => ({ b, level: 0 }));
  if (look === "explorer" || all || host.boards().length <= RECENT) return tree();
  const cur = host.current();
  return host.boards().slice().sort((a, b) => Number(b.id === cur) - Number(a.id === cur) || b.updated - a.updated).slice(0, RECENT).map((b) => ({ b, level: 0 }));
}

// ---------- the frame ----------
function build() {
  look = loadGrid().boards;
  win.className = look === "explorer" ? "window glass active pb-panel bx" : "hud bs";
  const find = `<input class="bl-find" type="search" placeholder="Search boards" aria-label="Search boards" autocomplete="off"/>`;
  win.innerHTML = look === "explorer"
    ? `<div class="title-bar"><div class="title-bar-text">Boards</div>
        <div class="title-bar-controls"><button aria-label="Close" data-do="close"></button></div></div>
      <div class="window-body">
        <div class="bx-tools"><button data-do="new">New board</button><button data-do="open">Open</button><button data-do="rename" class="wide">Rename</button><button data-do="export" class="wide" data-key="export" data-title="Save this board with its pictures as one file%">Export…</button><button data-do="import" class="wide" data-key="import" data-title="Make a new board from an exported file%">Import…</button><button data-do="delete" class="wide">Delete…</button><button data-do="more" class="slim">More ▾</button>${find}</div>
        <div class="bx-main"><nav class="bx-nav" aria-label="Boards"></nav><ul class="bl-list" role="listbox" aria-label="Boards" tabindex="0"></ul></div>
        <div class="bx-info"></div>
      </div>`
    : `<div class="bs-left"><ul class="bl-list" role="listbox" aria-label="Boards" tabindex="0"></ul><button class="bs-all" data-do="all"></button>${find}</div>
      <div class="bs-right"></div>`;
  const input = win.querySelector<HTMLInputElement>(".bl-find")!;
  input.value = query;
  host.keyTitles();
  input.addEventListener("input", () => {
    query = input.value;
    const first = shown()[0];
    if (query.trim() && first && !shown().some(({ b }) => b.id === chosen)) chosen = first.b.id;
    fill();
  });
  fill();
  if (!matchMedia("(pointer: coarse)").matches) (look === "start" ? input : win.querySelector<HTMLElement>(".bl-list")!).focus({ preventScroll: true });
  win.querySelector(`.bl-list [aria-selected="true"]`)?.scrollIntoView({ block: "nearest" });
}

// ---------- what's in it ----------
function fill() {
  const list = win.querySelector<HTMLElement>(".bl-list")!, rows = shown(), cur = host.current(), top = list.scrollTop;
  const place = (b: BoardSummary) => (b.sub_of ? host.boards().find((x) => x.id === b.sub_of)?.name : undefined);
  list.innerHTML = rows
    .map(({ b, level }) => {
      const cls = [level || (look === "explorer" && b.sub_of) ? "is-sub" : "", b.id === cur ? "is-open" : ""].filter(Boolean).join(" ");
      const start = `<li role="option" aria-selected="${b.id === chosen}" data-id="${esc(b.id)}" class="${cls}" title="${esc(b.name)}"`;
      return look === "explorer"
        ? `${start}>${mini(b.id)}<span class="bl-name">${esc(b.name)}</span><small>${place(b) ? `in ${esc(place(b)!)}` : `${plural(b.pins, "pin")}${b.ai_share ? " · AI" : ""}`}${waiting(b)}</small></li>`
        : `${start} style="--level:${Math.min(level, 4)}">${mini(b.id)}<span class="bl-name">${esc(b.name)}</span><small>${b.pins}${waiting(b)}</small></li>`;
    })
    .join("") + (query.trim() ? `${rows.length ? "" : `<li class="none">No board is called that.</li>`}<li class="bl-pins" data-do="pins">${icons.search}<span>Search the pins for “${esc(query.trim())}”</span></li>` : "");
  list.scrollTop = top;
  const b = find(chosen);
  if (look === "explorer") {
    const item = (x: BoardSummary, level: number) => `<button data-nav="${esc(x.id)}" class="${x.id === chosen ? "on" : ""}" style="--level:${Math.min(level, 5)}">${icons.boards}<span>${esc(x.name)}</span></button>`;
    const shared = host.boards().filter((x) => x.ai_share);
    const nav = win.querySelector<HTMLElement>(".bx-nav")!, at = nav.scrollTop;
    nav.innerHTML = `<b>Boards</b>${tree().map(({ b: x, level }) => item(x, level)).join("")}${shared.length ? `<b>Shared with AI</b>${shared.map((x) => item(x, 0)).join("")}` : ""}`;
    nav.scrollTop = at;
    const subs = b ? host.boards().filter((x) => x.sub_of === b.id).length : 0;
    win.querySelector(".bx-info")!.innerHTML = b
      ? `${mini(b.id)}<div class="bx-about"><b>${esc(b.name)}</b> <span>${plural(b.pins, "pin")}${subs ? `, ${plural(subs, "sub-board")}` : ""}</span><br><small>Changed ${esc(host.changed(b.updated))}${b.default ? " · Default board" : ""}</small></div>
        ${b.default ? "" : `<button data-do="default" title="The board that new things go to when none is named">Make default</button>`}
        <span class="bl-ai" title="Share with AI assistants (MCP)"><input type="checkbox" id="bl-ai-${esc(b.id)}" ${b.ai_share ? "checked" : ""}/><label for="bl-ai-${esc(b.id)}">Share with AI</label></span>`
      : "";
  } else {
    const more = win.querySelector<HTMLElement>(".bs-all")!;
    more.hidden = !!query.trim() || host.boards().length <= RECENT;
    more.innerHTML = all ? "◂ Recent boards" : "All boards ▸";
    win.querySelector(".bs-right")!.innerHTML = `${b ? `${mini(b.id)}<b class="bs-name">${esc(b.name)}</b><small class="bs-about">${plural(b.pins, "pin")} · ${esc(host.changed(b.updated))}</small>
      <button data-do="rename">Rename…</button>${b.default ? "" : `<button data-do="default">Make default</button>`}
      <span class="bl-ai" title="Share with AI assistants (MCP)"><input type="checkbox" id="bl-ai-${esc(b.id)}" ${b.ai_share ? "checked" : ""}/><label for="bl-ai-${esc(b.id)}">Share with AI</label></span>
      <button data-do="export">Export…</button><button data-do="delete">Delete…</button><hr>` : ""}<button data-do="new">New board…</button><button data-do="import">Import…</button>`;
  }
  win.querySelectorAll<HTMLButtonElement>(".bx-tools [data-do]").forEach((x) => (x.disabled = !b && !["new", "import", "more"].includes(x.dataset.do!)));
}

function choose(id: string) {
  if (id === chosen) return;
  chosen = id;
  fill();
  win.querySelector(`.bl-list [aria-selected="true"]`)?.scrollIntoView({ block: "nearest" });
}

function act(what: string) {
  const id = chosen;
  if (what === "close") toggleBoards(false);
  else if (what === "new") host.create();
  else if (what === "import") host.importBoard();
  else if (what === "all") {
    all = !all;
    fill();
  } else if (what === "pins") {
    const q = query.trim();
    toggleBoards(false);
    host.searchPins(q);
  } else if (!find(id)) return;
  else if (what === "open") host.open(id!);
  else if (what === "rename") host.rename(id!);
  else if (what === "default") host.makeDefault(id!);
  else if (what === "export") host.exportBoard(id!);
  else if (what === "delete") host.remove(id!);
}

function showMenu(x: number, y: number) {
  const b = find(chosen);
  if (!b) return;
  const item = (label: string, what: string) => ({ label, run: () => act(what) });
  menu(x, y, [
    item("Open", "open"),
    item("Rename…", "rename"),
    ...(b.default ? [] : [item("Make default", "default")]),
    { label: b.ai_share ? "Stop sharing with AI" : "Share with AI", icon: icons.ai, run: () => host.share(b.id, !b.ai_share) },
    item("Export…", "export"),
    item("Delete…", "delete"),
    { label: "", divider: true },
    item("Import a board…", "import"),
  ]);
}

// ---------- mouse, touch, keys ----------
win.addEventListener("click", (e) => {
  const t = e.target as Element;
  const nav = t.closest<HTMLElement>("[data-nav]")?.dataset.nav;
  if (nav) return nav === chosen ? openClicked(nav) : choose(nav);
  const what = t.closest<HTMLElement>("[data-do]");
  if (what?.dataset.do === "more") {
    const r = what.getBoundingClientRect();
    return showMenu(r.left, r.bottom + 2);
  }
  if (what) return act(what.dataset.do!);
  const id = t.closest<HTMLElement>("li[data-id]")?.dataset.id;
  if (!id) return;
  if (look === "start" || id === chosen) openClicked(id);
  else choose(id);
});
/** Opens it; a second click of a double-click doesn't reach the board that comes up (it would make a note). */
function openClicked(id: string) {
  const until = performance.now() + 400, kinds = ["pointerdown", "pointerup", "click", "dblclick"] as const;
  const swallow = (e: Event) => performance.now() < until && (e.stopPropagation(), e.preventDefault());
  kinds.forEach((k) => window.addEventListener(k, swallow, true));
  setTimeout(() => kinds.forEach((k) => window.removeEventListener(k, swallow, true)), 420);
  host.open(id);
}
win.addEventListener("change", (e) => {
  const t = e.target as HTMLInputElement;
  if (t.id.startsWith("bl-ai-")) host.share(t.id.slice(6), t.checked);
});
win.addEventListener("contextmenu", (e) => {
  const t = e.target as Element;
  const id = t.closest<HTMLElement>("li[data-id]")?.dataset.id ?? t.closest<HTMLElement>("[data-nav]")?.dataset.nav;
  if (t.closest("input")) return;
  e.preventDefault();
  if (!id) return;
  choose(id);
  showMenu(e.clientX, e.clientY);
});
// Start menu: the right side follows the mouse, a little late, so it can cross other boards on its way there.
let hover = 0;
win.addEventListener("pointerover", (e) => {
  clearTimeout(hover);
  const id = look === "start" && e.pointerType === "mouse" ? (e.target as Element).closest<HTMLElement>("li[data-id]")?.dataset.id : undefined;
  if (id && id !== chosen) hover = window.setTimeout(() => choose(id), 140);
});

function keydown(e: KeyboardEvent) {
  const t = e.target as HTMLElement, input = t.matches(".bl-find"), list = t.matches(".bl-list");
  if (e.key === "Escape" && input) {
    e.stopPropagation();
    if (!query) return toggleBoards(false);
    (t as HTMLInputElement).value = query = "";
    return fill();
  }
  if ((!input && !list) || e.ctrlKey || e.metaKey || e.altKey) return;
  const ids = shown().map(({ b }) => b.id), at = ids.indexOf(chosen ?? "");
  const cells = [...win.querySelectorAll<HTMLElement>(".bl-list li[data-id]")];
  const columns = look === "explorer" ? Math.max(1, cells.filter((c) => c.offsetTop === cells[0].offsetTop).length) : 1;
  const step = ({ ArrowDown: columns, ArrowUp: -columns, ...(input ? {} : { ArrowRight: 1, ArrowLeft: -1 }) } as Record<string, number>)[e.key];
  if (step) {
    const to = at < 0 ? 0 : at + step;
    if (ids[to]) choose(ids[to]);
  } else if (e.key === "Enter") {
    if (at >= 0) host.open(chosen!);
    else if (query.trim()) act("pins");
  } else if (e.key === "F2") act("rename");
  else if (e.key === "Delete" && list) act("delete");
  else return;
  e.preventDefault();
  e.stopPropagation();
}
