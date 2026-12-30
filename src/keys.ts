// Keyboard shortcuts: what each command does and its keys. The keys can be changed in Settings →
// Shortcuts (kept on this device, only the changed ones). main.ts says what the commands do.
// A key is written the way it's shown: "N", "Ctrl+Shift+Z", "Shift+F10", "?". Cmd counts as Ctrl.

export interface Command {
  id: string;
  what: string;
  keys: string[];
  /** Another way to do it, for the list (not a key that can be changed). */
  also?: string;
}

export const COMMANDS: Command[] = [
  { id: "undo", what: "Undo", keys: ["Ctrl+Z"] },
  { id: "redo", what: "Redo", keys: ["Ctrl+Y", "Ctrl+Shift+Z"] },
  { id: "note", what: "New note", keys: ["N"], also: "double-click the cork" },
  { id: "open", what: "Open: edit a note, view a picture, open a link or file, fold a folder", keys: ["Enter"], also: "double-click" },
  { id: "edit", what: "Edit title, text, address or path (nothing selected: rename the board)", keys: ["F2"] },
  { id: "remove", what: "Remove the selection (into the trash)", keys: ["Delete", "Backspace"] },
  { id: "trash", what: "Trash: put removed pins back (drag pins onto the can to remove them)", keys: ["T"] },
  { id: "voice", what: "Voice note: speak, then say where it goes", keys: ["V"] },
  { id: "link", what: "Pin a web link", keys: ["K"] },
  { id: "picture", what: "Pin a picture", keys: ["P"] },
  { id: "file", what: "Add files (desktop app: pin them where they are; phones: copy them into the board)", keys: ["O"] },
  { id: "save", what: "Save a copy of the selected picture or file", keys: ["Ctrl+S"] },
  { id: "search", what: "Search all boards", keys: ["Ctrl+F", "/"] },
  { id: "folder", what: "New folder around the selection", keys: ["G", "Ctrl+G"] },
  { id: "string", what: "String mode on / off", keys: ["S"] },
  { id: "arrow", what: "Arrow mode on / off (strings with an arrowhead)", keys: ["A"] },
  { id: "colour", what: "Next pushpin colour for the selection", keys: ["C"] },
  { id: "remind", what: "Reminder for the selected pin (nothing selected: a new alarm)", keys: ["R"] },
  { id: "subpin", what: "Add a subpin to the selected pin", keys: ["M"] },
  { id: "menu", what: "Menu for the selection (or the board)", keys: ["Shift+F10", "ContextMenu"] },
  { id: "duplicate", what: "Duplicate", keys: ["Ctrl+D"] },
  { id: "all", what: "Select everything", keys: ["Ctrl+A"] },
  { id: "zoomin", what: "Zoom in", keys: ["Ctrl++", "Ctrl+="] },
  { id: "zoomout", what: "Zoom out", keys: ["Ctrl+-"] },
  { id: "fit", what: "Show everything", keys: ["Home", "Ctrl+0"] },
  { id: "zoom100", what: "Zoom to 100%", keys: ["Ctrl+1"] },
  { id: "fitsel", what: "Zoom to the selection", keys: ["F"] },
  { id: "strings", what: "Strings: on top / behind the pins / hidden", keys: ["L"] },
  { id: "grid", what: "Grid on / off (lines and snapping)", keys: ["Ctrl+'"] },
  { id: "boards", what: "Boards list", keys: ["B"] },
  { id: "subboard", what: "Pin a board: a new sub-board or one you have", keys: ["Ctrl+B"] },
  { id: "back", what: "Back to the board you came from", keys: ["U"] },
  { id: "next", what: "Next board", keys: ["Ctrl+PageDown"] },
  { id: "prev", what: "Previous board", keys: ["Ctrl+PageUp"] },
  { id: "export", what: "Export the board as a file", keys: ["Ctrl+E"] },
  { id: "import", what: "Import a board from a file", keys: ["Ctrl+O"] },
  { id: "tray", what: "From Claude tray (when pins wait there)", keys: ["I"] },
  { id: "scene", what: "Look at the board in 3D", keys: ["3"] },
  { id: "theme", what: "Light / dark", keys: ["D"] },
  { id: "settings", what: "Settings", keys: ["Ctrl+,"] },
  { id: "keys", what: "The list of shortcuts (type to search it)", keys: ["F1", "?"] },
];

