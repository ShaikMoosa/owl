/**
 * The Annotate editor's shapes (SMO-383). Everything is in the capture's own
 * pixels; `toVectorShape` is what Rust draws into the exported image, and the
 * measures here must stay in step with `owl-core`'s rasterizer.
 */
import { NO_FRAME, turnOf } from "./frame";
import type { Frame, Rect } from "./frame";
import { counterNumbers, counterRadius, digitStrokes, segmentDistance, simplify, smooth } from "./strokes";
import type { TextBitmap } from "./textBitmap";

export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
export type ShapeKind =
  | "box" | "filledBox" | "ellipse" | "line" | "arrow"
  | "redact" | "highlighter" | "spotlight" | "pencil" | "counter" | "text";
export type Tool = "select" | ShapeKind;
export type ArrowStyle = "straight" | "curved" | "tapered" | "double";
export type RedactionMode = "pixelate" | "blur" | "solid";
export type TextAlign = "left" | "center" | "right";
export type TextFont = "sans" | "serif" | "mono";
export type Style = {
  color: string;
  width: number;
  opacity: number;
  shadow?: boolean;
  arrow?: ArrowStyle;
  /** The highlighter's colour, kept apart from the drawing colour. */
  highlight?: string;
  mode?: RedactionMode;
  strength?: number;
  dim?: number;
  fontSize?: number;
  align?: TextAlign;
  font?: TextFont;
};
export type Shape = Omit<Style, "highlight"> & {
  id: string;
  kind: ShapeKind;
  start: Point;
  end: Point;
  /** Clockwise degrees about the middle; boxes and ellipses only. */
  rotation?: number;
  /** What a curved arrow bends towards. Unset, it has a gentle bow. */
  control?: Point;
  /** A pencil stroke; `start` and `end` are then the corners around it. */
  points?: Point[];
  text?: string;
  hidden?: boolean;
  /** A counter that starts the numbering again at 1. */
  restart?: boolean;
};
export type Handle = "start" | "end" | "bend" | "rotate" | "nw" | "n" | "ne" | "sw" | "s" | "se";

export const HIGHLIGHT = "#FFD84D";

/** How strongly a shape is drawn, in percent. A highlight is always the
 * design's wash (Figma 16:1931), not the drawing opacity in hand. */
export const opacityOf = ({ kind, opacity }: { kind: ShapeKind; opacity: number }) =>
  kind === "highlighter" ? 45 : opacity;

export const isStraight = (kind: ShapeKind) => kind === "line" || kind === "arrow";
export const canTurn = (kind: ShapeKind) => kind === "box" || kind === "filledBox" || kind === "ellipse";
/** Marks that cover an area, so need some of both width and height. */
const isArea = (kind: ShapeKind) =>
  kind === "box" || kind === "redact" || kind === "highlighter" || kind === "spotlight" || kind === "text";
/** Marks with no handles to resize them by. */
const isFixed = (kind: ShapeKind) => kind === "pencil" || kind === "counter";
/** Whether a setting means anything to a kind of mark. */
export function uses(kind: ShapeKind, setting: "color" | "width" | "opacity" | "shadow"): boolean {
  if (kind === "redact" || kind === "spotlight") return false;
  if (kind === "highlighter") return setting === "color";
  if (kind === "text") return setting === "color" || setting === "opacity";
  return true;
}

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

const isCurved = (shape: Shape) => shape.kind === "arrow" && shape.arrow === "curved";

const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);

function onImage(point: Point, image: Size): Point {
  return { x: clamp(Math.round(point.x), image.width - 1), y: clamp(Math.round(point.y), image.height - 1) };
}

