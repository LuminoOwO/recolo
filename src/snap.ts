// Smart guides: while dragging, pins line up with the cards around them (edges and centres) or
// settle a small, even gap next to them. Pure geometry; main.ts draws the guide lines.

export type Box = { x: number; y: number; w: number; h: number };
/** A guide line to show (board coordinates). */
export type Guide = { x1: number; y1: number; x2: number; y2: number; gap?: boolean };

/** The gap left between cards that snap side by side. */
export const SNAP_GAP = 20;
/** How near (screen pixels) a line has to come before it snaps. */
export const SNAP_PX = 8;
/** Cards further away than this (board units) don't take part. */
const NEAR = 400;

type Hit = { off: number; guide: Guide };

/** Moving `b` (already at its unsnapped spot) against the `others`: how much further to shift it on
 * each axis (null: no snap there) and the lines that show why. `tol` is in board units. */
export function smartSnap(b: Box, others: Box[], tol: number): { dx: number | null; dy: number | null; guides: Guide[] } {
  let bx: Hit | null = null, by: Hit | null = null;
  const better = (cur: Hit | null, off: number, guide: Guide) => (Math.abs(off) <= tol && (!cur || Math.abs(off) < Math.abs(cur.off)) ? { off, guide } : cur);
  for (const c of others) {
    // Only cards close by.
    if (c.x > b.x + b.w + NEAR || c.x + c.w < b.x - NEAR || c.y > b.y + b.h + NEAR || c.y + c.h < b.y - NEAR) continue;
    const top = Math.min(b.y, c.y), bottom = Math.max(b.y + b.h, c.y + c.h);
    const left = Math.min(b.x, c.x), right = Math.max(b.x + b.w, c.x + c.w);
    // Left / centre / right lines in line with the card's.
    for (const [mine, theirs] of [
      [b.x, c.x], [b.x + b.w, c.x + c.w], [b.x + b.w / 2, c.x + c.w / 2], [b.x, c.x + c.w], [b.x + b.w, c.x],
    ]) {
      const off = theirs - mine;
      bx = better(bx, off, { x1: theirs, y1: top, x2: theirs, y2: bottom });
    }
    for (const [mine, theirs] of [
      [b.y, c.y], [b.y + b.h, c.y + c.h], [b.y + b.h / 2, c.y + c.h / 2], [b.y, c.y + c.h], [b.y + b.h, c.y],
    ]) {
      const off = theirs - mine;
      by = better(by, off, { x1: left, y1: theirs, x2: right, y2: theirs });
    }
    // Side by side (overlapping rows): an even gap to the left or right.
    if (b.y < c.y + c.h && c.y < b.y + b.h) {
      const mid = (Math.max(b.y, c.y) + Math.min(b.y + b.h, c.y + c.h)) / 2;
      const r = c.x + c.w + SNAP_GAP - b.x; // b to the right of c
      bx = better(bx, r, { x1: c.x + c.w, y1: mid, x2: c.x + c.w + SNAP_GAP, y2: mid, gap: true });
      const l = c.x - SNAP_GAP - (b.x + b.w); // b to the left of c
      bx = better(bx, l, { x1: c.x - SNAP_GAP, y1: mid, x2: c.x, y2: mid, gap: true });
    }
    // Above / below each other (overlapping columns).
    if (b.x < c.x + c.w && c.x < b.x + b.w) {
      const mid = (Math.max(b.x, c.x) + Math.min(b.x + b.w, c.x + c.w)) / 2;
      const d = c.y + c.h + SNAP_GAP - b.y; // b below c
      by = better(by, d, { x1: mid, y1: c.y + c.h, x2: mid, y2: c.y + c.h + SNAP_GAP, gap: true });
      const u = c.y - SNAP_GAP - (b.y + b.h); // b above c
      by = better(by, u, { x1: mid, y1: c.y - SNAP_GAP, x2: mid, y2: c.y, gap: true });
    }
  }
  const guides: Guide[] = [];
  // Alignment lines are drawn where the box ends up, so they reach both cards.
  if (bx) guides.push(bx.guide);
  if (by) guides.push(by.guide);
  return { dx: bx ? bx.off : null, dy: by ? by.off : null, guides };
}
