// Full-window picture viewer: double-click a picture pin (or Enter) to look at it inside the app.
// Wheel / pinch zoom, drag to pan, double-click toggles fit / 100 %, arrow keys go through the
// board's pictures, Esc or a click on the backdrop closes it.

import { esc, h } from "./ui";
import { playerUrl, type Tube } from "./youtube";
import { isAnimated, isGifSrc } from "./gif";

export interface Picture {
  id: string;
  src: string;
  title: string;
  /** A picture stored in a board (the app reads those itself, e.g. to count a GIF's frames). */
  local?: { board: string; file: string };
}

let root: HTMLElement | null = null;
let closeFn: (() => void) | null = null;

export const viewerOpen = () => !!root;
export const closeViewer = () => closeFn?.();

/** A video in the full-window player (the browser's own controls). */
export function openPlayer(item: Picture, onExternal: (id: string) => void) {
  closeViewer();
  const canFull = !!document.fullscreenEnabled;
  const el = h("div", { id: "viewer", class: "player", role: "dialog", "aria-modal": "true", "aria-label": "Video" });
  el.innerHTML = `
    <div class="v-stage"><video controls autoplay playsinline src="${esc(item.src)}"></video>
      <div class="v-err" hidden>Can't play this format here.</div></div>
    <div class="v-bar hud">
      <span class="v-title">${esc(item.title)}</span>
      ${canFull ? `<button data-full title="Fullscreen" aria-label="Fullscreen">⛶</button>` : ""}
      <button data-ext title="Open in the default video player">Open in app</button>
      <button data-x title="Close (Esc)" aria-label="Close">✕</button>
    </div>`;
  const video = el.querySelector("video")!;
  document.body.append(el);
  root = el;
  const close = () => {
    video.pause();
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    document.removeEventListener("keydown", onKey, true);
    el.remove();
    root = null;
    closeFn = null;
  };
  closeFn = close;
  const onKey = (e: KeyboardEvent) => {
    e.stopImmediatePropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === " " && e.target !== video) {
      e.preventDefault();
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    }
  };
  document.addEventListener("keydown", onKey, true);
  video.addEventListener("error", () => {
    video.hidden = true;
    el.querySelector<HTMLElement>(".v-err")!.hidden = false;
  });
  el.querySelector("[data-full]")?.addEventListener("click", () =>
    document.fullscreenElement ? document.exitFullscreen().catch(() => {}) : el.requestFullscreen().catch(() => {}),
  );
  el.querySelector("[data-ext]")!.addEventListener("click", () => onExternal(item.id));
  el.querySelector("[data-x]")!.addEventListener("click", close);
  // A click on the dark backdrop (not the video) closes.
  el.querySelector(".v-stage")!.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) close();
  });
}

/** YouTube's player. `goOn` opens the video in the browser at a second: asked for with the button, or
 * offered when YouTube ends the video before its end. */
export function openTube(t: Tube, title: string, goOn: (second: number) => void) {
  closeViewer();
  const el = h("div", { id: "viewer", class: "tube", role: "dialog", "aria-modal": "true", "aria-label": "YouTube video" });
  el.innerHTML = `
    <div class="v-stage"><iframe src="${esc(playerUrl(t))}" title="${esc(title)}" referrerpolicy="strict-origin-when-cross-origin"
      allow="autoplay; fullscreen; encrypted-media; picture-in-picture"></iframe>
      <div class="v-err" role="status" hidden><p>YouTube stopped the video here.</p><button data-go>Continue in the browser</button></div></div>
    <div class="v-bar hud">
      <span class="v-title">${esc(title)}</span>
      <button data-go title="Open on youtube.com">Open in browser</button>
      <button data-x title="Close (Esc)" aria-label="Close">✕</button>
    </div>`;
  const frame = el.querySelector("iframe")!;
  let at = t.start, played = false;
  // The player tells how far it is, once it's asked to.
  const listen = () => frame.contentWindow?.postMessage(JSON.stringify({ event: "listening", id: 1, channel: "widget" }), "https://www.youtube-nocookie.com");
  frame.addEventListener("load", listen);
  const onMessage = (e: MessageEvent) => {
    if (e.source !== frame.contentWindow || e.origin !== "https://www.youtube-nocookie.com") return;
    let info: { playerState?: number; currentTime?: number } | undefined;
    try {
      info = JSON.parse(String(e.data))?.info;
    } catch {}
    if (!info || typeof info !== "object") return;
    if (typeof info.currentTime === "number" && info.currentTime > 0) at = Math.floor(info.currentTime);
    if (info.playerState === 1) played = true;
    // Back to "not started" (-1) after playing: cut off.
    if (typeof info.playerState === "number") el.querySelector<HTMLElement>(".v-err")!.hidden = !(played && info.playerState === -1);
  };
  addEventListener("message", onMessage);
  document.body.append(el);
  root = el;
  const close = () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    document.removeEventListener("keydown", onKey, true);
    removeEventListener("message", onMessage);
    el.remove();
    root = null;
    closeFn = null;
  };
  closeFn = close;
  const onKey = (e: KeyboardEvent) => {
    e.stopImmediatePropagation();
    if (e.key !== "Escape") return;
    e.preventDefault();
    close();
  };
  document.addEventListener("keydown", onKey, true);
  el.querySelectorAll("[data-go]").forEach((b) => b.addEventListener("click", () => {
    close();
    goOn(at);
  }));
  const x = el.querySelector<HTMLElement>("[data-x]")!;
  x.addEventListener("click", close);
  x.focus();
  el.querySelector(".v-stage")!.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) close();
  });
}

