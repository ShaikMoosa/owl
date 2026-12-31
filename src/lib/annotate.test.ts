import golden from "../../contracts/annotate_shapes.golden.json";
import {
  arrowHeadPoints, commit, emptyTimeline, handleAt, handlesOf, hexToHsv, hsvToHex, moveShape,
  newShape, redo, resizeShape, shapeAt, toVectorShape, undo
} from "./annotate";
import type { Shape, ShapeKind } from "./annotate";

const image = { width: 200, height: 100 };
const style = { color: "#F5245F", width: 4, opacity: 100 };

function shape(kind: ShapeKind, start = { x: 10, y: 20 }, end = { x: 110, y: 80 }, id: string = kind): Shape {
  return { ...style, id, kind, start, end };
}

test("shapes are sent to Rust in the shape the golden file records", () => {
  const drawn: Shape[] = [
    shape("box", { x: 110, y: 80 }, { x: 10, y: 20 }),
    { ...shape("filledBox", undefined, undefined, "filled"), color: "#2F6BF2", opacity: 50 },
    shape("ellipse"),
    { ...shape("line", { x: 10, y: 20 }, { x: 110, y: 20 }), color: "#1F9D63" },
    shape("arrow", { x: 10, y: 80 }, { x: 110, y: 20 })
  ];
  expect(drawn.map(toVectorShape)).toEqual(golden);
});

test("a new shape sits on whole pixels inside the capture", () => {
  const drawn = newShape("arrow", { x: -5.4, y: 10.6 }, { x: 999, y: 50.2 }, style, image, "a");
  expect(drawn).toMatchObject({ start: { x: 0, y: 11 }, end: { x: 199, y: 50 } });
});

test("a click without a drag draws nothing", () => {
  expect(newShape("box", { x: 10, y: 10 }, { x: 11, y: 11 }, style, image, "a")).toBeNull();
});

test("outline boxes and ellipses are picked by their line, filled ones anywhere inside", () => {
  const middle = { x: 60, y: 50 };
  expect(shapeAt([shape("box")], middle, 4)).toBeNull();
  expect(shapeAt([shape("box")], { x: 60, y: 21 }, 4)?.id).toBe("box");
  expect(shapeAt([shape("filledBox")], middle, 4)?.id).toBe("filledBox");
  expect(shapeAt([shape("ellipse")], middle, 4)).toBeNull();
  expect(shapeAt([shape("ellipse")], { x: 10, y: 50 }, 4)?.id).toBe("ellipse");
});

test("the shape drawn last is picked first", () => {
  const under = shape("line", undefined, undefined, "under");
  const over = shape("arrow", undefined, undefined, "over");
  expect(shapeAt([under, over], { x: 60, y: 50 }, 4)?.id).toBe("over");
  expect(shapeAt([under, over], { x: 150, y: 10 }, 4)).toBeNull();
});

test("moving keeps the whole shape on the capture", () => {
  const moved = moveShape(shape("box"), 500, -500, image);
  expect(moved).toMatchObject({ start: { x: 99, y: 0 }, end: { x: 199, y: 60 } });
});

test("boxes have the six handles of the design and lines one at each end", () => {
  expect(handlesOf(shape("box")).map((h) => h.handle)).toEqual(["nw", "n", "ne", "sw", "s", "se"]);
  expect(handlesOf(shape("arrow")).map((h) => h.handle)).toEqual(["start", "end"]);
  expect(handleAt(shape("box"), { x: 111, y: 79 }, 6)).toBe("se");
  expect(handleAt(shape("box"), { x: 60, y: 50 }, 6)).toBeNull();
});

test("a box handle moves only its own edges, whichever way the box was drawn", () => {
  const backwards = shape("box", { x: 110, y: 80 }, { x: 10, y: 20 });
  expect(resizeShape(backwards, "se", { x: 150, y: 90 }, image))
    .toMatchObject({ start: { x: 10, y: 20 }, end: { x: 150, y: 90 } });
  expect(resizeShape(backwards, "n", { x: 0, y: 5 }, image))
    .toMatchObject({ start: { x: 10, y: 5 }, end: { x: 110, y: 80 } });
});

test("an arrow handle moves that end", () => {
  expect(resizeShape(shape("arrow"), "end", { x: 150, y: 10 }, image))
    .toMatchObject({ start: { x: 10, y: 20 }, end: { x: 150, y: 10 } });
});

test("undo and redo step through changes, and a new change drops the redo", () => {
  const one = commit(emptyTimeline, [shape("box")]);
  const two = commit(one, [shape("box"), shape("line")]);
  expect(undo(two).shapes).toEqual(one.shapes);
  expect(redo(undo(two)).shapes).toEqual(two.shapes);
  expect(redo(commit(undo(two), []))).toMatchObject({ shapes: [] });
  expect(undo(emptyTimeline)).toBe(emptyTimeline);
  expect(commit(one, one.shapes)).toBe(one);
});

test("the on-screen arrowhead uses the same measures as the Rust one", () => {
  // Width 5 gives an 18 px head, so the wings sit 18 back and 14.4 either side.
  const [left, right] = arrowHeadPoints({ x: 0, y: 0 }, { x: 100, y: 0 }, 5);
  expect(left.x).toBe(82);
  expect(right.x).toBe(82);
  expect(left.y).toBeCloseTo(14.4);
  expect(right.y).toBeCloseTo(-14.4);
});

test("colours survive the picker", () => {
  expect(hsvToHex(hexToHsv("#F5245F"))).toBe("#F5245F");
  expect(hsvToHex({ h: 0, s: 0, v: 1 })).toBe("#FFFFFF");
  expect(hsvToHex({ h: 120, s: 1, v: 1 })).toBe("#00FF00");
});

test("a box is never flat, since a flat one can't be seen but would be exported", () => {
  const style = { color: "#F5245F", width: 4, opacity: 100 };
  const image = { width: 400, height: 300 };
  expect(newShape("box", { x: 20, y: 30 }, { x: 120, y: 30 }, style, image, "a")).toBeNull();
  expect(newShape("box", { x: 20, y: 30 }, { x: 20, y: 130 }, style, image, "a")).toBeNull();
  const box = newShape("box", { x: 20, y: 30 }, { x: 120, y: 90 }, style, image, "a")!;
  const squashed = resizeShape(box, "s", { x: 0, y: 30 }, image);
  expect(squashed.end.y - squashed.start.y).toBe(1);
  const top = newShape("box", { x: 0, y: 0 }, { x: 40, y: 40 }, style, image, "b")!;
  expect(resizeShape(top, "se", { x: 0, y: 0 }, image).end).toEqual({ x: 1, y: 1 });
});