/** What the mouse does, and the keys that always stay the same. */
export const FIXED: [string[], string][] = [
  [["Ctrl+C", "Ctrl+X"], "Copy / cut as text"],
  [["Ctrl+V"], "Paste a picture, link, path or text as a pin (at the mouse; over an open folder: into it)"],
  [["Tab", "Shift+Tab"], "Next / previous pin"],
  [["Arrow keys"], "Move the selection (Shift: further); nothing selected: pan"],
  [["Shift+drag", "Ctrl+click"], "Box-select, add to the selection"],
  [["Space+drag", "middle drag"], "Pan, also over pins"],
  [["Drag a subpin"], "Onto another pin, or onto the cork to make it a pin of its own"],
  [["Alt+drag"], "Place freely (no snapping to pins or the grid)"],
  [["Wheel", "Ctrl+wheel", "pinch"], "Zoom (Shift+wheel: pan sideways)"],
  [["Esc"], "Cancel a drag, close menus, clear the selection"],
];
const RESERVED = new Set(["Escape", "Space", "Tab", "Shift+Tab", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Shift+ArrowLeft", "Shift+ArrowRight", "Shift+ArrowUp", "Shift+ArrowDown", "Ctrl+C", "Ctrl+X", "Ctrl+V", "Shift+Insert"]);
export const isReserved = (key: string) => RESERVED.has(key);

const SHOWN: Record<string, string> = { Delete: "Del", ContextMenu: "Menu key", PageDown: "PgDn", PageUp: "PgUp", ArrowLeft: "←", ArrowRight: "→", ArrowUp: "↑", ArrowDown: "↓", "-": "−" };
/** A key as people read it ("Ctrl+PageDown" → "Ctrl+PgDn"). */
export function showKey(key: string): string {
  const m = /^((?:Ctrl\+|Alt\+|Shift\+)*)([^]+)$/.exec(key)!;
  return m[1] + (SHOWN[m[2]] ?? m[2]);
}

let changed: Record<string, string[]> = {};
try {
  const saved = JSON.parse(localStorage.getItem("pb.keys") ?? "{}");
  for (const c of COMMANDS) if (Array.isArray(saved[c.id])) changed[c.id] = saved[c.id].filter((k: unknown) => typeof k === "string" && k && !isReserved(k));
} catch {}

/** The keys of a command as they are now. */
export const keysOf = (id: string): string[] => changed[id] ?? COMMANDS.find((c) => c.id === id)?.keys ?? [];
export const isChanged = (id: string) => id in changed;
export const anyChanged = () => Object.keys(changed).length > 0;
/** The first key, for menus and tooltips ("" if it has none). */
export const keyHint = (id: string) => (keysOf(id)[0] ? showKey(keysOf(id)[0]) : "");
export const commandFor = (key: string) => COMMANDS.find((c) => keysOf(c.id).includes(key));

function save() {
  try {
    localStorage.setItem("pb.keys", JSON.stringify(changed));
  } catch {}
  dispatchEvent(new Event("pb-keys"));
}

function put(id: string, keys: string[]) {
  const usual = COMMANDS.find((c) => c.id === id)!.keys;
  if (keys.length === usual.length && keys.every((k, i) => k === usual[i])) delete changed[id];
  else changed[id] = keys;
}

export function removeKey(id: string, key: string) {
  put(id, keysOf(id).filter((k) => k !== key));
  save();
}
/** Gives a command a key; whichever had it loses it. */
export function addKey(id: string, key: string) {
  const had = commandFor(key);
  if (had && had.id !== id) put(had.id, keysOf(had.id).filter((k) => k !== key));
  if (!keysOf(id).includes(key)) put(id, [...keysOf(id), key]);
  save();
}
/** Back to the usual keys. Another command that was given one of them loses it. */
export function resetKeys(id?: string) {
  if (!id) changed = {};
  else {
    const usual = COMMANDS.find((c) => c.id === id)!.keys;
    for (const c of COMMANDS) if (c.id !== id && keysOf(c.id).some((k) => usual.includes(k))) put(c.id, keysOf(c.id).filter((k) => !usual.includes(k)));
    delete changed[id];
  }
  save();
}

/** The key (with Ctrl, Alt, Shift) of a key press; null while only those are down. */
export function pressed(e: KeyboardEvent): string | null {
  let k = e.key;
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead", "Process", "Unidentified", "CapsLock", "NumLock", "Fn"].includes(k)) return null;
  const char = [...k].length === 1;
  if (k === " ") k = "Space";
  else if (char && [...k.toUpperCase()].length === 1) k = k.toUpperCase();
  // AltGr types a character ("@", "{"): that isn't Ctrl+Alt. Shift is part of the character for all
  // but letters ("?" is Shift+ß or Shift+/ depending on the keyboard).
  const typed = char && e.getModifierState("AltGraph");
  const shift = e.shiftKey && (!char || k === "Space" || /\p{L}/u.test(k));
  return `${!typed && (e.ctrlKey || e.metaKey) ? "Ctrl+" : ""}${!typed && e.altKey ? "Alt+" : ""}${shift ? "Shift+" : ""}${k}`;
}

/** The command of a key press. Shift alone is ignored if there's nothing for the key with it. */
export function commandOf(e: KeyboardEvent): string | null {
  const key = pressed(e);
  if (!key) return null;
  return (commandFor(key) ?? (key.startsWith("Shift+") && !isReserved(key) ? commandFor(key.slice(6)) : undefined))?.id ?? null;
}
