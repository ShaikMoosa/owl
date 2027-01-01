import golden from "../../contracts/annotate_shapes.golden.json";
import sceneGolden from "../../contracts/scene.golden.json";
import {
  arrowHeadPoints, commit, emptyTimeline, handleAt, handlesOf, hexToHsv, hsvToHex, moveShape,
  duplicateShape, extentOf, growShape, newShape, orderShape, placeShape, redo, resizeShape, shapeAt,
  pencilShape, shapeInMiddle, textShape, toVectorShape, turnShape, undo
} from "./annotate";
import type { Scene, Shape, ShapeKind } from "./annotate";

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
    shape("arrow", { x: 10, y: 80 }, { x: 110, y: 20 }),
    { ...shape("ellipse", undefined, undefined, "turned"), rotation: 30 },
    { ...shape("arrow", { x: 10, y: 80 }, { x: 110, y: 80 }, "curved"), arrow: "curved", control: { x: 60, y: 10 } },
    { ...shape("arrow", { x: 10, y: 80 }, { x: 110, y: 20 }, "tapered"), arrow: "tapered", shadow: true },
    { ...shape("arrow", { x: 10, y: 80 }, { x: 110, y: 20 }, "double"), arrow: "double" },
    { ...shape("redact", undefined, undefined, "redacted"), mode: "blur", strength: 40 },
    shape("highlighter"),
    { ...shape("spotlight"), dim: 60 },
    { ...shape("pencil"), points: [{ x: 10, y: 20 }, { x: 60, y: 80 }, { x: 110, y: 20 }] }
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

const turned = (rotation: number): Shape => ({ ...shape("box", { x: 40, y: 40 }, { x: 80, y: 60 }), rotation });

test("a turned box is picked where it is drawn", () => {
  // Upright it covers y 40 to 60; a quarter turn about (60, 50) covers y 30 to 70.
  expect(shapeAt([turned(90)], { x: 60, y: 30 }, 3)?.id).toBe("box");
  expect(shapeAt([turned(90)], { x: 40, y: 50 }, 3)).toBeNull();
});

test("a turned box has its handles turned with it, and one to turn it by", () => {
  const handles = handlesOf(turned(90), 10);
  expect(handles.map((h) => h.handle)).toEqual(["nw", "n", "ne", "sw", "s", "se", "rotate"]);
  expect(handles.find((h) => h.handle === "n")!.point).toEqual({ x: 70, y: 50 });
  expect(handles.find((h) => h.handle === "rotate")!.point).toEqual({ x: 80, y: 50 });
});

test("the turning handle turns a shape to where it is dragged", () => {
  const box = turned(0);
  expect(resizeShape(box, "rotate", { x: 90, y: 50 }, image).rotation).toBe(90);
  expect(resizeShape(box, "rotate", { x: 80, y: 31 }, image, true).rotation).toBe(45);
});

test("resizing a turned box keeps the opposite corner where it was", () => {
  const before = turned(90);
  const corner = handlesOf(before).find((h) => h.handle === "nw")!.point;
  const grown = resizeShape(before, "se", { x: 40, y: 90 }, image);
  const after = handlesOf(grown).find((h) => h.handle === "nw")!.point;
  expect(after.x).toBeCloseTo(corner.x, 0);
  expect(after.y).toBeCloseTo(corner.y, 0);
  expect(grown.rotation).toBe(90);
});

test("turning a line swings its ends about its middle", () => {
  const line = shape("line", { x: 40, y: 50 }, { x: 80, y: 50 });
  expect(turnShape(line, 90)).toMatchObject({ start: { x: 60, y: 30 }, end: { x: 60, y: 70 } });
  expect(turnShape(turned(170), 20).rotation).toBe(-170);
});

test("a curved arrow has a handle on its bend", () => {
  const arrow: Shape = { ...shape("arrow", { x: 20, y: 60 }, { x: 100, y: 60 }), arrow: "curved" };
  const bend = handlesOf(arrow).find((h) => h.handle === "bend")!.point;
  expect(bend).toEqual({ x: 60, y: 50 });
  const bent = resizeShape(arrow, "bend", { x: 60, y: 30 }, image);
  expect(bent.control).toEqual({ x: 60, y: 0 });
  expect(shapeAt([bent], { x: 60, y: 30 }, 3)?.id).toBe("arrow");
  expect(moveShape(bent, 5, 0, image).control).toEqual({ x: 65, y: 0 });
});

test("only arrows keep an arrow style", () => {
  const picked = { ...style, arrow: "double" as const, shadow: true };
  expect(newShape("box", { x: 0, y: 0 }, { x: 40, y: 40 }, picked, image, "b")).not.toHaveProperty("arrow");
  expect(newShape("arrow", { x: 0, y: 0 }, { x: 40, y: 40 }, picked, image, "a")).toMatchObject({ arrow: "double", shadow: true });
});

test("a hidden shape cannot be picked", () => {
  expect(shapeAt([{ ...shape("filledBox"), hidden: true }], { x: 60, y: 50 }, 4)).toBeNull();
});

test("shapes move up and down the pile", () => {
  const pile = [shape("box", undefined, undefined, "a"), shape("box", undefined, undefined, "b"), shape("box", undefined, undefined, "c")];
  const ids = (shapes: Shape[]) => shapes.map((s) => s.id).join("");
  expect(ids(orderShape(pile, "a", "forward"))).toBe("bac");
  expect(ids(orderShape(pile, "c", "backward"))).toBe("acb");
  expect(ids(orderShape(pile, "a", "front"))).toBe("bca");
  expect(ids(orderShape(pile, "c", "back"))).toBe("cab");
  expect(ids(orderShape(pile, "c", "forward"))).toBe("abc");
  expect(ids(placeShape(pile, "c", 0))).toBe("cab");
});

