import { snapExtent, snapPoint, snapTargets } from "./snap";
import type { Shape } from "./annotate";

const image = { width: 201, height: 101 };
const other: Shape = { id: "o", kind: "box", color: "#F5245F", width: 4, opacity: 100, start: { x: 40, y: 20 }, end: { x: 80, y: 60 } };
const targets = snapTargets([other], null, image);

test("a point close to another shape's edge lands on it, and says where", () => {
  expect(snapPoint({ x: 43, y: 90 }, targets, 4)).toEqual({ point: { x: 40, y: 90 }, guides: [{ axis: "x", at: 40 }] });
});

test("a point far from everything stays put", () => {
  expect(snapPoint({ x: 130, y: 80 }, targets, 4)).toEqual({ point: { x: 130, y: 80 }, guides: [] });
});

test("a moving shape lines up by whichever edge or centre is nearest", () => {
  const moving = { x: 120, y: 48, width: 30, height: 6 };
  // Its centre line, y 51, is one off the middle of the capture.
  expect(snapExtent(moving, targets, 4)).toEqual({ dx: 0, dy: -1, guides: [{ axis: "y", at: 50 }] });
});

test("a shape does not snap to itself or to a hidden one", () => {
  expect(snapTargets([other], "o", image)).toEqual({ x: [0, 100, 200], y: [0, 50, 100] });
  expect(snapTargets([{ ...other, hidden: true }], null, image).x).toEqual([0, 100, 200]);
});
