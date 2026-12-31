// Talks to the Rust side (src-tauri/src/lib.rs). As the web page of recolo-server it talks to
// the server's API instead; in a plain browser (`npm run dev` for layout work) to an in-memory board.

import type { Arrow, AiRule, Board, BoardSummary, Change, Edge, Found, NewPin, Peek, Pin, PinPatch, Remind, Removed, Shared } from "./types";
import { mock, mockEvents } from "./mock";

/** Per-computer settings (the app's config folder, not the shared data folder). */
export interface VideoSettings {
  transcode: boolean;
  when: "button" | "play" | "background";
  cache_dir: string;
  keep_days: number;
  max_mb: number;
  ffmpeg: string;
}
export interface Settings {
  video: VideoSettings;
}
export interface CacheInfo {
  ffmpeg: string | null;
  cache_dir: string;
  default_cache_dir: string;
  files: number;
  bytes: number;
}

/** Syncing with a recolo-server (Settings → Sync), as the app reports it. */
export interface SyncStatus {
  state: "off" | "syncing" | "ok" | "offline" | "error";
  server: string;
  device: string;
  message: string;
  last_ok: number;
  last: null | { sent: number; received: number; deleted_here: number; deleted_there: number; pictures_up: number; pictures_down: number; problems: string[]; waiting?: string[] };
}

/** The server as its admins see it (Settings → Server); other devices only get the first three. */
export interface ServerInfo {
  admin: boolean;
  device: string;
  version: string;
  devices?: { name: string; created: number; last_used: number; admin: boolean; notes_only?: boolean; me: boolean }[];
  ai?: { id: string; name: string; device: string; created: number; last_used: number }[];
  downloads?: { title: string; tag: string; files: number; checked: number; error: string; version?: string } | null;
  /** When the server was started (ms). */
  started?: number;
  /** Whether it can update itself (missing: a server from before 0.26.0). */
  updates?: boolean;
  boards?: number;
  bytes?: number;
  download_bytes?: number;
  max_file_mb?: number;
  /** Set by RECOLO_MAX_FILE_MB on the server: can't be changed here. */
  max_file_fixed?: boolean;
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Android's own side of the app (packaging/android). */
interface Android {
  // Reminders.kt
  setReminders(json: string): void;
  takeAnswers(): string;
  clear(key: string): void;
  takeOpen(): string;
  allowed(): boolean;
  ask(): void;
  // MainActivity.kt
  /** The text size set in Android's settings (1: normal). */
  textSize?(): number;
  /** Which part of a board is on the screen (its middle and width): its homescreen widget shows the same. */
  look?(board: string, x: number, y: number, width: number): void;
  /** Brings up the keyboard for the focused text field. */
  keyboard?(): void;
  /** Opens the system's speech window; what was said arrives like something shared (`voice`), with a "recolo-voice" event. */
  listen?(): void;
  /** Which language it listens in ("": the device's), and the words (JSON list) that open Recolo at once. */
  voice?(lang: string, now: string): void;
  /** Plays a YouTube video in a window over the board. */
  youtube?(id: string, start: number, title: string): void;
  /** Opens a file kept in a board in another app; says what's wrong if that can't be done. */
  openFile(board: string, asset: string): string;
}
export const android = (window as unknown as { RecoloAndroid?: Android }).RecoloAndroid;

/** Running as the web page of recolo-server (found out by init()), and whether we're logged in. */
export let onServer = false;
export let serverLogin = false;
export let serverDevice = "";

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (inTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  if (onServer) return serverCall(cmd, args) as Promise<T>;
  return mock(cmd, args) as Promise<T>;
}

async function serverFetch(path: string, init: RequestInit = {}): Promise<Response> {
  const r = await fetch(path, { credentials: "same-origin", ...init, headers: { "Content-Type": "application/json", ...(init.headers ?? {}) } });
  if (r.status === 401) {
    serverLogin = false;
    window.dispatchEvent(new Event("pb-login"));
    throw "Please log in again";
  }
  if (!r.ok) throw (await r.json().catch(() => ({ error: r.statusText }))).error ?? r.statusText;
  return r;
}

/** The commands on the server; the ones that need this computer answer here. */
async function serverCall(cmd: string, args: Record<string, unknown>): Promise<unknown> {
  const desktopOnly = (what: string) => Promise.reject(`${what} only works in the desktop app`);
  switch (cmd) {
    case "get_settings":
      return { video: { transcode: false, when: "button", cache_dir: "", keep_days: 30, max_mb: 2048, ffmpeg: "" } };
    case "set_settings":
      return null;
    case "video_info":
      return { ffmpeg: null, cache_dir: "", default_cache_dir: "", files: 0, bytes: 0 };
    case "video_cached":
      return false;
    case "video_convert":
      return desktopOnly("Converting videos");
    case "video_cache_clear":
      return 0;
    case "video_cache_open":
    case "reveal_pin":
    case "set_location":
      return desktopOnly("That");
    case "get_location":
      return { current: "on the server", chosen: null, system: "", env: true };
    case "app_info":
      return { data_dir: "server", version: "", engine: "web" };
    case "server_admin": {
      const r = args.action
        ? await serverFetch(`/api/admin/${args.action}`, { method: "POST", body: JSON.stringify(args.args) })
        : await serverFetch("/api/admin");
      return r.json();
    }
    case "open_pin": {
      // Links open in a new tab; files and folders live on some computer, not here.
      const r = await serverFetch(`/api/boards/${encodeURIComponent(String(args.board))}`);
      const b = (await r.json()) as Board;
      const p = b.pins.find((x) => x.id === args.id);
      if (p?.url) {
        window.open(p.url, "_blank", "noopener");
        return null;
      }
      return desktopOnly("Opening files and folders");
    }
  }
  const r = await serverFetch(`/api/cmd/${cmd}`, { method: "POST", body: JSON.stringify(args) });
  return r.json();
}

/** Logs in to recolo-server with a device token (sets a cookie). */
export async function serverLoginWith(token: string): Promise<void> {
  const r = await fetch("/api/login", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ token }) });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw v.error ?? "Couldn't log in";
  serverLogin = true;
  serverDevice = v.device ?? "";
}