export function newShape(
  kind: ShapeKind, from: Point, to: Point, style: Style, image: Size, id: string
): Shape | null {
  const start = onImage(from, image);
  const end = onImage(to, image);
  const { color, width, opacity, arrow, shadow } = style;
  const base = { id, kind, start, end, color, width, opacity };
  const shaded = shadow && uses(kind, "shadow") ? { shadow } : {};
  // A counter is placed with a click, not dragged out.
  if (kind === "counter") return { ...base, end: start, ...shaded };
  if (kind === "pencil" || Math.hypot(end.x - start.x, end.y - start.y) < MIN_DRAG) return null;
  if (isArea(kind) && (start.x === end.x || start.y === end.y)) return null;
  if (kind === "redact") return { ...base, opacity: 100, mode: style.mode ?? "pixelate", strength: style.strength ?? 70 };
  if (kind === "highlighter") return { ...base, color: style.highlight ?? HIGHLIGHT, opacity: 100 };
  if (kind === "spotlight") return { ...base, opacity: 100, dim: style.dim ?? 60 };
  if (kind === "text") return textShape(from, to, style, image, id);
  return { ...base, ...shaded, ...(kind === "arrow" && arrow && arrow !== "straight" ? { arrow } : {}) };
}

/** A text box: as dragged, or of a readable size where the pointer was pressed. */
export function textShape(from: Point, to: Point, style: Style, image: Size, id: string): Shape {
  const fontSize = style.fontSize ?? 24;
  const dragged = Math.abs(to.x - from.x) >= fontSize;
  const width = dragged ? Math.abs(to.x - from.x) : Math.min(fontSize * 10, image.width - 1);
  const left = dragged ? Math.min(from.x, to.x) : Math.min(from.x, image.width - 1 - width);
  const start = onImage({ x: left, y: Math.min(from.y, to.y) }, image);
  const end = { x: Math.round(Math.min(start.x + width, image.width - 1)), y: Math.round(start.y + fontSize * 1.35) };
  const { color, opacity } = style;
  return {
    id, kind: "text", start, end, color, width: style.width, opacity,
    text: "", fontSize, align: style.align ?? "left", font: style.font ?? "sans"
  };
}

/** A freehand stroke, smoothed and thinned. A press that goes nowhere draws nothing. */
export function pencilShape(raw: Point[], style: Style, image: Size, id: string): Shape | null {
  const points = simplify(smooth(raw.map((point) => onImage(point, image))), 1).map(whole);
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const start = { x: Math.min(...xs), y: Math.min(...ys) };
  const end = { x: Math.max(...xs), y: Math.max(...ys) };
  if (points.length < 2 || Math.hypot(end.x - start.x, end.y - start.y) < MIN_DRAG) return null;
  const { color, width, opacity, shadow } = style;
  return { id, kind: "pencil", start, end, points, color, width, opacity, ...(shadow ? { shadow } : {}) };
}

/** A shape of a modest size around `centre`, for drawing without a pointer. */
export function shapeInMiddle(kind: ShapeKind, centre: Point, style: Style, image: Size, id: string): Shape | null {
  // On a tiny capture, still big enough to count as a shape.
  const halfWidth = Math.max(image.width / 8, MIN_DRAG);
  const halfHeight = Math.max(image.height / 10, MIN_DRAG);
  if (kind === "counter") return newShape(kind, centre, centre, style, image, id);
  if (kind === "pencil") {
    return pencilShape(
      [{ x: centre.x - halfWidth, y: centre.y }, { x: centre.x + halfWidth, y: centre.y }], style, image, id
    );
  }
  return newShape(
    kind,
    { x: centre.x - halfWidth, y: centre.y - halfHeight },
    { x: centre.x + halfWidth, y: centre.y + halfHeight },
    style, image, id
  );
}

/** `shape` in a new style. Plain values are left off, so a pick that changes nothing leaves it equal. */
export function restyleShape(shape: Shape, patch: Partial<Style>): Shape {
  const own: Partial<Style> = {};
  const keep = <K extends keyof Style>(key: K, applies: boolean) => {
    if (applies && patch[key] !== undefined) own[key] = patch[key];
  };
  for (const setting of ["color", "width", "opacity", "shadow"] as const) keep(setting, uses(shape.kind, setting));
  keep("arrow", shape.kind === "arrow");
  keep("mode", shape.kind === "redact");
  keep("strength", shape.kind === "redact");
  keep("dim", shape.kind === "spotlight");
  for (const setting of ["fontSize", "align", "font"] as const) keep(setting, shape.kind === "text");
  const next = { ...shape, ...own } as Shape;
  if (next.kind !== "arrow" || next.arrow === "straight") delete next.arrow;
  if (!next.shadow) delete next.shadow;
  return next;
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

const middle = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });

