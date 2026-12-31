// In-memory stand-in for the Rust side, so the UI runs in a plain browser
// (`npm run dev`) with a sample board. Simplified; the real rules live in recolo-core.

import type { Board, Edge, NewPin, Pin, PinPatch, Removed } from "./types";
import { boardRef, BOARD_URL, FOLDED_H, FOLDED_W, FOLDER_BAR, FOLDER_H } from "./types";

const now = () => Date.now();
let boards: Board[] = [];

function sample(): Board {
  const t = now();
  const p = (o: Partial<Pin> & Pick<Pin, "id" | "kind" | "x" | "y" | "w">): Pin => ({ created: t, updated: t, ...o });
  return {
    format: 1,
    id: "project-ideas",
    name: "Project ideas",
    rev: 1,
    created: t,
    updated: t,
    next: 20,
    pins: [
      p({ id: "p1", kind: "note", x: 80, y: 90, w: 230, title: "Recolo app", text: "Physical feel, folders squash pins together, string between stuff. Claude can pin too.", color: "red" }),
      p({ id: "p2", kind: "link", x: 380, y: 70, w: 260, title: "Frutiger Aero Archive", url: "https://frutigeraeroarchive.org/", color: "blue" }),
      p({ id: "p3", kind: "image", x: 700, y: 60, w: 260, asset: "moodboard-sky.png", color: "green" }),
      p({ id: "p4", kind: "folder", x: 1040, y: 80, w: 480, h: 320, title: "ThinkPad T580 mods", folded: true }),
      p({ id: "p5", kind: "note", x: 1060, y: 130, w: 220, parent: "p4", text: "- [ ] charge thresholds 75/80\n- [x] swap BAT1 to front\n- [ ] undervolt -50 mV test", title: "TLP + undervolt" }),
      p({ id: "p6", kind: "file", x: 1300, y: 140, w: 240, parent: "p4", path: "/home/me/thinkpad/battery-log.csv" }),
      p({ id: "p7", kind: "link", x: 80, y: 330, w: 260, title: "recolo", url: "https://github.com/LuminoOwO/recolo", color: "purple" }),
      p({ id: "p8", kind: "folder", x: 400, y: 340, w: 560, h: 300, title: "Homelab rack" }),
      p({ id: "p9", kind: "note", x: 420, y: 400, w: 170, parent: "p8", text: "10\" rack, 4U: switch, Pi 5, the old NAS", color: "yellow" }),
      p({ id: "p10", kind: "link", x: 610, y: 400, w: 220, parent: "p8", title: "Wake-on-LAN", url: "https://wiki.archlinux.org/title/Wake-on-LAN" }),
      p({ id: "p11", kind: "file", x: 420, y: 540, w: 240, parent: "p8", path: "/home/me/homelab/inventory.ods" }),
      p({ id: "p12", kind: "dir", x: 1060, y: 470, w: 240, path: "/home/me/Projects/recolo", color: "yellow" }),
      p({ id: "p13", kind: "image", x: 80, y: 520, w: 240, asset: "desk-setup.jpg", color: "blue" }),
      p({ id: "p14", kind: "note", x: 0, y: 0, w: 220, inbox: true, by: "claude", text: "Idea from Claude: pin colour = tag, filter by colour." }),
    ],
    edges: [
      { id: "e15", from: "p1", to: "p2" },
      { id: "e16", from: "p2", to: "p3", label: "theme refs" },
      { id: "e17", from: "p1", to: "p7" },
      { id: "e18", from: "p9", to: "p10" },
      { id: "e19", from: "p4", to: "p12" },
    ],
  };
}

function board(id: string): Board {
  if (!boards.length) boards = [sample()];
  const b = boards.find((x) => x.id === id);
  if (!b) throw `no board '${id}'`;
  return b;
}

const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

function save(b: Board, pinId?: string | null) {
  b.rev += 1;
  b.updated = now();
  return { board: clone(b), pin: pinId ? clone(b.pins.find((p) => p.id === pinId) ?? null) : null };
}