export async function serverLogout(): Promise<void> {
  await fetch("/api/logout", { method: "POST", credentials: "same-origin" }).catch(() => {});
  serverLogin = false;
}

export const api = {
  listBoards: () => call<BoardSummary[]>("list_boards"),
  openBoard: (board?: string) => call<Board>("open_board", { board: board ?? null }),
  createBoard: (name: string) => call<Board>("create_board", { name }),
  renameBoard: (board: string, name: string) => call<Board>("rename_board", { board, name }),
  deleteBoard: (board: string) => call<void>("delete_board", { board }),
  setDefaultBoard: (board: string) => call<void>("set_default_board", { board }),
  addPin: (board: string, pin: NewPin) => call<Change>("add_pin", { board, pin }),
  /** A new board as a part of this one, with the pin that shows it. */
  makeSubBoard: (board: string, name: string, x: number, y: number, parent?: string) => call<Change>("make_sub_board", { board, name, x, y, parent: parent ?? null }),
  /** Boards in miniature (those that aren't here are left out). */
  peekBoards: (ids: string[]) => call<Peek[]>("peek_boards", { ids }),
  /** Makes a board a sub-board of another, or (null) a board of its own. */
  setSubOf: (board: string, parent: string | null) => call<Board>("set_sub_of", { board, parent }),
  updatePin: (board: string, id: string, patch: PinPatch) => call<Change>("update_pin", { board, id, patch }),
  movePins: (board: string, moves: { id: string; x: number; y: number }[]) => call<Change>("move_pins", { board, moves }),
  /** Sticks a pin to another as its subpin (null: takes it off). */
  setOn: (board: string, id: string, host: string | null) => call<Change>("set_on", { board, id, host }),
  setParent: (board: string, id: string, folder: string | null) => call<Change>("set_parent", { board, id, folder }),
  removePins: (board: string, ids: string[]) => call<{ board: Board; removed: Removed }>("remove_pins", { board, ids }),
  restore: (board: string, removed: Removed) => call<Change>("restore", { board, removed }),
  /** Puts a removal from the trash back on the board. */
  trashRestore: (board: string, entry: string) => call<Change>("trash_restore", { board, entry }),
  /** Deletes trash entries for good (null: empties the trash). */
  trashPurge: (board: string, entries: string[] | null) => call<Change>("trash_purge", { board, entries }),
  /** Undo / redo: put these exact pins and lines back, drop the listed ids. */
  putBack: (board: string, pins: Pin[], dropPins: string[], edges: Edge[], dropEdges: string[]) =>
    call<Change>("put_back", { board, pins, dropPins, edges, dropEdges }),
  connect: (board: string, from: string, to: string, label?: string, arrow?: Arrow) =>
    call<Change>("connect", { board, from, to, label: label ?? null, arrow: arrow ?? null }),
  disconnect: (board: string, edge: string) => call<Change>("disconnect", { board, edge }),
  fold: (board: string, id: string, folded: boolean) => call<Change>("fold", { board, id, folded }),
  makeFolder: (board: string, name: string, ids: string[], x?: number, y?: number) =>
    call<Change>("make_folder", { board, name, ids, x: x ?? null, y: y ?? null }),
  importImage: (board: string, name: string, data: string, x?: number, y?: number, parent?: string) =>
    call<Change>("import_image", { board, name, data, x: x ?? null, y: y ?? null, parent: parent ?? null }),
  /** Loads title, description and picture of a link from its page (again: replaces what's there). */
  linkPreview: (board: string, id: string, again: boolean) => call<Change>("link_preview", { board, id, again }),
  /** A picture picked for a link (data: a data: URL). */
  linkPicture: (board: string, id: string, name: string, data: string) => call<Change>("link_picture", { board, id, name, data }),
  addPaths: (board: string, paths: string[], x: number, y: number, parent?: string) =>
    call<Change>("add_paths", { board, paths, x, y, parent: parent ?? null }),
  openPin: (board: string, id: string) => call<void>("open_pin", { board, id }),
  revealPin: (board: string, id: string) => call<void>("reveal_pin", { board, id }),
  info: () => call<{ data_dir: string; version: string; engine: string }>("app_info"),
  /** Share a board with AI assistants (the MCP server) or stop sharing it. */
  setBoardAi: (board: string, share: boolean) => call<Change>("set_board_ai", { board, share }),
  /** What AI may do with these pins: open, read_only, hidden. */
  setAi: (board: string, ids: string[], rule: AiRule) => call<Change>("set_ai", { board, ids, rule }),
  /** Sets a pin's reminder (null: takes it away). */
  setReminder: (board: string, id: string, remind: Remind | null) => call<Change>("set_reminder", { board, id, remind }),
  /** All pins with a reminder, on every board. */
  reminders: () => call<Found[]>("reminders"),
  /** Asks for attention outside the window (desktop app). */
  notify: (title: string, body: string) => call<void>("notify", { title, body }),
  getLocation: () => call<{ current: string; chosen: string | null; system: string; env: boolean }>("get_location"),
  /** Choose the board folder (null: the system default), optionally copying the boards there; restarts the app. */
  setLocation: (dir: string | null, copy: boolean) => call<void>("set_location", { dir, copy }),
  getSettings: () => call<Settings>("get_settings"),
  setSettings: (settings: Settings) => call<void>("set_settings", { settings }),
  videoInfo: () => call<CacheInfo>("video_info"),
  videoCached: (board: string, id: string) => call<boolean>("video_cached", { board, id }),
  /** Converts a video pin's file with ffmpeg; resolves when done (progress: onVideoProgress). */
  videoConvert: (board: string, id: string) => call<void>("video_convert", { board, id }),
  videoCacheClear: () => call<number>("video_cache_clear"),
  videoCacheOpen: () => call<void>("video_cache_open"),
  /** A YouTube video in the browser, from a certain second on. */
  openVideo: async (id: string, start: number) => {
    if (inTauri) return call<void>("open_video", { id, start });
    window.open(`https://www.youtube.com/watch?v=${id}&t=${start}s`, "_blank", "noopener");
  },
  /** Frames of a GIF stored in a board's assets (-1: not a GIF). */
  gifFrames: (board: string, file: string) => call<number>("gif_frames", { board, file }),
  syncStatus: () => call<SyncStatus>("sync_status"),
  /** Checks the address + token with the server, then keeps this device in sync with it. */
  syncConnect: (server: string, token: string) => call<SyncStatus>("sync_connect", { server, token }),
  syncDisconnect: () => call<SyncStatus>("sync_disconnect"),
  syncNow: () => call<void>("sync_now"),
  /** Settings → Server: what there is to see. */
  serverInfo: () => call<ServerInfo>("server_admin", { action: null, args: {} }),
  /** …and changes there (add-device, remove-device, remove-ai, max-file, check-downloads). */
  serverDo: <T = object>(action: string, args: Record<string, unknown> = {}) => call<T>("server_admin", { action, args }),
  /** Pins on all boards with all these words (title, text, address, path). */
  search: (query: string) => call<Found[]>("search", { query }),
  /** Native open dialog (desktop app): chosen files or folders, [] when cancelled. */
  pickPaths: (title: string, folders: boolean) => call<string[]>("pick_paths", { title, folders }),
  /** Copies files on this device into the board (they travel with it to other devices). */
  importLocal: (board: string, paths: string[], x: number, y: number, parent?: string) =>
    call<Change>("import_local", { board, paths, x, y, parent: parent ?? null }),
  /** Things other apps shared to Recolo (Android), each handed over once. */
  takeShared: () => call<Shared[]>("take_shared"),
  /** A file from the page (file chooser) copied into the board. */
  importFile: (board: string, file: File, x: number, y: number, parent?: string) => importFile(board, file, x, y, parent),
  /** Saves a board with its pictures as one file; `path`: where it went ("" if cancelled). */
  exportBoard: (board: string) => exportBoard(board),
  /** Makes a new board from an exported file (a path on this device, or a file from the page). */
  importBoard: (from: string | File) => importBoard(from),
  /** Saves a copy of a pin's picture or file; returns where it went ("" if cancelled). */
  saveCopy: (board: string, pin: Pin) => saveCopy(board, pin),
};