test("a copy sits a little way off, and stays on the capture", () => {
  const box = shape("box", { x: 10, y: 10 }, { x: 40, y: 40 });
  expect(duplicateShape(box, "copy", image)).toMatchObject({ id: "copy", start: { x: 22, y: 22 } });
  const corner = shape("box", { x: 160, y: 60 }, { x: 199, y: 99 });
  expect(duplicateShape(corner, "copy", image)).toMatchObject({ start: { x: 148, y: 48 } });
});

test("the keyboard can make, grow and shrink a shape", () => {
  const made = shapeInMiddle("box", { x: 100, y: 50 }, style, image, "k")!;
  expect(made).toMatchObject({ start: { x: 75, y: 40 }, end: { x: 125, y: 60 } });
  expect(growShape(made, 10, -5, image)).toMatchObject({ start: { x: 75, y: 40 }, end: { x: 135, y: 55 } });
  expect(growShape(made, -500, 0, image).end.x).toBe(76);
});

test("new styles reach Rust, and upright defaults are left out", () => {
  const curved = toVectorShape({ ...shape("arrow"), arrow: "curved", control: { x: 5, y: 6 }, shadow: true });
  expect(curved).toMatchObject({ kind: { Arrow: { curved: true } }, control: { x: 5, y: 6 }, shadow: true });
  expect(toVectorShape({ ...shape("arrow"), arrow: "tapered" }).arrow_style).toBe("Tapered");
  expect(toVectorShape(turned(30)).rotation_degrees).toBe(30);
  expect(Object.keys(toVectorShape(shape("arrow")))).not.toContain("shadow");
});

test("a shape that pokes past the edge does not jump when picked up", () => {
  // Turning a line can leave an end off the capture.
  const line = turnShape(shape("line", { x: 10, y: 10 }, { x: 90, y: 10 }), 90);
  expect(line.start.y).toBeLessThan(0);
  expect(moveShape(line, 0, 0, image)).toEqual(line);
  // It may come back in, but not go further out.
  expect(moveShape(line, 0, -5, image).start).toEqual(line.start);
  expect(moveShape(line, 0, 5, image).start.y).toBe(line.start.y + 5);
});

test("growing a turned box from the keyboard keeps its first corner put", () => {
  const before = turned(90);
  const corner = handlesOf(before).find((h) => h.handle === "nw")!.point;
  const grown = growShape(before, 20, 10, image);
  const after = handlesOf(grown).find((h) => h.handle === "nw")!.point;
  expect(after.x).toBeCloseTo(corner.x, 0);
  expect(after.y).toBeCloseTo(corner.y, 0);
  expect([Math.abs(grown.end.x - grown.start.x), Math.abs(grown.end.y - grown.start.y)]).toEqual([60, 30]);
});

test("a turned box can be moved to the capture's edges and no further", () => {
  // A quarter turn about (60, 50) shows it 20 wide and 40 tall.
  const left = extentOf(moveShape(turned(90), -500, 0, image));
  expect(left.x).toBeCloseTo(0);
  const top = extentOf(moveShape(turned(90), 0, -500, image));
  expect(top.y).toBeCloseTo(0);
  const far = extentOf(moveShape(turned(90), 500, 500, image));
  expect(far.x + far.width).toBeCloseTo(199);
  expect(far.y + far.height).toBeCloseTo(99);
});

test("the keyboard can draw on a capture only a few pixels across", () => {
  const tiny = { width: 8, height: 8 };
  expect(shapeInMiddle("box", { x: 3.5, y: 3.5 }, style, tiny, "k")).not.toBeNull();
  expect(shapeInMiddle("box", { x: 0, y: 0 }, style, { width: 1, height: 1 }, "k")).toBeNull();
});

test("the scene a project stores is the one Rust reads", () => {
  const image = { width: 800, height: 600 };
  const style = { color: "#F5245F", width: 4, opacity: 100, shadow: true, mode: "blur" as const, strength: 40, dim: 55, fontSize: 24, align: "center" as const, font: "serif" as const };
  const made = (kind: ShapeKind, id: string) => newShape(kind, { x: 10, y: 20 }, { x: 110, y: 80 }, style, image, id)!;
  const scene: Scene = {
    shapes: [
      { ...made("box", "s1"), rotation: 30 },
      { ...made("filledBox", "s2"), opacity: 50, hidden: true },
      made("ellipse", "s3"),
      made("line", "s4"),
      { ...newShape("arrow", { x: 10, y: 80 }, { x: 110, y: 80 }, { ...style, arrow: "curved" }, image, "s5")!, control: { x: 60, y: 10 } },
      newShape("arrow", { x: 10, y: 80 }, { x: 110, y: 20 }, { ...style, arrow: "tapered" }, image, "s6")!,
      made("redact", "s7"),
      made("highlighter", "s8"),
      made("spotlight", "s9"),
      pencilShape([{ x: 10, y: 20 }, { x: 60, y: 80 }, { x: 110, y: 20 }], style, image, "s10")!,
      { ...made("counter", "s11"), restart: true },
      { ...textShape({ x: 200, y: 100 }, { x: 400, y: 140 }, style, image, "s12"), text: "Grüße 日本 👋\nsecond line" }
    ],
    frame: { crop: { x: 5, y: 6, width: 700, height: 500 }, flipH: true, angle: 90, size: { width: 350, height: 490 } }
  };
  expect(scene).toEqual(sceneGolden);
});
