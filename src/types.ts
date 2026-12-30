// Mirrors crates/recolo-core (board.json).

export type Kind = "note" | "link" | "image" | "file" | "dir" | "folder";

export interface Pin {
  id: string;
  kind: Kind;
  x: number;
  y: number;
  w: number;
  h?: number;
  title?: string;
  text?: string;
  url?: string;
  path?: string;
  asset?: string;
  color?: string;
  parent?: string;
  /** A subpin: the pin it's stuck to (it's drawn on that card and goes along with it). */
  on?: string;
  folded?: boolean;
  inbox?: boolean;
  by?: string;
  /** What AI assistants (the MCP server) may do with it; absent: open. Folders pass it on. */
  ai?: AiRule;
  /** Reminds at a time (or is an alarm). */
  remind?: Remind;
  created: number;
  updated: number;
}

export interface Edge {
  id: string;
  from: string;
  to: string;
  label?: string;
  /** Arrowheads: "to" points at the `to` pin; none: a plain string. */
  arrow?: Arrow;
}

export type Arrow = "to" | "from" | "both" | "none";

export interface Board {
  format: number;
  id: string;
  name: string;
  rev: number;
  created: number;
  updated: number;
  pins: Pin[];
  edges: Edge[];
  next: number;
  /** Shared with AI assistants (the MCP server). Off by default. */
  ai_share?: boolean;
  /** The board this one is a part of (a sub-board). */
  sub_of?: string;
  /** The trash (deletion history), oldest first. */
  trash?: TrashEntry[];
}

/** One removal kept in a board's trash (recolo-core TrashEntry). */
export interface TrashEntry {
  id: string;
  /** When (ms). */
  at: number;
  /** Who: "app", "cli", "claude", a device name… */
  by?: string;
  pins: Pin[];
  edges?: Edge[];
  /** Pins that were inside a removed folder: pin id -> folder id. */
  kids?: Record<string, string>;
}

export interface BoardSummary {
  id: string;
  name: string;
  pins: number;
  inbox: number;
  updated: number;
  default: boolean;
  ai_share: boolean;
  /** The board it's a sub-board of (as long as a pin there shows it). */
  sub_of?: string;
}

export type AiRule = "open" | "read_only" | "hidden";

export interface NewPin {
  kind: Kind;
  title?: string;
  text?: string;
  url?: string;
  path?: string;
  asset?: string;
  color?: string;
  parent?: string;
  /** Pin to stick it to, as a subpin. */
  on?: string;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  /** Into the From Claude tray (only without a folder and a spot), as pins from AI assistants arrive. */
  inbox?: boolean;
  remind?: Remind;
}

export type Repeat = "once" | "daily" | "weekdays" | "weekly" | "monthly" | "yearly";

/** When a pin reminds, and how far that got (recolo-core Remind). Times: "2027-01-31T08:00", wall clock. */
export interface Remind {
  at: string;
  repeat?: Repeat;
  /** Rings until someone reacts. */
  loud?: boolean;
  /** The pin is an alarm clock of its own. */
  clock?: boolean;
  off?: boolean;
  /** Answered up to this time. */
  seen?: string;
  /** Put off until then. */
  snooze?: string;
}

export interface PinPatch {
  title?: string;
  text?: string;
  url?: string;
  path?: string;
  /** Links: their preview picture ("" takes it away). */
  asset?: string;
  color?: string;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  inbox?: boolean;
}

export interface Change {
  board: Board;
  pin?: Pin | null;
}

export interface Removed {
  pins: Pin[];
  edges: Edge[];
}

export const COLORS = ["red", "blue", "green", "yellow", "purple", "grey"] as const;

// Same numbers as recolo-core.
export const FOLDED_W = 200;
export const FOLDED_H = 120;
export const FOLDER_H = 320;
export const FOLDER_BAR = 34;

/** A search hit (recolo-core Found). */
export interface Found {
  board: string;
  board_name: string;
  pin: Pin;
}

/** Something another app shared to Recolo (Android share menu). */
export interface Shared {
  text: string;
  subject: string;
  files: { path: string; name: string; mime: string }[];
  /** Spoken, not shared: ask where it goes. */
  voice?: boolean;
  /** When it was said (ms). */
  at?: number;
}

/** A board in miniature, for the pin that shows it (recolo-core Peek). */
export interface Peek {
  id: string;
  name: string;
  sub_of?: string;
  pins: number;
  items: { kind: Kind; x: number; y: number; w: number; h: number; color?: string; asset?: string; folded?: boolean }[];
  lines: [number, number][];
}

/** A pin that shows another board is a link to this + the board's id. */
export const BOARD_URL = "recolo://board/";
export const boardRef = (p?: { kind: Kind; url?: string } | null): string | undefined => (p?.kind === "link" && p.url?.startsWith(BOARD_URL) && p.url.slice(BOARD_URL.length)) || undefined;