function kids(b: Board, folder: string): Pin[] {
  const out: Pin[] = [];
  const stack = [folder];
  while (stack.length) {
    const f = stack.pop()!;
    for (const p of b.pins) if (p.parent === f) { out.push(p); if (p.kind === "folder") stack.push(p.id); }
  }
  return out;
}

function addPin(b: Board, n: NewPin): Pin {
  const t = now();
  const id = `p${b.next++}`;
  const w = n.w ?? ({ note: 220, link: 260, image: 260, file: 240, dir: 240, folder: 480 } as const)[n.kind];
  // Like recolo-core: the tray only for pins without a folder or a spot (they sit at 0,0 there);
  // without a spot, a pin in a folder goes inside the folder.
  const inbox = !!n.inbox && !n.parent && n.x == null;
  if (n.on) {
    const host = b.pins.find((x) => x.id === n.on)!;
    n = { ...n, on: host.on ?? host.id };
    const root = b.pins.find((x) => x.id === n.on)!;
    n = { ...n, parent: root.parent, x: root.x, y: root.y + 120 };
  }
  const f = n.parent ? b.pins.find((x) => x.id === n.parent) : undefined;
  const x = n.x ?? (inbox ? 0 : f ? f.x + 20 + 30 * kids(b, f.id).length : 100);
  const y = n.y ?? (inbox ? 0 : f ? f.y + 40 : 100);
  const pin: Pin = { id, kind: n.kind, x: Math.round(x), y: Math.round(y), w, created: t, updated: t, title: n.title, text: n.text, url: n.url, path: n.path, asset: n.asset, color: n.color, parent: n.parent, remind: n.remind };
  if (n.on) pin.on = n.on;
  if (inbox) pin.inbox = true;
  if (n.kind === "folder") pin.h = n.h ?? FOLDER_H;
  b.pins.push(pin);
  return pin;
}

// Settings and the video cache, for the browser preview (the app keeps them in Rust).
export const mockEvents = new EventTarget();
const mockSettings = { video: { transcode: false, when: "button", cache_dir: "", keep_days: 30, max_mb: 2048, ffmpeg: "" } };
const converted = new Set<string>();
let mockLocation: string | null = null;
let mockSync: import("./api").SyncStatus = { state: "off", server: "", device: "", message: "", last_ok: 0, last: null };

