/** Freehand strokes and counter numbers (SMO-384). */
type Point = { x: number; y: number };

/** One Chaikin pass: each corner is cut at a quarter, the ends stay. */
export function smooth(points: Point[]): Point[] {
  if (points.length < 3) return points;
  const mix = (a: Point, b: Point, t: number) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
  const cut = points.slice(1).flatMap((point, i) => [mix(points[i], point, 0.25), mix(points[i], point, 0.75)]);
  return [points[0], ...cut.slice(1, -1), points[points.length - 1]];
}

export function segmentDistance(p: Point, a: Point, b: Point): number {
  const [abx, aby] = [b.x - a.x, b.y - a.y];
  const length = abx * abx + aby * aby;
  const t = length > 0 ? Math.min(Math.max(((p.x - a.x) * abx + (p.y - a.y) * aby) / length, 0), 1) : 0;
  return Math.hypot(p.x - a.x - abx * t, p.y - a.y - aby * t);
}

/** Ramer-Douglas-Peucker: drop points closer than `tolerance` to the line that replaces them. */
export function simplify(points: Point[], tolerance: number): Point[] {
  if (points.length < 3) return points;
  const keep = new Array<boolean>(points.length).fill(false);
  keep[0] = keep[points.length - 1] = true;
  // A stack rather than recursion, so a very long stroke cannot overflow.
  const spans: [number, number][] = [[0, points.length - 1]];
  while (spans.length > 0) {
    const [from, to] = spans.pop()!;
    let far = -1;
    let most = tolerance;
    for (let i = from + 1; i < to; i++) {
      const away = segmentDistance(points[i], points[from], points[to]);
      if (away > most) [far, most] = [i, away];
    }
    if (far < 0) continue;
    keep[far] = true;
    spans.push([from, far], [far, to]);
  }
  return points.filter((_, i) => keep[i]);
}

/** Counters are numbered in the order they were made, so a delete closes the gap. */
export function counterNumbers(shapes: { id: string; kind: string; restart?: boolean }[]): Map<string, number> {
  const age = (id: string) => Number(id.replace(/\D/g, ""));
  const counters = shapes.filter((shape) => shape.kind === "counter").sort((a, b) => age(a.id) - age(b.id));
  let last = 0;
  return new Map(counters.map((shape) => [shape.id, (last = shape.restart ? 1 : last + 1)]));
}

export const counterRadius = (width: number) => Math.max(12, width * 4);

/** Each digit as strokes on a grid 2 wide and 4 tall. */
const GLYPHS = [
  "00 20 24 04 00", "01 10 14", "00 20 22 02 04 24", "00 20 24 04|02 22", "00 02 22|20 24",
  "20 00 02 22 24 04", "20 00 04 24 22 02", "00 20 14", "00 20 24 04 00|02 22", "22 02 00 20 24 04"
].map((glyph) => glyph.split("|").map((stroke) => stroke.split(" ").map((p) => ({ x: Number(p[0]), y: Number(p[1]) }))));

/** The strokes of `number`, centred in a circle of `radius`. */
export function digitStrokes(number: number, centre: Point, radius: number): Point[][] {
  const digits = String(number).split("").map(Number);
  // A digit is half as wide as it is tall, a quarter of its height from the next.
  const height = Math.min(radius, (1.5 * radius) / (0.75 * digits.length - 0.25));
  const width = height * (0.75 * digits.length - 0.25);
  return digits.flatMap((digit, i) =>
    GLYPHS[digit].map((stroke) =>
      stroke.map((point) => ({
        x: Math.round(centre.x - width / 2 + i * height * 0.75 + (point.x * height) / 4),
        y: Math.round(centre.y - height / 2 + (point.y * height) / 4)
      }))
    )
  );
}