const uploadId = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

/** Hands a file from the page to the app, in parts (Android's IPC only carries JSON, so no raw bodies). */
async function uploadToApp(file: File): Promise<string> {
  const id = uploadId();
  const PART = 4 << 20;
  let offset = 0;
  do {
    const url = await blobDataUrl(file.slice(offset, offset + PART));
    offset = await call<number>("upload_part", { id, offset, data: url.slice(url.indexOf(",") + 1) });
  } while (offset < file.size);
  return id;
}

/** Big files go in parts: proxies in front of the server cap one request (Cloudflare at 100 MB). */
async function uploadToServer<T>(url: string, file: File, headers: Record<string, string> = {}): Promise<T> {
  const PART = 32 << 20;
  const id = uploadId();
  for (let offset = 0; ; offset += PART) {
    const parts: Record<string, string> = file.size > PART ? { "x-upload": id, "x-offset": String(offset), "x-total": String(file.size) } : {};
    const r = await serverFetch(url, { method: "POST", body: file.slice(offset, offset + PART), headers: { ...headers, ...parts, "Content-Type": "application/octet-stream" } });
    if (r.status !== 202) return r.json();
  }
}

async function exportBoard(board: string): Promise<{ path: string; missing: number }> {
  if (inTauri) return call("export_board", { board });
  let href = `/api/boards/${encodeURIComponent(board)}/export`;
  if (onServer) await serverFetch("/api/boards"); // still logged in? (a download can't say so)
  else href = URL.createObjectURL(new Blob([JSON.stringify(await mock("open_board", { board }))]));
  download(href, `${board}.recolo`);
  return { path: "your downloads", missing: 0 };
}

