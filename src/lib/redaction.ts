/** The mosaic a redaction shows. `owl-core`'s `annotation_passes` paints the same cells. */
import type { RedactionMode } from "./annotate";

export function cellSize(mode: RedactionMode, strength: number): number {
  const cell = 6 + Math.floor((strength * 12) / 100);
  return mode === "blur" ? cell * 2 : cell;
}

/** Cells across and down before the pattern repeats. */
export const PERIOD = 16;

/** The grey of one cell, from its place only: what is covered is never read. */
export function cellGrey(column: number, row: number): number {
  let hash = Math.imul(column % PERIOD, 73856093) ^ Math.imul(row % PERIOD, 19349663);
  hash = Math.imul(hash ^ (hash >>> 13), 1274126177);
  hash ^= hash >>> 16;
  return 105 + ((hash >>> 0) % 128);
}

export const strengthName = (strength: number) => (strength < 40 ? "Light" : strength < 70 ? "Medium" : "Strong");