export async function mock(cmd: string, a: Record<string, any>): Promise<unknown> {
  await new Promise((r) => setTimeout(r, 5));
  switch (cmd) {
    case "list_boards":
      board("project-ideas");
      return boards.map((b) => ({ id: b.id, name: b.name, pins: b.pins.filter((p) => !p.inbox).length, inbox: b.pins.filter((p) => p.inbox).length, updated: b.updated, default: b.id === "project-ideas", ai_share: !!b.ai_share, sub_of: boards.find((x) => x.id === b.sub_of)?.pins.some((p) => boardRef(p) === b.id) ? b.sub_of : undefined }));
    case "open_board": {
      board("project-ideas");
      const b = boards.find((x) => x.id === a.board || x.name === a.board) ?? boards[0];
      return clone(b);
    }
    case "create_board": {
      const id = String(a.name).toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "board";
      const t = now();
      const b: Board = { format: 1, id, name: a.name, rev: 0, created: t, updated: t, pins: [], edges: [], next: 1 };
      boards.push(b);
      return clone(b);
    }
    case "make_sub_board": {
      const b = board(a.board);
      const made = (await mock("create_board", { name: a.name })) as Board;
      board(made.id).sub_of = b.id;
      const p = addPin(b, { kind: "link", url: BOARD_URL + made.id, x: a.x, y: a.y, parent: a.parent ?? undefined } as NewPin);
      return save(b, p.id);
    }
    case "peek_boards":
      return (a.ids as string[]).flatMap((id) => {
        const b = boards.find((x) => x.id === id);
        if (!b) return [];
        const pins = b.pins.filter((p) => !p.inbox && !b.pins.some((f) => f.folded && kids(b, f.id).includes(p)));
        pins.sort((p, q) => Number(p.kind !== "folder" || !!p.folded) - Number(q.kind !== "folder" || !!q.folded));
        const at = (i: string) => pins.findIndex((p) => p.id === i);
        return [{ id, name: b.name, sub_of: b.sub_of, pins: b.pins.filter((p) => !p.inbox).length, items: pins.map((p) => ({ kind: p.kind, x: p.x, y: p.y, w: p.folded ? FOLDED_W : p.w, h: p.kind === "folder" ? (p.folded ? FOLDED_H : p.h ?? FOLDER_H) : p.kind === "image" ? 200 : 110, color: p.color, asset: p.asset, folded: p.folded })), lines: b.edges.map((e) => [at(e.from), at(e.to)]).filter(([x, y]) => x >= 0 && y >= 0) }];
      });
    case "set_sub_of": { const b = board(a.board); b.sub_of = a.parent ?? undefined; return save(b).board; }
    case "import_board": {
      let b: Board;
      try { b = JSON.parse(a.json); } catch { throw "this isn't an exported board (not a zip file)"; }
      const name = b.name, id = b.id;
      for (let n = 2; boards.some((x) => x.name === b.name); n++) b.name = `${name} (${n})`;
      for (let n = 2; boards.some((x) => x.id === b.id); n++) b.id = `${id}-${n}`;
      boards.push({ ...b, rev: 1, ai_share: false, trash: [] });
      return clone(board(b.id));
    }
    case "rename_board": { const b = board(a.board); b.name = a.name; return save(b).board; }
    case "delete_board": boards = boards.filter((b) => b.id !== a.board); return null;
    case "set_default_board": return null;
    case "add_pin": { const b = board(a.board); const p = addPin(b, a.pin); return save(b, p.id); }
    case "update_pin": {
      const b = board(a.board);
      const p = b.pins.find((x) => x.id === a.id)!;
      const patch = a.patch as PinPatch;
      const dx = (patch.x ?? p.x) - p.x, dy = (patch.y ?? p.y) - p.y;
      Object.assign(p, Object.fromEntries(Object.entries(patch).filter(([, v]) => v !== undefined && v !== null)));
      if (patch.color === "") delete p.color;
      if (p.kind === "folder" && (dx || dy)) for (const k of kids(b, p.id)) { k.x += dx; k.y += dy; }
      p.updated = now();
      return save(b, p.id);
    }
    case "move_pins": {
      const b = board(a.board);
      for (const m of a.moves as { id: string; x: number; y: number }[]) {
        const p = b.pins.find((x) => x.id === m.id);
        if (!p) continue;
        const dx = Math.round(m.x) - p.x, dy = Math.round(m.y) - p.y;
        p.x += dx; p.y += dy; p.inbox = false;
        delete p.on;
        for (const k of p.kind === "folder" ? kids(b, p.id) : b.pins.filter((x) => x.on === p.id)) { k.x += dx; k.y += dy; }
      }
      return save(b);
    }
    case "set_parent": {
      const b = board(a.board);
      const p = b.pins.find((x) => x.id === a.id)!;
      delete p.on;
      p.parent = a.folder ?? undefined;
      for (const k of b.pins) if (k.on === p.id) k.parent = p.parent;
      p.inbox = false;
      const f = b.pins.find((x) => x.id === a.folder);
      if (f && f.folded) { p.x = f.x + 16; p.y = f.y + FOLDER_BAR + 16; }
      if (!a.folder && p.parent === undefined) { /* stays where it is */ }
      return save(b, p.id);
    }
    case "set_on": {
      const b = board(a.board);
      const p = b.pins.find((x) => x.id === a.id)!, old = b.pins.find((x) => x.id === p.on);
      delete p.on;
      if (old) { p.x = old.x + old.w + 30; p.y = old.y; }
      const h = b.pins.find((x) => x.id === a.host), root = b.pins.find((x) => x.id === h?.on) ?? h;
      if (root)
        for (const k of [p, ...b.pins.filter((x) => x.on === p.id)]) { k.on = root.id; k.parent = root.parent; k.x = root.x; k.y = root.y + 120; k.inbox = false; k.updated = now(); }
      p.updated = now();
      return save(b, p.id);
    }
    case "remove_pins": {
      const b = board(a.board);
      a.ids = [...new Set((a.ids as string[]).flatMap((id) => [...b.pins.filter((p) => p.on === id).map((p) => p.id), id]))];
      const removed: Removed = { pins: [], edges: [] };
      for (const id of a.ids as string[]) {
        const p = b.pins.find((x) => x.id === id);
        if (!p) continue;
        removed.edges.push(...b.edges.filter((e) => e.from === id || e.to === id));
        b.edges = b.edges.filter((e) => e.from !== id && e.to !== id);
        for (const k of b.pins.filter((x) => x.parent === id)) { removed.pins.push(clone(k)); k.parent = p.parent; }
        b.pins = b.pins.filter((x) => x.id !== id);
        removed.pins.push(p);
      }
      const gone = removed.pins.filter((p) => (a.ids as string[]).includes(p.id));
      if (gone.length) {
        const kids: Record<string, string> = {};
        for (const k of removed.pins) if (k.parent && (a.ids as string[]).includes(k.parent) && !(a.ids as string[]).includes(k.id)) kids[k.id] = k.parent;
        (b.trash ??= []).push({ id: `t${b.next++}`, at: now(), by: "app", pins: clone(gone), edges: clone(removed.edges), kids });
      }
      return { board: save(b).board, removed };
    }
    case "restore": {
      const b = board(a.board);
      const r = a.removed as Removed;
      for (const p of r.pins) { b.pins = b.pins.filter((x) => x.id !== p.id); b.pins.push(p); }
      for (const e of r.edges) if (!b.edges.some((x) => x.id === e.id)) b.edges.push(e);
      return save(b);
    }
    case "set_board_ai": {
      const b = board(a.board);
      if (a.share) b.ai_share = true;
      else delete b.ai_share;
      return save(b);
    }
    case "set_ai": {
      const b = board(a.board);
      for (const id of a.ids as string[]) {
        const p = b.pins.find((x) => x.id === id);
        if (!p) continue;
        if (a.rule === "open") delete p.ai;
        else p.ai = a.rule;
        p.updated = now();
      }
      return save(b);
    }
    case "get_location":
      return { current: mockLocation ?? "~/.local/share/recolo", chosen: mockLocation, system: "~/.local/share/recolo", env: false };
    case "set_location":
      mockLocation = a.dir;
      return null;
    case "gif_frames":
      return -1; // the preview's sample pictures aren't GIFs
    case "server_admin":
      return mockAdmin(a.action as string | null, a.args as Record<string, unknown>);
    case "sync_status":
      return structuredClone(mockSync);
    case "sync_connect": {
      // Browser preview: any address works with the token "pb_test".
      await new Promise((r) => setTimeout(r, 150));
      if (!String(a.server).trim()) throw "enter the server's address";
      if (a.token !== "pb_test") throw "the server doesn't accept this device's token (removed, or mistyped)";
      const server = String(a.server).includes("://") ? String(a.server).replace(/\/+$/, "") : `https://${String(a.server).replace(/\/+$/, "")}`;
      mockSync = { state: "syncing", server, device: "browser preview", message: "", last_ok: 0, last: null };
      setTimeout(() => {
        mockSync = { ...mockSync, state: "ok", last_ok: Date.now(), last: { sent: 1, received: 2, deleted_here: 0, deleted_there: 0, pictures_up: 1, pictures_down: 3, problems: [] } };
        mockEvents.dispatchEvent(new CustomEvent("sync-status", { detail: structuredClone(mockSync) }));
      }, 300);
      return structuredClone(mockSync);
    }
    case "sync_disconnect":
      mockSync = { state: "off", server: "", device: "", message: "", last_ok: 0, last: null };
      mockEvents.dispatchEvent(new CustomEvent("sync-status", { detail: structuredClone(mockSync) }));
      return structuredClone(mockSync);
    case "sync_now":
      return null;
    case "get_settings":
      return structuredClone(mockSettings);
    case "set_settings":
      mockSettings.video = structuredClone(a.settings.video);
      return null;
    case "video_info":
      return { ffmpeg: "ffmpeg version 7.1 (browser preview)", cache_dir: mockSettings.video.cache_dir || "~/.cache/io.github.luminoowo.recolo/video", default_cache_dir: "~/.cache/io.github.luminoowo.recolo/video", files: converted.size, bytes: converted.size * 4_800_000 };
    case "video_cached":
      return converted.has(`${a.board}/${a.id}`);
    case "video_convert": {
      if (!mockSettings.video.transcode) throw "Converting videos is switched off in the settings";
      for (let i = 1; i <= 5; i++) {
        await new Promise((r) => setTimeout(r, 80));
        mockEvents.dispatchEvent(new CustomEvent("video-progress", { detail: { board: a.board, id: a.id, done: i / 5 } }));
      }
      converted.add(`${a.board}/${a.id}`);
      return null;
    }
    case "video_cache_clear": {
      const n = converted.size;
      converted.clear();
      return n;
    }
    case "video_cache_open":
      return null;
    case "trash_restore": {
      const b = board(a.board);
      const t = (b.trash ?? []).find((x) => x.id === a.entry);
      if (!t) throw `'${a.entry}' isn't in the trash`;
      b.trash = b.trash!.filter((x) => x !== t);
      for (const p of t.pins) if (!b.pins.some((x) => x.id === p.id)) b.pins.push(clone(p));
      for (const [kid, folder] of Object.entries(t.kids ?? {})) {
        const k = b.pins.find((x) => x.id === kid), f = b.pins.find((x) => x.id === folder);
        if (k && f && (k.parent ?? undefined) === (f.parent ?? undefined)) k.parent = folder;
      }
      for (const e of t.edges ?? []) if (!b.edges.some((x) => x.id === e.id) && b.pins.some((x) => x.id === e.from) && b.pins.some((x) => x.id === e.to)) b.edges.push({ ...e });
      return save(b);
    }
    case "trash_purge": {
      const b = board(a.board);
      const ids = a.entries as string[] | null;
      b.trash = ids ? (b.trash ?? []).filter((t) => !ids.includes(t.id)) : [];
      return save(b);
    }
    case "set_reminder": { const b = board(a.board), p = b.pins.find((x) => x.id === a.id)!; if (a.remind) p.remind = a.remind; else delete p.remind; p.updated = now(); return save(b, p.id); }
    case "reminders": board("project-ideas"); return boards.flatMap((b) => b.pins.filter((p) => p.remind).map((p) => ({ board: b.id, board_name: b.name, pin: clone(p) })));
    case "notify": return null;
    case "search": {
      const words = String(a.query).toLowerCase().split(/\s+/).filter(Boolean);
      return boards.flatMap((b) =>
        b.pins
          .filter((p) => { const hay = [p.title, p.text, p.url, p.path, p.asset].join(" ").toLowerCase(); return words.every((w) => hay.includes(w)); })
          .map((p) => ({ board: b.id, board_name: b.name, pin: clone(p) })),
      );
    }
    case "import_file": {
      const b = board(a.board);
      const name = String(a.name || "file");
      const picture = String(a.type ?? "").startsWith("image/");
      const asset = name.replace(/(\.\w+)?$/, (x) => `-0badc0de${x || ".bin"}`);
      const p = addPin(b, { kind: picture ? "image" : "file", asset, title: picture ? undefined : name, x: a.x, y: a.y, parent: a.parent ?? undefined } as NewPin);
      return save(b, p.id);
    }
    case "take_shared":
      return [];
    case "put_back": {
      const b = board(a.board);
      const back = new Set((a.pins as Pin[]).map((p) => p.id));
      b.trash = (b.trash ?? []).filter((t) => !t.pins.some((p) => back.has(p.id)));
      const drop = new Set(a.dropPins as string[]), dropE = new Set(a.dropEdges as string[]);
      b.pins = b.pins.filter((x) => !drop.has(x.id));
      b.edges = b.edges.filter((e) => !dropE.has(e.id) && !drop.has(e.from) && !drop.has(e.to));
      for (const p of a.pins as Pin[]) { const i = b.pins.findIndex((x) => x.id === p.id); if (i >= 0) b.pins[i] = structuredClone(p); else b.pins.push(structuredClone(p)); }
      for (const e of a.edges as Edge[]) { const i = b.edges.findIndex((x) => x.id === e.id); if (i >= 0) b.edges[i] = { ...e }; else b.edges.push({ ...e }); }
      return save(b);
    }
    case "connect": {
      const b = board(a.board);
      if (a.from === a.to) throw "a pin can't connect to itself";
      const old = b.edges.find((e) => (e.from === a.from && e.to === a.to) || (e.from === a.to && e.to === a.from));
      if (!old) {
        const e: Edge = { id: `e${b.next++}`, from: a.from, to: a.to };
        if (a.label) e.label = a.label;
        if (a.arrow && a.arrow !== "none") e.arrow = a.arrow;
        b.edges.push(e);
      } else if (a.label !== null && a.label !== undefined) {
        // Same as recolo-core: a label replaces the old one, an empty one removes it.
        if (String(a.label).trim()) old.label = String(a.label).trim();
        else delete old.label;
      }
      if (old && a.arrow) {
        const w = old.from === a.from ? a.arrow : ({ to: "from", from: "to" } as any)[a.arrow] ?? a.arrow;
        if (w === "none") delete old.arrow;
        else old.arrow = w;
      }
      return save(b);
    }
    case "disconnect": { const b = board(a.board); b.edges = b.edges.filter((e) => e.id !== a.edge); return save(b); }
    case "fold": { const b = board(a.board); const p = b.pins.find((x) => x.id === a.id)!; p.folded = a.folded; return save(b, p.id); }
    case "make_folder": {
      const b = board(a.board);
      const ids = a.ids as string[];
      if (!ids.length) { const f = addPin(b, { kind: "folder", title: a.name, x: a.x, y: a.y }); return save(b, f.id); }
      const ps = b.pins.filter((p) => ids.includes(p.id));
      const x0 = Math.min(...ps.map((p) => p.x)) - 16, y0 = Math.min(...ps.map((p) => p.y)) - 16 - FOLDER_BAR;
      const x1 = Math.max(...ps.map((p) => p.x + p.w)) + 16, y1 = Math.max(...ps.map((p) => p.y + 160)) + 16;
      const f = addPin(b, { kind: "folder", title: a.name, x: x0, y: y0, w: x1 - x0, h: y1 - y0, parent: ps[0].parent });
      for (const p of ps) p.parent = f.id;
      return save(b, f.id);
    }
    case "link_preview": {
      const b = board(a.board), p = b.pins.find((x) => x.id === a.id)!;
      await new Promise((r) => setTimeout(r, Number(localStorage.getItem("mock.slow") ?? 50)));
      if (/nopreview/.test(p.url ?? "")) throw "the page has no preview";
      if (a.again || !p.title) p.title = `Page at ${new URL(p.url!).hostname}`;
      if (a.again || !p.text) p.text = "What the page says about itself, long enough to need a second line on the card.";
      p.asset = /tall/.test(p.url ?? "") ? "tall-product.png" : "link-preview.png";
      return save(b, p.id);
    }
    case "link_picture": { const b = board(a.board), p = b.pins.find((x) => x.id === a.id)!; p.asset = a.name || "picture.png"; return save(b, p.id); }
    case "import_image": { const b = board(a.board); const p = addPin(b, { kind: "image", asset: a.name || "picture.png", x: a.x, y: a.y, parent: a.parent }); return save(b, p.id); }
    case "add_paths": {
      const b = board(a.board);
      let last = "";
      (a.paths as string[]).forEach((path, i) => { last = addPin(b, { kind: path.endsWith("/") ? "dir" : "file", path, x: a.x + i * 260, y: a.y, parent: a.parent }).id; });
      return save(b, last);
    }
    case "open_pin": {
      const p = board(a.board).pins.find((x) => x.id === a.id);
      if (p?.url) window.open(p.url, "_blank", "noopener");
      return null;
    }
    case "reveal_pin": return null;
    case "pick_paths": throw "the browser preview has no file dialog";
    case "app_info": return { data_dir: "(browser preview: nothing is saved)", version: "dev", engine: "browser" };
  }
  throw `mock: unknown command ${cmd}`;
}