async function importBoard(from: string | File): Promise<Board> {
  if (typeof from === "string") return call<Board>("import_board", { path: from, upload: null });
  if (inTauri) return call<Board>("import_board", { path: null, upload: await uploadToApp(from) });
  if (onServer) return uploadToServer<Board>("/api/import", from);
  return mock("import_board", { json: await from.text() }) as Promise<Board>;
}

/** An ordinary browser download. */
function download(href: string, name: string) {
  const a = document.createElement("a");
  a.href = href;
  a.download = name;
  a.rel = "noopener";
  document.body.append(a);
  a.click();
  a.remove();
}

async function importFile(board: string, file: File, x: number, y: number, parent?: string): Promise<Change> {
  const headers: Record<string, string> = { "x-board": encodeURIComponent(board), "x-name": encodeURIComponent(file.name || "file"), "x-x": String(Math.round(x)), "x-y": String(Math.round(y)), "x-parent": encodeURIComponent(parent ?? "") };
  if (inTauri) return call<Change>("upload_done", { id: await uploadToApp(file), board, name: file.name || "file", x, y, parent: parent ?? null });
  if (onServer) return uploadToServer(`/api/boards/${encodeURIComponent(board)}/upload`, file, headers);
  return mock("import_file", { board, name: file.name, type: file.type, x, y, parent }) as Promise<Change>;
}

