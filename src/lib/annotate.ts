/**
 * The Annotate editor's shapes (SMO-383). Everything is in the capture's own
 * pixels; `toVectorShape` is what Rust draws into the exported image, and the
 * measures here must stay in step with `owl-core`'s rasterizer.
 */
export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type ShapeKind = "box" | "filledBox" | "ellipse" | "line" | "arrow";
export type Tool = "select" | ShapeKind;
export type Style = { color: string; width: number; opacity: number };
export type Shape = Style & { id: string; kind: ShapeKind; start: Point; end: Point };
export type Handle = "start" | "end" | "nw" | "n" | "ne" | "sw" | "s" | "se";

/** A drag shorter than this is a click, not a shape. */
const MIN_DRAG = 3;

export function boundsOf({ start, end }: { start: Point; end: Point }) {
  return {
    x: Math.min(start.x, end.x),
    y: Math.min(start.y, end.y),
    width: Math.abs(end.x - start.x),
    height: Math.abs(end.y - start.y)
  };
}

const isStraight = (kind: ShapeKind) => kind === "line" || kind === "arrow";

const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);

function onImage(point: Point, image: Size): Point {
  return { x: clamp(Math.round(point.x), image.width - 1), y: clamp(Math.round(point.y), image.height - 1) };
}

export function newShape(
  kind: ShapeKind, from: Point, to: Point, style: Style, image: Size, id: string
): Shape | null {
  const start = onImage(from, image);
  const end = onImage(to, image);
  if (Math.hypot(end.x - start.x, end.y - start.y) < MIN_DRAG) return null;
  if (kind === "box" && (start.x === end.x || start.y === end.y)) return null;
  return { id, kind, start, end, ...style };
}

export const arrowHeadSize = (width: number) => Math.max(12, Math.round(width * 3.5));

/** The outer ends of an arrow's two head strokes; each runs to the tip. */
export function arrowHeadPoints(start: Point, end: Point, width: number): [Point, Point] {
  const length = Math.max(Math.hypot(end.x - start.x, end.y - start.y), 1);
  const [ux, uy] = [(end.x - start.x) / length, (end.y - start.y) / length];
  const head = arrowHeadSize(width);
  const back = { x: end.x - ux * head, y: end.y - uy * head };
  const wing = head * 0.8;
  return [
    { x: back.x - uy * wing, y: back.y + ux * wing },
    { x: back.x + uy * wing, y: back.y - ux * wing }
  ];
}

export function cornerRadius({ kind, width }: { kind: ShapeKind; width: number }): number {
  if (kind === "box") return Math.min(width * 2, 512);
  return kind === "filledBox" ? Math.min(width, 512) : 0;
}

function segmentDistance(p: Point, a: Point, b: Point): number {
  const [abx, aby] = [b.x - a.x, b.y - a.y];
  const length = abx * abx + aby * aby;
  const t = length > 0 ? clamp(((p.x - a.x) * abx + (p.y - a.y) * aby) / length, 1) : 0;
  return Math.hypot(p.x - a.x - abx * t, p.y - a.y - aby * t);
}

function hits(shape: Shape, point: Point, tolerance: number): boolean {
  const reach = shape.width / 2 + tolerance;
  if (isStraight(shape.kind)) {
    const segments: [Point, Point][] = [[shape.start, shape.end]];
    if (shape.kind === "arrow") {
      for (const wing of arrowHeadPoints(shape.start, shape.end, shape.width)) segments.push([shape.end, wing]);
    }
    return segments.some(([a, b]) => segmentDistance(point, a, b) <= reach);
  }
  const b = boundsOf(shape);
  if (shape.kind === "ellipse") {
    const [rx, ry] = [Math.max(b.width / 2, 1), Math.max(b.height / 2, 1)];
    const [x, y] = [point.x - (b.x + rx), point.y - (b.y + ry)];
    const k0 = Math.hypot(x / rx, y / ry);
    const k1 = Math.hypot(x / (rx * rx), y / (ry * ry));
    return k1 > 0 && Math.abs((k0 * (k0 - 1)) / k1) <= reach;
  }
  const outside = Math.max(
    b.x - point.x, point.x - (b.x + b.width), b.y - point.y, point.y - (b.y + b.height)
  );
  return shape.kind === "filledBox" ? outside <= tolerance : Math.abs(outside) <= reach;
}

/** The topmost shape under `point`. */
export function shapeAt(shapes: Shape[], point: Point, tolerance: number): Shape | null {
  return [...shapes].reverse().find((shape) => hits(shape, point, tolerance)) ?? null;
}

export function moveShape(shape: Shape, dx: number, dy: number, image: Size): Shape {
  const b = boundsOf(shape);
  const x = Math.round(Math.min(Math.max(dx, -b.x), image.width - 1 - b.x - b.width));
  const y = Math.round(Math.min(Math.max(dy, -b.y), image.height - 1 - b.y - b.height));
  return {
    ...shape,
    start: { x: shape.start.x + x, y: shape.start.y + y },
    end: { x: shape.end.x + x, y: shape.end.y + y }
  };
}

