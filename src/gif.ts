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

const animated = new Map<string, Promise<boolean>>();
/** Whether a GIF has more than one frame. Where the engine can't tell (no ImageDecoder, or the file
 * can't be read), assume yes: a pause button on a still GIF does no harm. */
export function isAnimated(src: string): Promise<boolean> {
  let p = animated.get(src);
  if (!p) {
    p = (async () => {
      const Decoder = (window as unknown as { ImageDecoder?: new (init: { data: ArrayBuffer; type: string }) => { tracks: { ready: Promise<void>; selectedTrack: { frameCount: number } | null }; close(): void } }).ImageDecoder;
      if (!Decoder) return true;
      try {
        const data = await (await fetch(src)).arrayBuffer();
        const d = new Decoder({ data, type: "image/gif" });
        await d.tracks.ready;
        const frames = d.tracks.selectedTrack?.frameCount ?? 2;
        d.close();
        return frames > 1;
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