export const _sizes = { FOLDED_W, FOLDED_H };

/** Settings → Server in the browser preview: a made-up server. */
const mockServer = {
  admin: true, device: "Desktop", version: "0.25.1", started: 1, updates: true, boards: 6, bytes: 312 * 2 ** 20, download_bytes: 640 * 2 ** 20, max_file_mb: 4096, max_file_fixed: false,
  devices: [
    { name: "Desktop", created: Date.now() - 40 * 864e5, last_used: Date.now() - 6e4, admin: true, me: true },
    { name: "Phone", created: Date.now() - 30 * 864e5, last_used: Date.now() - 5 * 36e5, admin: false, me: false },
    { name: "Old laptop", created: Date.now() - 90 * 864e5, last_used: 0, admin: false, me: false },
  ],
  ai: [{ id: "a1b2c3", name: "Claude", device: "Desktop", created: Date.now() - 9 * 864e5, last_used: Date.now() - 2 * 36e5 }],
  downloads: { title: "v0.19.0", tag: "latest", files: 13, checked: Date.now() - 12 * 6e4, error: "", version: "0.26.0" },
};
/** For tests: the preview's server. */
export const mockServerIs = (o: object) => Object.assign(mockServer, o);
let mockGone = 0;
function mockAdmin(action: string | null, a: Record<string, unknown>): unknown {
  const s = mockServer;
  if (!s.admin) return action ? Promise.reject("not an admin") : { admin: false, device: s.device, version: s.version };
  if (action === "add-device") {
    const name = String(a.name).trim();
    if (!name) throw "give the token a name, e.g. the device it's for";
    if (s.devices.some((d) => d.name.toLowerCase() === name.toLowerCase())) throw `there is already a token called '${name}' (remove it first)`;
    s.devices.push({ name, created: Date.now(), last_used: 0, admin: false, notes_only: !!a.notes_only, me: false } as (typeof s.devices)[number]);
    return { name, token: "pb_exampleexampleexampleexampleexampleexampl" };
  }
  if (action === "remove-device") s.devices = s.devices.filter((d) => d.name !== a.name);
  if (action === "remove-ai") s.ai = s.ai.filter((d) => d.id !== a.id);
  if (action === "max-file") s.max_file_mb = Number(a.mb);
  if (mockGone > Date.now()) throw "can't reach the server";
  if (action === "update") {
    mockGone = Date.now() + 3000;
    Object.assign(s, { version: s.downloads.version, started: s.started + 1 });
  }
  if (action === "check-downloads") s.downloads.checked = Date.now();
  return structuredClone(s);
}
/** For tests: the preview's device is an admin or not. */
export const mockAdminIs = (on: boolean) => (mockServer.admin = on);