export function centreOf(shape: { start: Point; end: Point }): Point {
  return middle(shape.start, shape.end);
}

/** `point` swung clockwise on screen about `centre`. */
export function rotatePoint(point: Point, centre: Point, degrees: number): Point {
  if (!degrees) return point;
  const radians = (degrees * Math.PI) / 180;
  const [cos, sin] = [Math.cos(radians), Math.sin(radians)];
  const [dx, dy] = [point.x - centre.x, point.y - centre.y];
  return { x: centre.x + dx * cos - dy * sin, y: centre.y + dx * sin + dy * cos };
}

const whole = (point: Point): Point => ({ x: Math.round(point.x), y: Math.round(point.y) });

/** `to`, held to the nearest step of 45 degrees from `from`. */
export function alongAngle(from: Point, to: Point): Point {
  const step = Math.PI / 4;
  const angle = Math.round(Math.atan2(to.y - from.y, to.x - from.x) / step) * step;
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  const length = (to.x - from.x) * cos + (to.y - from.y) * sin;
  return whole({ x: from.x + length * cos, y: from.y + length * sin });
}

export function controlOf(shape: Shape): Point {
  if (shape.control) return shape.control;
  const { start, end } = shape;
  const mid = middle(start, end);
  return whole({ x: mid.x + (end.y - start.y) * 0.25, y: mid.y - (end.x - start.x) * 0.25 });
}

/** The point `t` of the way along a curved arrow. */
export function curvePoint(shape: Shape, t: number): Point {
  const [{ start, end }, control, u] = [shape, controlOf(shape), 1 - t];
  return {
    x: u * u * start.x + 2 * u * t * control.x + t * t * end.x,
    y: u * u * start.y + 2 * u * t * control.y + t * t * end.y
  };
}

/** The outline of a tapered arrow, with the same measures as the Rust one. */
export function taperedPoints(start: Point, end: Point, width: number): Point[] {
  const length = Math.max(Math.hypot(end.x - start.x, end.y - start.y), 1);
  const [ux, uy] = [(end.x - start.x) / length, (end.y - start.y) / length];
  const head = Math.min(arrowHeadSize(width), length);
  const [thin, neck] = [Math.max(width / 4, 0.5), width * 0.75];
  const wing = Math.max(head * 0.7, neck * 1.5);
  const back = { x: end.x - ux * head, y: end.y - uy * head };
  const side = (at: Point, by: number) => ({ x: at.x - uy * by, y: at.y + ux * by });
  return [side(start, thin), side(back, neck), side(back, wing), end, side(back, -wing), side(back, -neck), side(start, -thin)];
}

/** The upright box around everything the shape's geometry covers. */
export function extentOf(shape: Shape) {
  if (shape.kind === "counter") {
    const r = counterRadius(shape.width);
    return { x: shape.start.x - r, y: shape.start.y - r, width: 2 * r, height: 2 * r };
  }
  const b = boundsOf(shape);
  let points: Point[] = [shape.start, shape.end];
  if (isCurved(shape)) points.push(curvePoint(shape, 0.5));
  else if (!isStraight(shape.kind)) {
    points = [
      { x: b.x, y: b.y }, { x: b.x + b.width, y: b.y },
      { x: b.x, y: b.y + b.height }, { x: b.x + b.width, y: b.y + b.height }
    ].map((corner) => rotatePoint(corner, centreOf(shape), shape.rotation ?? 0));
  }
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
}