export function openViewer(pics: Picture[], start: number, onExternal: (id: string) => void, onClose?: (id: string) => void) {
  closeViewer();
  if (!pics.length) return;
  let i = Math.max(0, Math.min(start, pics.length - 1));
  // View: scale and offset of the picture relative to "fit in the window, centred".
  let z = 1, x = 0, y = 0;
  const canFull = !!document.fullscreenEnabled;

  const el = h("div", { id: "viewer", role: "dialog", "aria-modal": "true", "aria-label": "Picture" });
  el.innerHTML = `
    <div class="v-stage"><img alt="" draggable="false" /></div>
    <div class="v-bar hud">
      <button data-prev title="Previous picture (←)" aria-label="Previous picture">‹</button>
      <span class="v-title"></span>
      <button data-next title="Next picture (→)" aria-label="Next picture">›</button>
      <button data-gifv hidden title="Pause the GIF" aria-label="Pause the GIF">⏸</button>
      <button data-zoom title="Fit / 100 % (double-click)">Fit</button>
      ${canFull ? `<button data-full title="Fullscreen (F11)" aria-label="Fullscreen">⛶</button>` : ""}
      <button data-ext title="Open in the default picture app">Open in app</button>
      <button data-x title="Close (Esc)" aria-label="Close">✕</button>
    </div>`;
  const stage = el.querySelector<HTMLElement>(".v-stage")!;
  const img = el.querySelector("img")!;
  document.body.append(el);
  root = el;

  /** "Fit": as big as the window allows, small pictures scaled up too. */
  const size = () => {
    if (!img.naturalWidth) return;
    const r = stage.getBoundingClientRect(), cs = getComputedStyle(stage);
    const w = r.width - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    const hgt = r.height - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
    const k = Math.min(w / img.naturalWidth, hgt / img.naturalHeight);
    img.style.width = `${Math.round(img.naturalWidth * k)}px`;
    img.style.height = `${Math.round(img.naturalHeight * k)}px`;
    syncStill();
  };
  // A paused GIF (#9): a canvas with the current frame in the image's place, sized and moved with it.
  let still: HTMLCanvasElement | null = null;
  const gifBtn = el.querySelector<HTMLButtonElement>("[data-gifv]")!;
  const syncStill = () => {
    if (!still) return;
    still.style.width = img.style.width;
    still.style.height = img.style.height;
    still.style.transform = img.style.transform;
  };
  const setGif = (paused: boolean) => {
    still?.remove();
    still = null;
    img.style.display = "";
    if (paused && img.naturalWidth) {
      still = document.createElement("canvas");
      still.className = "v-still";
      still.width = img.naturalWidth;
      still.height = img.naturalHeight;
      still.getContext("2d")?.drawImage(img, 0, 0);
      img.before(still);
      img.style.display = "none";
      syncStill();
    }
    gifBtn.textContent = paused ? "▶" : "⏸";
    gifBtn.title = paused ? "Play the GIF" : "Pause the GIF";
    gifBtn.setAttribute("aria-label", gifBtn.title);
  };
  gifBtn.addEventListener("click", () => setGif(!still));
  addEventListener("resize", size);
  const apply = () => {
    img.style.transform = `translate(${x}px, ${y}px) scale(${z})`;
    syncStill();
    el.querySelector<HTMLElement>("[data-zoom]")!.textContent = z === 1 ? "Fit" : `${Math.round(z * fitScale() * 100)} %`;
  };
  /** How much the browser scaled the picture down (or up) to fit it in. */
  const fitScale = () => (img.naturalWidth ? img.clientWidth / img.naturalWidth : 1);
  const show = (n: number) => {
    i = (n + pics.length) % pics.length;
    z = 1;
    x = y = 0;
    setGif(false);
    gifBtn.hidden = true;
    img.src = pics[i].src;
    img.alt = pics[i].title;
    const shown = i;
    if (isGifSrc(pics[i].src)) isAnimated(pics[i].src, pics[i].local).then((moving) => shown === i && root === el && (gifBtn.hidden = !moving));
    el.querySelector(".v-title")!.innerHTML = `${esc(pics[i].title)} <small>${i + 1} / ${pics.length}</small>`;
    el.querySelectorAll<HTMLElement>("[data-prev], [data-next]").forEach((b) => (b.hidden = pics.length < 2));
    apply();
  };
  const zoomAt = (cx: number, cy: number, nz: number) => {
    nz = Math.min(12, Math.max(1, nz));
    const r = stage.getBoundingClientRect();
    const ox = cx - r.left - r.width / 2, oy = cy - r.top - r.height / 2;
    x = ox - ((ox - x) * nz) / z;
    y = oy - ((oy - y) * nz) / z;
    z = nz;
    if (z === 1) x = y = 0;
    apply();
  };
  const toggleZoom = (cx = innerWidth / 2, cy = innerHeight / 2) => zoomAt(cx, cy, z === 1 ? Math.max(1.0001, 1 / fitScale()) : 1);

  const close = () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    document.removeEventListener("keydown", onKey, true);
    removeEventListener("resize", size);
    el.remove();
    root = null;
    closeFn = null;
    onClose?.(pics[i].id);
  };
  closeFn = close;

  // Keys go to the viewer only while it's open.
  const onKey = (e: KeyboardEvent) => {
    e.stopImmediatePropagation();
    const k = e.key;
    if (k === "Escape") close();
    else if (k === "ArrowLeft" || k === "PageUp") show(i - 1);
    else if (k === "ArrowRight" || k === "PageDown" || k === " ") show(i + 1);
    else if (k === "Home") show(0);
    else if (k === "End") show(pics.length - 1);
    else if (k === "+" || k === "=") zoomAt(innerWidth / 2, innerHeight / 2, z * 1.25);
    else if (k === "-") zoomAt(innerWidth / 2, innerHeight / 2, z / 1.25);
    else if (k === "0" || k === "Enter") toggleZoom();
    else if (k === "F11" && canFull) fullscreen();
    else return;
    e.preventDefault();
  };
  document.addEventListener("keydown", onKey, true);

  const fullscreen = () => {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else el.requestFullscreen().catch(() => {});
  };

  el.querySelector("[data-prev]")!.addEventListener("click", () => show(i - 1));
  el.querySelector("[data-next]")!.addEventListener("click", () => show(i + 1));
  el.querySelector("[data-zoom]")!.addEventListener("click", () => toggleZoom());
  el.querySelector("[data-full]")?.addEventListener("click", fullscreen);
  el.querySelector("[data-ext]")!.addEventListener("click", () => onExternal(pics[i].id));
  el.querySelector("[data-x]")!.addEventListener("click", close);

  // Wheel zoom; drag to pan; pinch on touch screens; a click on the backdrop closes.
  stage.addEventListener("wheel", (e) => {
    e.preventDefault();
    const d = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
    zoomAt(e.clientX, e.clientY, z * Math.exp(-d * 0.002));
  }, { passive: false });
  const pts = new Map<number, { x: number; y: number }>();
  let pan: { sx: number; sy: number; x: number; y: number; moved: boolean } | null = null;
  let pinch: { d: number; z: number } | null = null;
  stage.addEventListener("pointerdown", (e) => {
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    try {
      stage.setPointerCapture(e.pointerId);
    } catch {}
    if (pts.size === 2) {
      const [a, b] = [...pts.values()];
      pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), z };
      pan = null;
    } else pan = { sx: e.clientX, sy: e.clientY, x, y, moved: false };
  });
  stage.addEventListener("pointermove", (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinch && pts.size >= 2) {
      const [a, b] = [...pts.values()];
      zoomAt((a.x + b.x) / 2, (a.y + b.y) / 2, (pinch.z * Math.hypot(a.x - b.x, a.y - b.y)) / pinch.d);
    } else if (pan) {
      if (Math.hypot(e.clientX - pan.sx, e.clientY - pan.sy) > 4) pan.moved = true;
      if (z > 1) {
        x = pan.x + e.clientX - pan.sx;
        y = pan.y + e.clientY - pan.sy;
        apply();
      }
    }
  });
  let lastTap = 0;
  const up = (e: PointerEvent) => {
    pts.delete(e.pointerId);
    if (pts.size < 2) pinch = null;
    const p = pan;
    pan = null;
    if (!p || p.moved || e.type === "pointercancel") return;
    const now = Date.now();
    if (now - lastTap < 350) {
      lastTap = 0;
      toggleZoom(e.clientX, e.clientY);
    } else {
      lastTap = now;
      // A single click beside the picture closes the viewer (once it's clearly not a double-click).
      const onImg = e.target === img || (!!still && e.target === still);
      if (!onImg) setTimeout(() => lastTap === now && root === el && close(), 360);
    }
  };
  stage.addEventListener("pointerup", up);
  stage.addEventListener("pointercancel", up);

  img.addEventListener("load", () => {
    size();
    apply();
  });
  show(i);
}
