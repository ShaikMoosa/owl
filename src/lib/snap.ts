/** Lining shapes up with each other and with the capture (SMO-382). */
import { extentOf } from "./annotate";
import type { Point, Shape, Size } from "./annotate";

/** A line to show where something has lined up. */
export type Guide = { axis: "x" | "y"; at: number };
export type Targets = { x: number[]; y: number[] };

const edges = (from: number, length: number) => [from, from + length / 2, from + length];

/** The capture's own edges and middle, and those of every other shape. */
export function snapTargets(shapes: Shape[], except: string | null, image: Size): Targets {
  const boxes = shapes.filter((shape) => shape.id !== except && !shape.hidden).map(extentOf);
  return {
    x: [...edges(0, image.width - 1), ...boxes.flatMap((box) => edges(box.x, box.width))],
    y: [...edges(0, image.height - 1), ...boxes.flatMap((box) => edges(box.y, box.height))]
  };
}

/** The smallest shift that puts one of `values` on a target, if one is close. */
function nearest(values: number[], targets: number[], tolerance: number) {
  let best: { delta: number; at: number } | null = null;
  for (const value of values) {
    for (const at of targets) {
      const delta = at - value;
      if (Math.abs(delta) <= tolerance && (!best || Math.abs(delta) < Math.abs(best.delta))) best = { delta, at };
    }
  }
  return best;
}

export function snapExtent(
  box: { x: number; y: number; width: number; height: number }, targets: Targets, tolerance: number
): { dx: number; dy: number; guides: Guide[] } {
  const x = nearest(edges(box.x, box.width), targets.x, tolerance);
  const y = nearest(edges(box.y, box.height), targets.y, tolerance);
  const guides: Guide[] = [];
  if (x) guides.push({ axis: "x", at: x.at });
  if (y) guides.push({ axis: "y", at: y.at });
  return { dx: x?.delta ?? 0, dy: y?.delta ?? 0, guides };
}

export function snapPoint(point: Point, targets: Targets, tolerance: number): { point: Point; guides: Guide[] } {
  const { dx, dy, guides } = snapExtent({ ...point, width: 0, height: 0 }, targets, tolerance);
  return { point: { x: point.x + dx, y: point.y + dy }, guides };
}
