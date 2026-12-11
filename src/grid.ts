// Board look (Settings → Board): pins snapping to each other (smart guides), the grid (snapping
// pins while dragging, and/or visible lines) and
// whether strings on top fade where they cross text.
// Per device, like the theme. Saving tells the board ("pb-grid" event) to redraw.

export type GridPrefs = { snap: boolean; show: boolean; size: number; fade: boolean; pins: boolean; hold: boolean };
export const GRID_SIZES = [20, 40, 80];

export function loadGrid(): GridPrefs {
  try {
    const g = JSON.parse(localStorage.getItem("pb.grid") ?? "{}");
    return { snap: !!g.snap, show: !!g.show, size: GRID_SIZES.includes(g.size) ? g.size : 40, fade: g.fade !== false, pins: g.pins !== false, hold: g.hold !== false };
  } catch {
    return { snap: false, show: false, size: 40, fade: true, pins: true, hold: true };
  }
}

export function saveGrid(g: GridPrefs) {
  try {
    localStorage.setItem("pb.grid", JSON.stringify(g));
  } catch {}
  dispatchEvent(new Event("pb-grid"));
}