function strokesOf(shape: Shape): [Point, Point][] {
  const { start, end, width } = shape;
  const path = isCurved(shape)
    ? Array.from({ length: 33 }, (_, step) => curvePoint(shape, step / 32))
    : [start, end];
  const strokes = path.slice(1).map((point, index): [Point, Point] => [path[index], point]);
  if (shape.kind !== "arrow") return strokes;
  const [from, to] = isCurved(shape) ? [controlOf(shape), controlOf(shape)] : [start, end];
  for (const wing of arrowHeadPoints(from, end, width)) strokes.push([end, wing]);
  if (shape.arrow === "double") {
    for (const wing of arrowHeadPoints(to, start, width)) strokes.push([start, wing]);
  }
  return strokes;
}

function hits(shape: Shape, at: Point, tolerance: number): boolean {
  if (shape.hidden) return false;
  if (shape.kind === "counter") {
    return Math.hypot(at.x - shape.start.x, at.y - shape.start.y) <= counterRadius(shape.width) + tolerance;
  }
  if (shape.kind === "pencil") {
    const points = shape.points ?? [];
    return points.slice(1).some((b, i) => segmentDistance(at, points[i], b) <= shape.width / 2 + tolerance);
  }
  if (isStraight(shape.kind)) {
    const half = shape.arrow === "tapered" ? shape.width * 0.75 : shape.width / 2;
    return strokesOf(shape).some(([a, b]) => segmentDistance(at, a, b) <= half + tolerance);
  }
  // Turn the point back, so the shape is measured upright.
  const point = rotatePoint(at, centreOf(shape), -(shape.rotation ?? 0));
  const reach = shape.width / 2 + tolerance;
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
  // Only a box and an ellipse are hollow.
  return shape.kind === "box" ? Math.abs(outside) <= reach : outside <= tolerance;
}

const STAGES: Partial<Record<ShapeKind, number>> = { redact: 0, highlighter: 1, spotlight: 2 };

/** Redactions, then highlights, then spotlights, then everything else as layered. */
export function drawOrder(shapes: Shape[]): Shape[] {
  return [...shapes].sort((a, b) => (STAGES[a.kind] ?? 3) - (STAGES[b.kind] ?? 3));
}

/** The topmost shape under `point`. */
export function shapeAt(shapes: Shape[], point: Point, tolerance: number): Shape | null {
  return drawOrder(shapes).reverse().find((shape) => hits(shape, point, tolerance)) ?? null;
}

export function moveShape(shape: Shape, dx: number, dy: number, image: Size): Shape {
  // What shows, so a turned box stops where its corners do.
  const b = extentOf(shape);
  // A shape already past an edge may stay there, but goes no further out.
  const within = (by: number, low: number, high: number) =>
    Math.round(Math.min(Math.max(by, Math.min(low, 0)), Math.max(high, 0)));
  const x = within(dx, -b.x, image.width - 1 - b.x - b.width);
  const y = within(dy, -b.y, image.height - 1 - b.y - b.height);
  const by = (point: Point) => ({ x: point.x + x, y: point.y + y });
  return {
    ...shape,
    start: by(shape.start),
    end: by(shape.end),
    ...(shape.control ? { control: by(shape.control) } : {}),
    ...(shape.points ? { points: shape.points.map(by) } : {})
  };
}

/** `gap`, when given, adds the handle that turns a box or ellipse, that far above it. */
export function handlesOf(shape: Shape, gap = 0): { handle: Handle; point: Point }[] {
  if (isFixed(shape.kind)) return [];
  if (isStraight(shape.kind)) {
    const ends: { handle: Handle; point: Point }[] = [{ handle: "start", point: shape.start }, { handle: "end", point: shape.end }];
    if (isCurved(shape)) ends.push({ handle: "bend", point: curvePoint(shape, 0.5) });
    return ends;
  }
  const { x, y, width, height } = boundsOf(shape);
  const [centre, right, bottom] = [x + width / 2, x + width, y + height];
  const upright: { handle: Handle; point: Point }[] = [
    { handle: "nw", point: { x, y } },
    { handle: "n", point: { x: centre, y } },
    { handle: "ne", point: { x: right, y } },
    { handle: "sw", point: { x, y: bottom } },
    { handle: "s", point: { x: centre, y: bottom } },
    { handle: "se", point: { x: right, y: bottom } }
  ];
  if (gap > 0 && canTurn(shape.kind)) upright.push({ handle: "rotate", point: { x: centre, y: y - gap } });
  return upright.map(({ handle, point }) => ({ handle, point: rotatePoint(point, centreOf(shape), shape.rotation ?? 0) }));
}

