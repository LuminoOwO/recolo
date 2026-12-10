import { api, inTauri, onServer } from "./api";

// Pausing animated GIFs (#9). Browsers can't pause an <img> GIF, so a paused GIF shows a canvas
// with the frame it was on, in place of the image; playing again shows the image (still looping).
// GIFs autoplay and loop as before; which ones the user paused is remembered per board + pin.

const KEY = "pb.gifPaused";

/** A GIF, by the end of its address (asset names keep their real extension). */
export const isGifSrc = (src: string) => /\.gif(\?|#|$)/i.test(src);

function load(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(KEY) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

export function isPaused(board: string, id: string): boolean {
  return load().has(`${board}/${id}`);
}

export function setPaused(board: string, id: string, paused: boolean) {
  const s = load();
  if (paused) s.add(`${board}/${id}`);
  else s.delete(`${board}/${id}`);
  try {
    localStorage.setItem(KEY, JSON.stringify([...s]));
  } catch {}
}

/** How many frames a GIF file holds (its image blocks), read from the bytes. -1: not a GIF we can read. */
export function gifFrames(b: Uint8Array): number {
  if (b.length < 13 || String.fromCharCode(b[0], b[1], b[2]) !== "GIF") return -1;
  let i = 13;
  if (b[10] & 0x80) i += 3 * 2 ** ((b[10] & 7) + 1); // global colour table
  const skipBlocks = () => {
    while (i < b.length && b[i] !== 0) i += b[i] + 1;
    i++;
  };
  let frames = 0;
  while (i < b.length) {
    const t = b[i++];
    if (t === 0x3b) break; // trailer
    if (t === 0x21) {
      i++; // extension label, then its sub-blocks
      skipBlocks();
    } else if (t === 0x2c) {
      frames++;
      const packed = b[i + 8];
      i += 9;
      if (packed & 0x80) i += 3 * 2 ** ((packed & 7) + 1); // local colour table
      i++; // LZW minimum code size
      skipBlocks();
    } else return frames || -1;
    if (frames > 1) return frames; // enough to know
  }
  return frames;
}

const animated = new Map<string, Promise<boolean>>();
/** Whether a GIF has more than one frame. A picture stored in a board (`local`) is read by the app
 * (the page can't fetch pinasset:// files); others are fetched. If the file can't be read, assume
 * yes: a pause button on a still GIF does no harm. */
export function isAnimated(src: string, local?: { board: string; file: string }): Promise<boolean> {
  let p = animated.get(src);
  if (!p) {
    p = (async () => {
      try {
        if (local && inTauri && !onServer) {
          const n = await api.gifFrames(local.board, local.file);
          return n < 0 || n > 1;
        }
        const n = gifFrames(new Uint8Array(await (await fetch(src)).arrayBuffer()));
        return n < 0 || n > 1;
      } catch {
        return true;
      }
    })();
    animated.set(src, p);
  }
  return p;
}

/** Shows the image's current frame as a still picture (a canvas in its place). */
export function freeze(img: HTMLImageElement) {
  if (!img.naturalWidth || img.previousElementSibling?.classList.contains("gif-still")) return;
  const c = document.createElement("canvas");
  c.className = "gif-still";
  c.width = img.naturalWidth;
  c.height = img.naturalHeight;
  c.getContext("2d")?.drawImage(img, 0, 0);
  img.before(c);
  img.classList.add("gif-hidden");
}

/** Back to the moving image. */
export function unfreeze(img: HTMLImageElement) {
  const c = img.previousElementSibling;
  if (c?.classList.contains("gif-still")) c.remove();
  img.classList.remove("gif-hidden");
}
