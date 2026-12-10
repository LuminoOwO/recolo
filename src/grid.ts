// The board grid (Settings → Board grid): snapping pins while dragging, and/or visible lines.
// Per device, like the theme. Saving tells the board ("pb-grid" event) to redraw.

export type GridPrefs = { snap: boolean; show: boolean; size: number };
export const GRID_SIZES = [20, 40, 80];

export function loadGrid(): GridPrefs {
  try {
    const g = JSON.parse(localStorage.getItem("pb.grid") ?? "{}");
    return { snap: !!g.snap, show: !!g.show, size: GRID_SIZES.includes(g.size) ? g.size : 40 };
  } catch {
    return { snap: false, show: false, size: 40 };
  }
}

export function saveGrid(g: GridPrefs) {
  try {
    localStorage.setItem("pb.grid", JSON.stringify(g));
  } catch {}
  dispatchEvent(new Event("pb-grid"));
}