export function handleAt(shape: Shape, point: Point, tolerance: number, gap = 0): Handle | null {
  const near = handlesOf(shape, gap).find(
    (candidate) => Math.hypot(candidate.point.x - point.x, candidate.point.y - point.y) <= tolerance
  );
  return near?.handle ?? null;
}

/** Keep two edges of an outline apart: a flat one can't be seen on screen. */
function apart(a: number, b: number): [number, number] {
  if (a !== b) return [a, b];
  return a > 0 ? [a - 1, b] : [a, b + 1];
}

/** `steps` keeps a turn to multiples of 15 degrees. */
export function resizeShape(shape: Shape, handle: Handle, to: Point, image: Size, steps = false): Shape {
  const rotation = shape.rotation ?? 0;
  if (handle === "rotate") {
    const centre = centreOf(shape);
    const angle = (Math.atan2(to.y - centre.y, to.x - centre.x) * 180) / Math.PI + 90;
    return { ...shape, rotation: turnOf(steps ? Math.round(angle / 15) * 15 : angle) };
  }
  const pointer = onImage(to, image);
  if (handle === "start" || handle === "end") return { ...shape, [handle]: pointer };
  if (handle === "bend") {
    const mid = middle(shape.start, shape.end);
    return { ...shape, control: whole({ x: 2 * pointer.x - mid.x, y: 2 * pointer.y - mid.y }) };
  }
  const centre = centreOf(shape);
  const point = whole(rotatePoint(pointer, centre, -rotation));
  const b = boundsOf(shape);
  let [left, top, right, bottom] = [b.x, b.y, b.x + b.width, b.y + b.height];
  if (handle.includes("w")) left = point.x;
  if (handle.includes("e")) right = point.x;
  if (handle.startsWith("n")) top = point.y;
  if (handle.startsWith("s")) bottom = point.y;
  if (isArea(shape.kind)) {
    [left, right] = apart(left, right);
    [top, bottom] = apart(top, bottom);
  }
  return reframe(
    shape,
    { x: Math.min(left, right), y: Math.min(top, bottom) },
    { x: Math.max(left, right), y: Math.max(top, bottom) }
  );
}

/** Give a box or ellipse new corners, measured upright about its old middle. */
function reframe(shape: Shape, start: Point, end: Point): Shape {
  // A turned shape turns about its new middle, so slide it to keep the far side put.
  const next = middle(start, end);
  const placed = rotatePoint(next, centreOf(shape), shape.rotation ?? 0);
  const slide = (corner: Point) => whole({ x: corner.x + placed.x - next.x, y: corner.y + placed.y - next.y });
  return { ...shape, start: slide(start), end: slide(end) };
}

export function turnShape(shape: Shape, degrees: number): Shape {
  if (canTurn(shape.kind)) return { ...shape, rotation: turnOf((shape.rotation ?? 0) + degrees) };
  if (!isStraight(shape.kind)) return shape;
  const centre = centreOf(shape);
  const swing = (point: Point) => whole(rotatePoint(point, centre, degrees));
  return {
    ...shape,
    start: swing(shape.start),
    end: swing(shape.end),
    ...(shape.control ? { control: swing(shape.control) } : {})
  };
}

/** Make a box or ellipse wider or taller, or move a line's far end. */
export function growShape(shape: Shape, dx: number, dy: number, image: Size): Shape {
  if (isFixed(shape.kind)) return shape;
  if (isStraight(shape.kind)) {
    return { ...shape, end: onImage({ x: shape.end.x + dx, y: shape.end.y + dy }, image) };
  }
  const b = boundsOf(shape);
  const end = onImage({ x: b.x + Math.max(b.width + dx, 1), y: b.y + Math.max(b.height + dy, 1) }, image);
  return reframe(shape, { x: b.x, y: b.y }, end);
}

