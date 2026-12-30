// Board look (Settings → Board): the grid (one switch: visible lines that dragged pins and folder edges
// snap to; also the grid button in the bottom bar), pins snapping to each other (smart guides) and
// whether new links load a preview, whether YouTube videos play in the app,
// the 3D look (deeper shadows, curved paper), whether strings on top fade where they cross text, and the look of the boards list.
// Per device, like the theme. Saving tells the board ("pb-grid" event) to redraw.

import { cutsOff } from "./youtube";

export type GridPrefs = { on: boolean; size: number; fade: boolean; pins: boolean; hold: boolean; previews: boolean; tube: boolean; deep: boolean; boards: "explorer" | "start" };
export const GRID_SIZES = [20, 40, 80];

export function loadGrid(): GridPrefs {
  try {
    const g = JSON.parse(localStorage.getItem("pb.grid") ?? "{}");
    // Up to 0.7 the lines and snapping to them were two switches (snapping decides now), and snapping
    // to pins was on unless switched off, so an old "on" was nobody's choice: it starts off.
    const old = typeof g.on !== "boolean";
    return { on: old ? !!g.snap : g.on, size: GRID_SIZES.includes(g.size) ? g.size : 40, fade: g.fade !== false, pins: !old && !!g.pins, hold: g.hold !== false, previews: g.previews !== false, tube: g.tube ?? !cutsOff, deep: g.deep === true, boards: g.boards === "start" ? "start" : "explorer" };
  } catch {
    return { on: false, size: 40, fade: true, pins: false, hold: true, previews: true, tube: !cutsOff, deep: false, boards: "explorer" };
  }
}

export function saveGrid(g: GridPrefs) {
  try {
    localStorage.setItem("pb.grid", JSON.stringify(g));
  } catch {}
  dispatchEvent(new Event("pb-grid"));
}