function blobDataUrl(b: Blob): Promise<string> {
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error ?? "couldn't read the file");
    r.readAsDataURL(b);
  });
}

async function saveCopy(board: string, pin: Pin): Promise<string> {
  if (inTauri) return call<string>("save_copy", { board, id: pin.id });
  // In a browser: an ordinary download.
  const href = pin.asset ? assetUrlNow(board, pin.asset) : pin.url ?? "";
  if (!href) throw "Nothing to save";
  download(href, pin.title && /\.\w{1,8}$/.test(pin.title) ? pin.title : (pin.asset ?? "").replace(/-[0-9a-f]{8}(\.\w+)$/, "$1") || "picture");
  return "your downloads";
}

/** Changes of the sync status (rounds starting and ending, going offline). */
export async function onSyncStatus(f: (s: SyncStatus) => void): Promise<void> {
  if (onServer) return;
  if (!inTauri) {
    mockEvents.addEventListener("sync-status", (e) => f((e as CustomEvent).detail));
    return;
  }
  const { listen } = await import("@tauri-apps/api/event");
  await listen<SyncStatus>("sync-status", (e) => f(e.payload));
}

/** URL of a picture in a board's assets folder. */
export async function assetUrl(board: string, file: string): Promise<string> {
  if (onServer || !inTauri) return assetUrlNow(board, file);
  const { convertFileSrc } = await import("@tauri-apps/api/core");
  return convertFileSrc(`${board}/${file}`, "pinasset");
}

let convert: ((p: string, proto: string) => string) | null = null;
/** Same as assetUrl, without waiting (after init()). */
export function assetUrlNow(board: string, file: string): string {
  if (onServer) return `/api/boards/${encodeURIComponent(board)}/assets/${encodeURIComponent(file)}`;
  if (!inTauri) return mockAssetUrl(file);
  return convert ? convert(`${board}/${file}`, "pinasset") : "";
}

/** URL of the video/audio file a file pin points to (served by the app's pinfile:// scheme);
 * `transcoded`: the WebM copy ffmpeg made of it. */
export function pinFileUrl(board: string, id: string, transcoded = false): string {
  const q = transcoded ? "?transcoded" : "";
  if (onServer) return "data:,"; // the file is on some computer, not on the server
  if (!inTauri) return `/mock-media/${encodeURIComponent(id)}${q}`; // browser preview: tests serve a sample here
  return convert ? convert(`${board}/${id}`, "pinfile") + q : "";
}