/** A rectangle as a box, so cropping uses the same handles and dragging. */
export function cropShape({ x, y, width, height }: Rect): Shape {
  return {
    id: "crop", kind: "box", color: "#000000", width: 1, opacity: 100,
    start: { x, y }, end: { x: x + width - 1, y: y + height - 1 }
  };
}

/** The same, with its handles on the outer edges of the kept pixels. */
export function cropEdges({ x, y, width, height }: Rect): Shape {
  return { ...cropShape({ x, y, width, height }), start: { x: x - 0.5, y: y - 0.5 }, end: { x: x + width - 0.5, y: y + height - 0.5 } };
}

/** Half the side of a crop handle's square, in screen pixels. */
export const CROP_HANDLE = 11;

/**
 * The crop handles: the point each one moves, and the middle of its square,
 * which is kept whole on the capture. `px` is a screen pixel in capture pixels.
 */
export function cropHandlesOf(crop: { x: number; y: number; width: number; height: number }, image: Size, px: number) {
  const half = CROP_HANDLE * px;
  const kept = (at: number, side: number) => Math.min(Math.max(at, half - 0.5), side - 0.5 - half);
  return handlesOf(cropEdges(crop)).map(({ handle, point }) => ({
    handle, point, centre: { x: kept(point.x, image.width), y: kept(point.y, image.height) }
  }));
}

const COPY_OFFSET = 12;

export function duplicateShape(shape: Shape, id: string, image: Size): Shape {
  const b = extentOf(shape);
  // Off to the lower right, or the other way where there is no room.
  const dx = b.x + b.width + COPY_OFFSET < image.width ? COPY_OFFSET : -COPY_OFFSET;
  const dy = b.y + b.height + COPY_OFFSET < image.height ? COPY_OFFSET : -COPY_OFFSET;
  const copy = { ...moveShape(shape, dx, dy, image), id };
  // The copy carries on the count; only the one chosen starts it again.
  delete copy.restart;
  return copy;
}

/** Put one shape at `index` in the pile; 0 is the bottom. */
export function placeShape(shapes: Shape[], id: string, index: number): Shape[] {
  const moving = shapes.find((shape) => shape.id === id);
  if (!moving) return shapes;
  const rest = shapes.filter((shape) => shape !== moving);
  rest.splice(Math.min(Math.max(index, 0), rest.length), 0, moving);
  return rest;
}

export type Order = "forward" | "backward" | "front" | "back";

export function orderShape(shapes: Shape[], id: string, order: Order): Shape[] {
  const index = shapes.findIndex((shape) => shape.id === id);
  const target = { forward: index + 1, backward: index - 1, front: shapes.length, back: 0 }[order];
  return placeShape(shapes, id, target);
}

/**
 * The scene: the shapes and how the picture is framed. It is one undo step,
 * and what a project stores (`owl-core`'s `Scene`).
 */
export type Scene = { shapes: Shape[]; frame: Frame };
export type Timeline = Scene & { past: Scene[]; future: Scene[] };
export const emptyTimeline: Timeline = { past: [], shapes: [], frame: NO_FRAME, future: [] };

const step = ({ shapes, frame }: Scene): Scene => ({ shapes, frame });

export function commit(timeline: Timeline, shapes: Shape[], frame = timeline.frame): Timeline {
  const same = JSON.stringify([shapes, frame]) === JSON.stringify([timeline.shapes, timeline.frame]);
  if (same) return timeline;
  return { past: [...timeline.past, step(timeline)], shapes, frame, future: [] };
}

export function undo(timeline: Timeline): Timeline {
  const previous = timeline.past.at(-1);
  if (!previous) return timeline;
  return { past: timeline.past.slice(0, -1), ...previous, future: [step(timeline), ...timeline.future] };
}

export function redo(timeline: Timeline): Timeline {
  const [next, ...future] = timeline.future;
  if (!next) return timeline;
  return { past: [...timeline.past, step(timeline)], ...next, future };
}

