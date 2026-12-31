// The cork texture: one seamless tile, painted once per theme with a fixed seed (so it looks
// the same every start) and repeated over the board. Real cork is a random mix of small
// irregular granules in several browns with darker gaps; dot gradients in CSS always end up
// looking like a grid, so this paints granules instead.

/** Tile size in CSS pixels at 100 % zoom. */
export const CORK_TILE = 512;

interface Palette {
  base: string;
  mottle: [string, string];
  granules: [string, number][]; // colour, weight
  pore: string;
  speck: string;
}

const LIGHT: Palette = {
  base: "#b88450",
  mottle: ["rgba(235, 190, 130, 0.10)", "rgba(90, 50, 20, 0.09)"],
  granules: [
    ["#d8ab72", 3], ["#cc9a60", 4], ["#bd8a52", 4], ["#ab7542", 4],
    ["#9c6638", 3], ["#8d5a31", 2], ["#c4905a", 3], ["#e2bb86", 1], ["#7a4a26", 1],
  ],
  pore: "rgba(60, 32, 12, 0.55)",
  speck: "rgba(250, 222, 175, 0.55)",
};

const DARK: Palette = {
  base: "#33251a",
  mottle: ["rgba(120, 85, 55, 0.08)", "rgba(0, 0, 0, 0.14)"],
  granules: [
    ["#4a3624", 4], ["#3f2e1f", 4], ["#372819", 4], ["#2c1f14", 3],
    ["#55402b", 2], ["#241910", 2], ["#5f4830", 1], ["#432f1d", 3],
  ],
  pore: "rgba(0, 0, 0, 0.55)",
  speck: "rgba(140, 105, 70, 0.35)",
};

function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

function paint(p: Palette): HTMLCanvasElement {
  const scale = 2; // sharp enough when zoomed in
  const S = CORK_TILE;
  const c = document.createElement("canvas");
  c.width = c.height = S * scale;
  const g = c.getContext("2d")!;
  g.scale(scale, scale);
  const r = rng(20261204);
  const total = p.granules.reduce((a, [, w]) => a + w, 0);
  const pick = () => {
    let x = r() * total;
    for (const [col, w] of p.granules) if ((x -= w) < 0) return col;
    return p.granules[0][0];
  };
  // Draws f at (x, y) and again across the edges it touches, so the tile repeats seamlessly.
  const wrapped = (x: number, y: number, rad: number, f: (x: number, y: number) => void) => {
    for (const dx of [0, -S, S]) {
      if (dx && (x + dx < -rad || x + dx > S + rad)) continue;
      for (const dy of [0, -S, S]) {
        if (dy && (y + dy < -rad || y + dy > S + rad)) continue;
        f(x + dx, y + dy);
      }
    }
  };

  g.fillStyle = p.base;
  g.fillRect(0, 0, S, S);

  // Broad, soft patches: cork is never one even colour.
  for (let i = 0; i < 70; i++) {
    const x = r() * S, y = r() * S, rad = 30 + r() * 110;
    const col = p.mottle[i % 2];
    wrapped(x, y, rad, (px, py) => {
      const gr = g.createRadialGradient(px, py, 0, px, py, rad);
      gr.addColorStop(0, col);
      gr.addColorStop(1, "rgba(0,0,0,0)");
      g.fillStyle = gr;
      g.fillRect(px - rad, py - rad, rad * 2, rad * 2);
    });
  }

  // Granules: small irregular lumps, packed edge to edge. A first pass of tiny ones covers the
  // base so no smooth background shows between them, then the bigger ones on top.
  const lump = (rad: number, alpha: number) => {
    const x = r() * S, y = r() * S;
    const n = 5 + Math.floor(r() * 3), rot = r() * Math.PI * 2;
    const pts: [number, number][] = [];
    for (let k = 0; k < n; k++) {
      const a = rot + (k / n) * Math.PI * 2, d = rad * (0.6 + r() * 0.5);
      pts.push([Math.cos(a) * d, Math.sin(a) * d * (0.7 + r() * 0.3)]);
    }
    g.fillStyle = pick();
    g.globalAlpha = alpha;
    wrapped(x, y, rad + 1, (px, py) => {
      g.beginPath();
      pts.forEach(([dx, dy], k) => (k ? g.lineTo(px + dx, py + dy) : g.moveTo(px + dx, py + dy)));
      g.closePath();
      g.fill();
    });
  };
  for (let i = 0; i < 22000; i++) lump(0.6 + r() * 1.1, 0.45 + r() * 0.35);
  for (let i = 0; i < 20000; i++) lump(0.8 + Math.pow(r(), 1.8) * 3.0, 0.7 + r() * 0.3);
  g.globalAlpha = 1;

  // Gaps between the granules, and a few bright flecks catching the light.
  for (const [count, col, min, max] of [[3200, p.pore, 0.35, 1.1], [1400, p.speck, 0.3, 0.8]] as const) {
    g.fillStyle = col;
    for (let i = 0; i < count; i++) {
      const x = r() * S, y = r() * S, rad = min + r() * (max - min);
      wrapped(x, y, rad, (px, py) => {
        g.beginPath();
        g.ellipse(px, py, rad, rad * (0.5 + r() * 0.5), r() * Math.PI, 0, Math.PI * 2);
        g.fill();
      });
    }
  }
  return c;
}