export function handlesOf(shape: Shape): { handle: Handle; point: Point }[] {
  if (isStraight(shape.kind)) {
    return [{ handle: "start", point: shape.start }, { handle: "end", point: shape.end }];
  }
  const { x, y, width, height } = boundsOf(shape);
  const [middle, right, bottom] = [x + width / 2, x + width, y + height];
  return [
    { handle: "nw", point: { x, y } },
    { handle: "n", point: { x: middle, y } },
    { handle: "ne", point: { x: right, y } },
    { handle: "sw", point: { x, y: bottom } },
    { handle: "s", point: { x: middle, y: bottom } },
    { handle: "se", point: { x: right, y: bottom } }
  ];
}

export function handleAt(shape: Shape, point: Point, tolerance: number): Handle | null {
  const near = handlesOf(shape).find(
    (candidate) => Math.hypot(candidate.point.x - point.x, candidate.point.y - point.y) <= tolerance
  );
  return near?.handle ?? null;
}

/** Keep two edges of an outline apart: a flat one can't be seen on screen. */
function apart(a: number, b: number): [number, number] {
  if (a !== b) return [a, b];
  return a > 0 ? [a - 1, b] : [a, b + 1];
}

export function resizeShape(shape: Shape, handle: Handle, to: Point, image: Size): Shape {
  const point = onImage(to, image);
  if (handle === "start" || handle === "end") return { ...shape, [handle]: point };
  const b = boundsOf(shape);
  let [left, top, right, bottom] = [b.x, b.y, b.x + b.width, b.y + b.height];
  if (handle.includes("w")) left = point.x;
  if (handle.includes("e")) right = point.x;
  if (handle.startsWith("n")) top = point.y;
  if (handle.startsWith("s")) bottom = point.y;
  if (shape.kind === "box") {
    [left, right] = apart(left, right);
    [top, bottom] = apart(top, bottom);
  }
  return {
    ...shape,
    start: { x: Math.min(left, right), y: Math.min(top, bottom) },
    end: { x: Math.max(left, right), y: Math.max(top, bottom) }
  };
}

export type Timeline = { past: Shape[][]; shapes: Shape[]; future: Shape[][] };
export const emptyTimeline: Timeline = { past: [], shapes: [], future: [] };

export function commit(timeline: Timeline, shapes: Shape[]): Timeline {
  const same = shapes.length === timeline.shapes.length
    && shapes.every((shape, index) => JSON.stringify(shape) === JSON.stringify(timeline.shapes[index]));
  if (same) return timeline;
  return { past: [...timeline.past, timeline.shapes], shapes, future: [] };
}

export function undo(timeline: Timeline): Timeline {
  const previous = timeline.past.at(-1);
  if (!previous) return timeline;
  return { past: timeline.past.slice(0, -1), shapes: previous, future: [timeline.shapes, ...timeline.future] };
}

export function redo(timeline: Timeline): Timeline {
  const [next, ...future] = timeline.future;
  if (!next) return timeline;
  return { past: [...timeline.past, timeline.shapes], shapes: next, future };
}

export type Rgba = { r: number; g: number; b: number; a: number };
/** `owl-core`'s `VectorShape`, as serde reads it. */
export type VectorShape = {
  id: string;
  kind: "Ellipse" | "Line" | { Rectangle: { corner_radius: number } } | { Arrow: { head_size: number; curved: boolean } };
  bounds: { x: number; y: number; width: number; height: number };
  style: { stroke: Rgba; fill: Rgba | null; stroke_width: number; opacity: number };
  rotation_degrees: number;
  drag_start: Point;
  drag_end: Point;
};

export function hexToRgba(hex: string): Rgba {
  const value = Number.parseInt(hex.slice(1), 16);
  return { r: (value >> 16) & 255, g: (value >> 8) & 255, b: value & 255, a: 255 };
}

export function toVectorShape(shape: Shape): VectorShape {
  const color = hexToRgba(shape.color);
  const filled = shape.kind === "filledBox";
  const b = boundsOf(shape);
  const kind: VectorShape["kind"] =
    shape.kind === "ellipse" ? "Ellipse"
    : shape.kind === "line" ? "Line"
    : shape.kind === "arrow" ? { Arrow: { head_size: arrowHeadSize(shape.width), curved: false } }
    : { Rectangle: { corner_radius: cornerRadius(shape) } };
  return {
    id: shape.id,
    kind,
    bounds: { x: b.x, y: b.y, width: Math.max(b.width, 1) + 1, height: Math.max(b.height, 1) + 1 },
    style: {
      stroke: filled ? { ...color, a: 0 } : color,
      fill: filled ? color : null,
      stroke_width: shape.width,
      opacity: shape.opacity
    },
    rotation_degrees: 0,
    drag_start: shape.start,
    drag_end: shape.end
  };
}

export type Hsv = { h: number; s: number; v: number };

export function hexToHsv(hex: string): Hsv {
  const { r, g, b } = hexToRgba(hex);
  const max = Math.max(r, g, b);
  const delta = max - Math.min(r, g, b);
  const sector =
    delta === 0 ? 0
    : max === r ? ((g - b) / delta + 6) % 6
    : max === g ? (b - r) / delta + 2
    : (r - g) / delta + 4;
  return { h: sector * 60, s: max === 0 ? 0 : delta / max, v: max / 255 };
}

export function hsvToHex({ h, s, v }: Hsv): string {
  const channel = (n: number) => {
    const k = (n + h / 60) % 6;
    return Math.round(255 * v * (1 - s * Math.max(0, Math.min(k, 4 - k, 1))));
  };
  return `#${[channel(5), channel(3), channel(1)].map((c) => c.toString(16).padStart(2, "0")).join("")}`.toUpperCase();
}