export type Rgba = { r: number; g: number; b: number; a: number };
/** `owl-core`'s `VectorShape`, as serde reads it. */
export type VectorShape = {
  id: string;
  kind:
    | "Ellipse" | "Line" | "Highlight"
    | { Rectangle: { corner_radius: number } }
    | { Arrow: { head_size: number; curved: boolean } }
    | { Pencil: { points: Point[] } }
    | { Redaction: { mode: RedactionMode; strength: number } }
    | { Spotlight: { dim: number } }
    | { Bitmap: { png: number[] } };
  bounds: { x: number; y: number; width: number; height: number };
  style: { stroke: Rgba; fill: Rgba | null; stroke_width: number; opacity: number };
  rotation_degrees: number;
  drag_start: Point;
  drag_end: Point;
  control?: Point;
  arrow_style?: "Double" | "Tapered";
  shadow?: boolean;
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
    : shape.kind === "highlighter" ? "Highlight"
    : shape.kind === "redact" ? { Redaction: { mode: shape.mode ?? "pixelate", strength: shape.strength ?? 70 } }
    : shape.kind === "spotlight" ? { Spotlight: { dim: shape.dim ?? 60 } }
    : shape.kind === "pencil" ? { Pencil: { points: shape.points ?? [] } }
    : shape.kind === "arrow" ? { Arrow: { head_size: arrowHeadSize(shape.width), curved: isCurved(shape) } }
    : { Rectangle: { corner_radius: cornerRadius(shape) } };
  return {
    id: shape.id,
    kind,
    bounds: { x: b.x, y: b.y, width: Math.max(b.width, 1) + 1, height: Math.max(b.height, 1) + 1 },
    style: {
      stroke: filled ? { ...color, a: 0 } : color,
      fill: filled ? color : null,
      stroke_width: shape.width,
      opacity: opacityOf(shape)
    },
    rotation_degrees: canTurn(shape.kind) ? shape.rotation ?? 0 : 0,
    drag_start: shape.start,
    drag_end: shape.end,
    ...(isCurved(shape) ? { control: controlOf(shape) } : {}),
    ...(shape.arrow === "double" ? { arrow_style: "Double" as const } : {}),
    ...(shape.arrow === "tapered" ? { arrow_style: "Tapered" as const } : {}),
    ...(shape.shadow ? { shadow: true } : {})
  };
}

/** A counter is a filled circle with its number stroked on in white. */
function counterWire(shape: Shape, number: number): VectorShape[] {
  const centre = shape.start;
  const r = counterRadius(shape.width);
  const corners = { start: { x: centre.x - r, y: centre.y - r }, end: { x: centre.x + r, y: centre.y + r } };
  const circle = toVectorShape({ ...shape, ...corners, kind: "ellipse", width: 1 });
  const color = hexToRgba(shape.color);
  circle.style = { ...circle.style, stroke: color, fill: color };
  const digits = digitStrokes(number, centre, r).map((points, i) =>
    toVectorShape({
      id: `${shape.id}-d${i}`, kind: "pencil", points, ...corners,
      color: "#FFFFFF", width: Math.max(2, Math.round(r / 6)), opacity: shape.opacity
    })
  );
  return [circle, ...digits];
}

/** Everything Rust draws: hidden shapes left out, counters and text made of what it knows. */
export function toWire(shapes: Shape[], drawText: (shape: Shape) => TextBitmap | null): VectorShape[] {
  const numbers = counterNumbers(shapes);
  return shapes.filter((shape) => !shape.hidden).flatMap((shape) => {
    if (shape.kind === "counter") return counterWire(shape, numbers.get(shape.id)!);
    if (shape.kind !== "text") return [toVectorShape(shape)];
    const bitmap = drawText(shape);
    // Better to fail than to save a picture with the words missing.
    if (!bitmap) throw new Error("the text could not be drawn");
    const wire = toVectorShape(shape);
    const { width, height } = bitmap;
    return [{ ...wire, kind: { Bitmap: { png: bitmap.png } }, bounds: { ...shape.start, width, height } }];
  });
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