const cache: Partial<Record<"light" | "dark", string>> = {};
const tiles: Partial<Record<"light" | "dark", HTMLCanvasElement>> = {};
const themeNow = () => (document.documentElement.dataset.theme === "dark" ? "dark" : "light");
const tile = (theme: "light" | "dark") => (tiles[theme] ??= paint(theme === "dark" ? DARK : LIGHT));

// ---------- the board's cork ----------
// One picture (a canvas), a good deal bigger than the screen, which the graphics chip moves and scales
// with the board. It's painted again when it doesn't cover the screen any more, when the zoom is far
// from the one it was painted at, and (`sharp`) once zooming stops. As a CSS background Chromium drew
// it again, in hundreds of tiles, for every step of a zoom: phones couldn't keep up.
let canvas: HTMLCanvasElement | null = null;
/** What's in the canvas: its top left corner on the board, its size in CSS pixels, the zoom it was painted at. */
let have = { x: 0, y: 0, w: 0, h: 0, z: 0 };
let view = { x: 0, y: 0, z: 1, w: 0, h: 0 };

function paintBoard() {
  const { x, y, z, w: vw, h: vh } = view;
  if (!canvas || !vw || !vh) return;
  // Sharper than twice the CSS pixels can't be seen in a texture; never more than 9 million pixels (36 MB).
  const dpr = Math.min(window.devicePixelRatio || 1, 2, Math.sqrt(9e6 / (vw * vh * 1.32)));
  const room = Math.min(1.6, Math.max(1.15, Math.sqrt(9e6 / (vw * vh)) / dpr));
  const w = Math.ceil(vw * room), h = Math.ceil(vh * room);
  // Whole pixels away from the screen's corner, so nothing is smeared.
  have = { x: (-x - Math.round((w - vw) / 2)) / z, y: (-y - Math.round((h - vh) / 2)) / z, w, h, z };
  const pw = Math.round(w * dpr), ph = Math.round(h * dpr);
  if (canvas.width !== pw || canvas.height !== ph) {
    canvas.width = pw;
    canvas.height = ph;
    canvas.style.width = `${w}px`;
    canvas.style.height = `${h}px`;
  }
  const g = canvas.getContext("2d", { alpha: false })!;
  const t = tile(themeNow());
  const k = (z * CORK_TILE) / t.width;
  g.setTransform((k * pw) / w, 0, 0, (k * ph) / h, (-have.x * z * pw) / w, (-have.y * z * ph) / h);
  g.imageSmoothingQuality = "medium"; // (smooth when it's much smaller)
  g.fillStyle = g.createPattern(t, "repeat")!;
  g.fillRect((have.x * z) / k, (have.y * z) / k, w / k, h / k);
  place();
}

function place() {
  if (!canvas || !have.z) return;
  const { x, y, z } = view;
  canvas.style.transform = `translate3d(${x + have.x * z}px, ${y + have.y * z}px, 0) scale(${z / have.z})`;
}

/** Moves the cork along with the board: the view's corner and zoom, and the size of the board on the screen. */
export function moveCork(x: number, y: number, z: number, w: number, h: number, sharp = false): void {
  if (!canvas) {
    canvas = document.getElementById("cork") as HTMLCanvasElement;
    // Its picture is gone when the system takes the graphics memory back (the app in the background).
    canvas.addEventListener("contextrestored", paintBoard);
  }
  view = { x, y, z, w, h };
  const s = z / have.z, left = x + have.x * z, top = y + have.y * z;
  const covers = have.z > 0 && left <= 0 && top <= 0 && left + have.w * s >= w && top + have.h * s >= h;
  if (!covers || s > 2 || (sharp && s !== 1)) paintBoard();
  place();
}

/** Sets `--cork-tex` on <html> to the tile for the current theme (painted on first use). */
export function applyCork(): void {
  const theme = themeNow();
  paintBoard();
  const set = (url: string) => {
    if (themeNow() === theme)
      document.documentElement.style.setProperty("--cork-tex", `url("${url}")`);
  };
  const made = cache[theme];
  if (made) return set(made);
  tile(theme).toBlob((b) => {
    if (!b) return;
    cache[theme] = URL.createObjectURL(b);
    set(cache[theme]!);
  });
}
