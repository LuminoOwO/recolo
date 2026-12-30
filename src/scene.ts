// The board in 3D (key 3): a framed corkboard on a wall that can be turned, moved and zoomed, with the
// papers standing off the cork and the strings running from pushpin to pushpin. Only for looking: it's
// made of copies of the cards, each placed in space with CSS; a click on one leads back to it on the board.
// Everything is drawn in a fixed order from the wall to the strings, not sorted by the browser
// (preserve-3d): Chromium cuts the many tilted sheets into pieces there and mixes some of them up.
// The order holds because the frame is too low to hide a card (MARGIN) from any allowed side.

import { h } from "./ui";

export interface Card {
  id: string;
  el: HTMLElement;
  x: number;
  y: number;
  w: number;
  h: number;
  /** How many folders it's in. */
  depth: number;
  kind: string;
}
interface Input {
  name: string;
  cards: Card[];
  /** The strings and their labels as drawn on the board. */
  strings: SVGSVGElement;
  tags: SVGSVGElement;
  /** Key presses while it's open; true: it was the key that closes it. */
  isKey(e: KeyboardEvent): boolean;
  open(id: string): void;
}

const MARGIN = 90, FRAME = 34, DEEP = 30, HEAD = 24;
/** More cards than this stay flat on the cork: each raised one is a layer of its own for the graphics chip. */
const MANY = 150;
const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
const px = (n: number) => `${Math.round(n * 10) / 10}px`;

/** A plain copy of a card: nothing in it plays, loads or can be typed into. */
function copy(el: HTMLElement): HTMLElement {
  const c = el.cloneNode(true) as HTMLElement;
  c.classList.remove("selected", "dragging", "connect-from", "drop-target");
  // What's drawn doesn't come along with a clone.
  const from = el.querySelectorAll<HTMLVideoElement | HTMLCanvasElement>("video, canvas");
  c.querySelectorAll<HTMLElement>("video, canvas").forEach((x, i) => {
    const src = from[i], pic = document.createElement("canvas");
    const [w, hh] = src instanceof HTMLVideoElement ? [src.videoWidth, src.videoHeight] : [src.width, src.height];
    pic.className = x.className;
    pic.width = Math.min(w, 640) || 1;
    pic.height = Math.round((pic.width * hh) / (w || 1)) || 1;
    try {
      pic.getContext("2d")!.drawImage(src, 0, 0, pic.width, pic.height);
    } catch {} // (nothing loaded yet)
    if (src instanceof HTMLVideoElement) pic.style.cssText = "display:block;width:100%;height:100%;object-fit:contain";
    x.replaceWith(pic);
  });
  c.querySelectorAll<HTMLElement>("button, input, textarea, a, select").forEach((x) => (x.tabIndex = -1));
  return c;
}

/** Puts something on the board: at x, y (from the board's middle) and z above the cork. */
function put(el: HTMLElement | SVGElement, x: number, y: number, z: number, more = "") {
  el.style.left = el.style.top = "0";
  el.style.transform = `var(--cam) translate3d(${px(x)}, ${px(y)}, ${px(z)}) ${more}`;
  return el;
}

let shut: (() => void) | null = null;
export const inScene = () => !!shut;