/** ffmpeg's progress while converting a video (done: 0..1). */
export async function onVideoProgress(f: (p: { board: string; id: string; done: number }) => void): Promise<void> {
  if (onServer) return;
  if (!inTauri) {
    mockEvents.addEventListener("video-progress", (e) => f((e as CustomEvent).detail));
    return;
  }
  const { listen } = await import("@tauri-apps/api/event");
  await listen<{ board: string; id: string; done: number }>("video-progress", (e) => f(e.payload));
}

const MEDIA = /\.(mp4|m4v|webm|mkv|mov|ogv|avi)$/i;
/** A video file (by its extension). */
const AUDIO = /\.(mp3|m4a|aac|ogg|oga|opus|wav|flac|weba)$/i;
export const isAudioPath = (path?: string) => !!path && AUDIO.test(path);
export const isVideoPath = (path?: string) => !!path && MEDIA.test(path);

function mockAssetUrl(file: string): string {
  const hue = [...file].reduce((a, c) => a + c.charCodeAt(0), 0) % 360;
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='256' height='160'><rect width='256' height='160' fill='hsl(${hue},70%,78%)'/><circle cx='200' cy='42' r='18' fill='%23fff6c2'/><path d='M0 115 Q60 75 130 110 T256 100 V160 H0Z' fill='%237cc46a'/><path d='M0 138 Q90 108 170 134 T256 126 V160 H0Z' fill='%234fa34a'/></svg>`;
  return `data:image/svg+xml;utf8,${svg.replace(/#/g, "%23")}`;
}

export async function init(): Promise<void> {
  if (!inTauri) {
    // Served by recolo-server? (Its /api/ping says so; the dev server has no such route.)
    try {
      const r = await fetch("/api/ping", { cache: "no-store", credentials: "same-origin", signal: AbortSignal.timeout(3000) });
      const v = r.ok ? await r.json() : null;
      if (v?.app === "recolo-server" || v?.app === "pinboard-server") {
        onServer = true;
        serverLogin = !!v.login;
        serverDevice = v.device ?? "";
      }
    } catch {}
    return;
  }
  const core = await import("@tauri-apps/api/core");
  convert = core.convertFileSrc;
}

/** Board changed on disk (CLI, Claude, the app). */
export async function onBoardChanged(f: (id: string) => void, onList: () => void): Promise<void> {
  if (onServer) {
    // Changes from other devices, Claude and other tabs: a long poll that answers as soon as
    // something changes (or after 25 s with nothing).
    (async () => {
      let since: number | null = null;
      for (;;) {
        try {
          const r = await fetch(since === null ? "/api/changes" : `/api/changes?since=${since}`, { credentials: "same-origin", cache: "no-store" });
          if (r.status === 401) {
            window.dispatchEvent(new Event("pb-login"));
            return;
          }
          const v = await r.json();
          if (v.reset && since !== null) {
            onList();
            window.dispatchEvent(new Event("pb-reload"));
          }
          for (const e of v.events ?? []) {
            if (e.type === "board") f(e.id);
            else if (e.type === "boards") onList();
          }
          since = v.seq;
        } catch {
          await new Promise((res) => setTimeout(res, 3000));
        }
      }
    })();
    return;
  }
  if (!inTauri) return;
  const { listen } = await import("@tauri-apps/api/event");
  await listen<string>("board-changed", (e) => f(e.payload));
  await listen("boards-changed", () => onList());
}

/** Files dropped on the window, with the drop position in CSS pixels. */
export async function onFileDrop(f: (paths: string[], x: number, y: number) => void, hover: (on: boolean) => void): Promise<void> {
  if (!inTauri) return;
  try {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    await getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "over" || p.type === "enter") hover(true);
      else if (p.type === "leave") hover(false);
      else if (p.type === "drop") {
        hover(false);
        const ratio = window.devicePixelRatio || 1;
        f(p.paths, p.position.x / ratio, p.position.y / ratio);
      }
    });
  } catch {
    // Not every runtime reports drops; pasting and the + buttons still work.
  }
}
