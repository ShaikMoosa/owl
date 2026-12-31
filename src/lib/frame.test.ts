import { applyAspect, NO_FRAME, regionOf, toSource, turnedSize } from "./frame";

const capture = { width: 400, height: 300 };

test("an untouched capture is its own frame", () => {
  expect(regionOf(NO_FRAME, capture)).toEqual({ x: 0, y: 0, width: 400, height: 300 });
  expect(turnedSize(NO_FRAME, capture)).toEqual(capture);
  expect(toSource(-200, -150, NO_FRAME, capture)).toEqual({ x: 0, y: 0 });
});

test("a quarter turn swaps the sides and points map back", () => {
  const frame = { angle: 90 };
  expect(turnedSize(frame, capture)).toEqual({ width: 300, height: 400 });
  // Turned clockwise, the capture's top left is shown at the top right.
  const back = toSource(150, -200, frame, capture);
  expect([back.x, back.y].map(Math.round)).toEqual([0, 0]);
});

test("flips and crops map back too", () => {
  const frame = { angle: 0, flipH: true, crop: { x: 100, y: 50, width: 200, height: 100 } };
  // The picture's left edge is the crop's right edge.
  expect(toSource(-100, -50, frame, capture)).toEqual({ x: 300, y: 50 });
});

test("a free turn needs a bigger picture", () => {
  const turned = turnedSize({ angle: 45 }, { width: 100, height: 100 });
  expect(turned).toEqual({ width: 142, height: 142 });
});

test("an aspect ratio is fitted inside what was chosen", () => {
  const rect = { x: 0, y: 0, width: 400, height: 300 };
  expect(applyAspect(rect, 1)).toEqual({ x: 50, y: 0, width: 300, height: 300 });
  expect(applyAspect(rect, 16 / 9)).toEqual({ x: 0, y: 38, width: 400, height: 225 });
});