export function openScene(it: Input) {
  if (shut) return shut();
  const { cards } = it;
  // The part of the endless cork that's used; at least a small board.
  let x0 = Math.min(...cards.map((c) => c.x)), y0 = Math.min(...cards.map((c) => c.y));
  let x1 = Math.max(...cards.map((c) => c.x + c.w)), y1 = Math.max(...cards.map((c) => c.y + c.h));
  if (!cards.length) [x0, y0, x1, y1] = [0, 0, 900, 560];
  const grow = (a: number, b: number, least: number): [number, number] => {
    const add = Math.max(MARGIN, (least - (b - a)) / 2);
    return [a - add, b + add];
  };
  [x0, x1] = grow(x0, x1, 700);
  [y0, y1] = grow(y0, y1, 460);
  const W = x1 - x0, H = y1 - y0, flat = cards.length > MANY;

  const root = h("div", { id: "scene", class: flat ? "flat" : "", role: "dialog", "aria-label": `${it.name} in 3D`, tabindex: "-1" });
  const board = h("div", { class: "s3-board" }), X = -W / 2, Y = -H / 2;
  const add = (cls: string, x: number, y: number, z: number, w: number, hh: number, more = "") => {
    const el = h("div", { class: cls });
    el.style.width = px(w);
    el.style.height = px(hh);
    board.append(put(el, x, y, z, more));
    return el;
  };
  add("s3-wall", -4500, -3500, -14, 9000, 7000);
  add("s3-behind", X - 20, Y - 14, -13, W + 60, H + 74);
  // The frame: outer sides, the cork, inner sides, then the fronts over their edges.
  const [ox, oy, ow, oh] = [X - FRAME, Y - FRAME, W + 2 * FRAME, H + 2 * FRAME], D = DEEP + 14;
  add("s3-side lit", ox, oy, -14, ow, D, "rotateX(90deg)");
  add("s3-side dim", ox + ow, oy + oh, -14, ow, D, "rotateZ(180deg) rotateX(90deg)");
  add("s3-side lit", ox, oy + oh, -14, oh, D, "rotateZ(-90deg) rotateX(90deg)");
  add("s3-side dim", ox + ow, oy, -14, oh, D, "rotateZ(90deg) rotateX(90deg)");
  add("s3-cork", X, Y, 0, W, H).style.backgroundPosition = `${px(-x0)} ${px(-y0)}`;
  add("s3-side dim", X + W, Y, 0, W, DEEP, "rotateZ(180deg) rotateX(90deg)");
  add("s3-side lit", X, Y + H, 0, W, DEEP, "rotateX(90deg)");
  add("s3-side dim", X, Y, 0, H, DEEP, "rotateZ(90deg) rotateX(90deg)");
  add("s3-side lit", X + W, Y + H, 0, H, DEEP, "rotateZ(-90deg) rotateX(90deg)");
  add("s3-front", ox, oy, DEEP, ow, FRAME);
  add("s3-front", ox, Y + H, DEEP, ow, FRAME);
  add("s3-front up", ox, Y, DEEP, FRAME, H);
  add("s3-front up", X + W, Y, DEEP, FRAME, H);

  // Strings: one sheet at the height of the pushpins' heads, their shadow on the cork.
  const sheet = (cls: string, parts: Element[], z: number, dx = 0, dy = 0) => {
    const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    s.setAttribute("class", cls);
    s.setAttribute("viewBox", `${x0} ${y0} ${W} ${H}`);
    s.setAttribute("aria-hidden", "true");
    s.style.width = px(W);
    s.style.height = px(H);
    for (const p of parts) {
      const c = p.cloneNode(true) as Element;
      c.removeAttribute("mask");
      s.append(c);
    }
    board.append(put(s, X + dx, Y + dy, z));
  };
  const lines = [...it.strings.querySelectorAll(".string, .head:not(.shadow)")];
  const heads = [...it.tags.querySelectorAll(".head")];
  if (lines.length) sheet("s3-strings s3-shade", lines, 2, 9, 15);

  for (const c of cards) {
    const el = copy(c.el), z = 3 + 10 * c.depth, tilt = `rotate(${c.el.style.getPropertyValue("--tilt") || "0deg"})`;
    const x = c.x - x0 + X, y = c.y - y0 + Y;
    // Hung by the pushpin at the top, papers stand off a little at the bottom.
    const lift = flat || c.kind === "folder" ? 0 : Math.min(c.kind === "note" || c.kind === "image" ? 14 : 5, c.h * 0.08);
    const lean = (Math.asin(lift / Math.max(c.h, 1)) * 180) / Math.PI;
    if (!flat) add("s3-shadow", x + 9, y + 9, z - 2, c.w - 8, c.h - 8 + lift / 2, tilt);
    const half = px(c.w / 2);
    put(el, x, y, z, `translateX(${half}) ${tilt} rotateX(${lean.toFixed(2)}deg) translateX(-${half})`);
    board.append(el);
    const head = el.querySelector<HTMLElement>(":scope > .pushpin");
    if (flat || !head) continue;
    // The needle is a thin strip that always shows its broad side, the head a disc that always faces the viewer.
    const top = Math.max(z + 5, HEAD);
    add("s3-needle", x + c.w / 2, y + 7, z, top - z, 2.4, "rotateZ(var(--phi)) rotateY(-90deg)");
    put(head, x + c.w / 2, y + 7, top, "rotateY(calc(-1 * var(--ry))) rotateX(calc(-1 * var(--rx))) translate(-50%, -50%)");
    board.append(head);
  }
  if (lines.length) sheet("s3-strings", lines, HEAD + 1);
  const labels = [...it.tags.querySelectorAll(".tag")];
  if (labels.length || heads.length) sheet("s3-strings s3-tags", [...heads, ...labels], HEAD + 3);

  const hud = h("div", { class: "s3-hud hud" });
  const touch = matchMedia("(pointer: coarse)").matches;
  hud.innerHTML = `<span>${touch ? "Drag to turn, pinch to zoom, tap a pin" : "Drag to turn, Shift+drag to move, wheel to zoom, click a pin to go to it"}</span>
    <button data-front title="Look at it from the front (0)">Straight</button><button data-x title="Back to the board (Esc)">Back</button>`;
  root.append(board, hud);

  // ---------- the camera ----------
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const v = { rx: 0, ry: 0, x: 0, y: 0, s: 1 };
  const fit = () => Math.min(innerWidth / (W + 2 * FRAME + 60), (innerHeight - 60) / (H + 2 * FRAME + 60), 1.6);
  const draw = () => {
    const { rx, ry, x, y, s } = v, rad = Math.PI / 180;
    root.style.setProperty("--rx", `${rx}deg`);
    root.style.setProperty("--ry", `${ry}deg`);
    // Which way the viewer is, seen from the board.
    root.style.setProperty("--phi", `${(Math.atan2(Math.sin(rx * rad), -Math.sin(ry * rad) * Math.cos(rx * rad)) / rad).toFixed(1)}deg`);
    root.style.setProperty("--cam", `translate3d(${px(x)}, ${px(y)}, 0) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) scale3d(${s}, ${s}, ${s})`);
  };
  let frame = 0;
  const stop = () => cancelAnimationFrame(frame);
  /** Swings to another view. */
  const look = (to: Partial<typeof v>, done?: () => void) => {
    stop();
    const from = { ...v }, start = performance.now(), keys = Object.keys(to) as (keyof typeof v)[];
    const step = (now: number) => {
      const t = calm ? 1 : clamp((now - start) / 700, 0, 1), k = 1 - (1 - t) ** 3;
      keys.forEach((n) => (v[n] = from[n] + (to[n]! - from[n]) * k));
      draw();
      if (t < 1) frame = requestAnimationFrame(step);
      else done?.();
    };
    step(start);
  };
  const zoom = (f: number, cx = innerWidth / 2, cy = innerHeight / 2) => {
    const s = clamp(v.s * f, fit() * 0.4, Math.max(3, fit() * 4)), k = s / v.s;
    // What's under the pointer stays there (as good as it gets on a tilted board).
    const mx = cx - innerWidth / 2, my = cy - innerHeight / 2;
    Object.assign(v, { s, x: mx - (mx - v.x) * k, y: my - (my - v.y) * k });
    draw();
  };
  const turn = (dx: number, dy: number) => {
    v.ry = clamp(v.ry + dx * 0.25, -68, 68);
    v.rx = clamp(v.rx - dy * 0.25, -60, 60);
    draw();
  };
  const close = () => {
    stop();
    removeEventListener("keydown", key, true);
    removeEventListener("resize", resize);
    root.remove();
    shut = null;
  };
  const resize = () => ((v.s = fit()), draw());
  const fingers = new Map<number, { x: number; y: number }>();
  let moved = 0;
  root.addEventListener("pointerdown", (e) => {
    if ((e.target as Element).closest(".s3-hud")) return;
    e.preventDefault();
    root.focus();
    stop();
    if (!fingers.size) moved = 0;
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    try {
      root.setPointerCapture(e.pointerId);
    } catch {}
  });
  root.addEventListener("pointermove", (e) => {
    const f = fingers.get(e.pointerId);
    if (!f) return;
    const dx = e.clientX - f.x, dy = e.clientY - f.y;
    moved += Math.abs(dx) + Math.abs(dy);
    if (fingers.size === 1) {
      if (moved > 5) {
        if (e.shiftKey || e.buttons & 6) Object.assign(v, { x: v.x + dx, y: v.y + dy }), draw();
        else turn(dx, dy);
      }
    } else {
      const other = [...fingers].find(([id]) => id !== e.pointerId)![1];
      const was = Math.hypot(f.x - other.x, f.y - other.y), is = Math.hypot(e.clientX - other.x, e.clientY - other.y);
      v.x += dx / 2;
      v.y += dy / 2;
      zoom(was > 10 ? is / was : 1, (e.clientX + other.x) / 2, (e.clientY + other.y) / 2);
    }
    fingers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  });
  const up = (e: PointerEvent) => {
    if (!fingers.delete(e.pointerId) || fingers.size || moved > 5 || e.type === "pointercancel" || e.button) return;
    // (Captured pointers report the scene itself.)
    const id = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>(".pin")?.dataset.id;
    if (!id) return;
    look({ rx: 0, ry: 0 }, () => (close(), it.open(id)));
  };
  root.addEventListener("pointerup", up);
  root.addEventListener("pointercancel", up);
  root.addEventListener("contextmenu", (e) => e.preventDefault());
  root.addEventListener("wheel", (e) => {
    e.preventDefault();
    stop();
    zoom(Math.exp(-clamp(e.deltaY * (e.deltaMode ? 30 : 1), -240, 240) * 0.0015), e.clientX, e.clientY);
  }, { passive: false });
  hud.querySelector("[data-front]")!.addEventListener("click", () => look({ rx: 0, ry: 0, x: 0, y: 0, s: fit() }));
  hud.querySelector("[data-x]")!.addEventListener("click", close);
  // The board's own shortcuts rest meanwhile.
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape" || it.isKey(e)) close();
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") stop(), turn(e.key === "ArrowLeft" ? -20 : 20, 0);
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") stop(), turn(0, e.key === "ArrowUp" ? -20 : 20);
    else if (e.key === "+" || e.key === "=" || e.key === "-") stop(), zoom(e.key === "-" ? 1 / 1.15 : 1.15);
    else if (e.key === "0" || e.key === "Home") look({ rx: 0, ry: 0, x: 0, y: 0, s: fit() });
    else if (e.key === "Tab") {
      // Only the two buttons can be reached; the board behind can't.
      const [a, b] = hud.querySelectorAll("button");
      (document.activeElement === a ? b : a).focus();
    } else {
      e.stopImmediatePropagation(); // Tab, Enter and Space still work the two buttons
      if (e.ctrlKey || e.metaKey) e.preventDefault();
      return;
    }
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  addEventListener("keydown", key, true);
  addEventListener("resize", resize);
  shut = close;
  document.body.append(root);
  v.s = fit();
  draw();
  root.focus();
  // It starts straight on and swings to the side.
  look({ rx: 14, ry: -26 });
}
