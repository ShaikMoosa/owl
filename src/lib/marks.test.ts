// The marks added for SMO-384 and SMO-390.
import { newShape, pencilShape, shapeAt, textShape, toWire, toVectorShape } from "./annotate";
import type { Shape, Style } from "./annotate";
import { cellGrey, cellSize, strengthName } from "./redaction";
import { counterNumbers, digitStrokes, simplify, smooth } from "./strokes";
import { wrapLines } from "./textBitmap";

const image = { width: 200, height: 100 };
const style: Style = { color: "#F5245F", width: 4, opacity: 40, shadow: true };

test("redaction cells are the greys Rust paints", () => {
  expect([cellGrey(0, 0), cellGrey(1, 0), cellGrey(0, 1)]).toEqual([105, 143, 217]);
  // The pattern repeats every 16 cells.
  expect(cellGrey(17, 16)).toBe(cellGrey(1, 0));
  expect([cellSize("pixelate", 70), cellSize("blur", 70)]).toEqual([14, 28]);
  expect([10, 55, 70].map(strengthName)).toEqual(["Light", "Medium", "Strong"]);
});

test("a redaction takes no opacity or shadow", () => {
  const made = newShape("redact", { x: 10, y: 10 }, { x: 50, y: 30 }, style, image, "s1")!;
  expect(made).toMatchObject({ mode: "pixelate", strength: 70, opacity: 100 });
  expect(made.shadow).toBeUndefined();
  expect(toVectorShape(made).kind).toEqual({ Redaction: { mode: "pixelate", strength: 70 } });
});

test("a highlighter has its own colour and a spotlight its dim", () => {
  const mark = newShape("highlighter", { x: 0, y: 0 }, { x: 40, y: 10 }, style, image, "s1")!;
  expect(mark).toMatchObject({ color: "#FFD84D", opacity: 100 });
  expect(toVectorShape(mark).kind).toBe("Highlight");
  const spot = newShape("spotlight", { x: 0, y: 0 }, { x: 40, y: 10 }, style, image, "s2")!;
  expect(toVectorShape(spot).kind).toEqual({ Spotlight: { dim: 60 } });
});

test("pencil strokes smooth and simplify the same way every time", () => {
  const raw = [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 20 }];
  const once = simplify(smooth(raw), 1);
  expect(once).toEqual(simplify(smooth(raw), 1));
  expect(once[0]).toEqual({ x: 0, y: 0 });
  expect(once.at(-1)).toEqual({ x: 20, y: 20 });
  expect(simplify([{ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 10, y: 0 }], 1)).toHaveLength(2);
});

test("a pencil stroke is bounded by its points", () => {
  const made = pencilShape([{ x: 10, y: 20 }, { x: 30, y: 25 }, { x: 50, y: 60 }], style, image, "s1")!;
  expect([made.start, made.end]).toEqual([{ x: 10, y: 20 }, { x: 50, y: 60 }]);
  expect(pencilShape([{ x: 5, y: 5 }], style, image, "s2")).toBeNull();
});

const counter = (id: string): Shape => newShape("counter", { x: 50, y: 50 }, { x: 50, y: 50 }, style, image, id)!;

test("counters number themselves in the order made, and close up after a delete", () => {
  const all = [counter("s4"), counter("s1"), counter("s3")];
  expect([...counterNumbers(all)].sort()).toEqual([["s1", 1], ["s3", 2], ["s4", 3]]);
  expect(counterNumbers([all[0], all[1]]).get("s4")).toBe(2);
});

test("digits stay inside their circle however many there are", () => {
  for (const number of [1, 8, 42, 100]) {
    const points = digitStrokes(number, { x: 0, y: 0 }, 20).flat();
    expect(Math.max(...points.map((p) => Math.hypot(p.x, p.y)))).toBeLessThan(20);
  }
});

test("a counter goes to Rust as a filled circle with its number on it", () => {
  const [circle, ...digits] = toWire([counter("s1")], () => null);
  expect(circle.kind).toBe("Ellipse");
  expect(circle.style.fill).toEqual({ r: 245, g: 36, b: 95, a: 255 });
  expect(digits.length).toBeGreaterThan(0);
  expect(digits.every((d) => d.style.stroke.r === 255 && d.style.stroke.g === 255)).toBe(true);
});

test("text goes to Rust as the bitmap the preview shows", () => {
  const made = { ...textShape({ x: 10, y: 10 }, { x: 110, y: 10 }, style, image, "s1"), text: "Hi" };
  const [wire] = toWire([made], () => ({ url: "data:", png: [1, 2], width: 30, height: 40 }));
  expect(wire.kind).toEqual({ Bitmap: { png: [1, 2] } });
  expect(wire.bounds).toEqual({ x: 10, y: 10, width: 30, height: 40 });
  expect(() => toWire([made], () => null)).toThrow("text could not be drawn");
});

test("lines wrap by words, and long words by whole characters", () => {
  const measure = (s: string) => Array.from(s).length;
  expect(wrapLines("hello world", 6, measure)).toEqual(["hello", "world"]);
  expect(wrapLines("a\nb", 10, measure)).toEqual(["a", "b"]);
  expect(wrapLines("abcdefgh", 3, measure)).toEqual(["abc", "def", "gh"]);
  expect(wrapLines("👩‍👩‍👧🎉🎉", 5, measure)).toEqual(["👩‍👩‍👧", "🎉🎉"]);
  expect(wrapLines("", 5, measure)).toEqual([""]);
});

test("a click picks what shows on top, not a spotlight drawn later", () => {
  const line = newShape("line", { x: 10, y: 50 }, { x: 90, y: 50 }, style, image, "s1")!;
  const spot = newShape("spotlight", { x: 0, y: 0 }, { x: 150, y: 90 }, style, image, "s2")!;
  expect(shapeAt([line, spot], { x: 50, y: 50 }, 3)?.id).toBe("s1");
  expect(shapeAt([line, spot], { x: 50, y: 20 }, 3)?.id).toBe("s2");
});
