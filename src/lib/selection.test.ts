import { describe, expect, it } from "vitest";
import { MIN_SIDE, centredRect, dragRect, moveRect, nudgeRect, resizeRect, sizeRect, toImageRect } from "./selection";

describe("toImageRect", () => {
  const image = { width: 1920, height: 1080 };

  it("maps CSS pixels to physical pixels at 150% scaling", () => {
    expect(toImageRect({ x: 10, y: 20 }, { x: 110, y: 70 }, { width: 1280, height: 720 }, image))
      .toEqual({ x: 15, y: 30, width: 150, height: 75 });
  });

  it("accepts a drag in any direction and stays inside the image", () => {
    expect(toImageRect({ x: 1300, y: 50 }, { x: -5, y: 10 }, { width: 1280, height: 720 }, image))
      .toEqual({ x: 0, y: 15, width: 1920, height: 60 });
  });
});

describe("adjusting a selection", () => {
  const image = { width: 1000, height: 600 };
  const rect = { x: 100, y: 100, width: 200, height: 100 };

  it("keeps a locked ratio and stops at the edge of the image", () => {
    expect(dragRect({ x: 100, y: 100 }, { x: 300, y: 120 }, image, 1)).toEqual({ x: 100, y: 100, width: 200, height: 200 });
    expect(dragRect({ x: 900, y: 500 }, { x: 990, y: 520 }, image, 2)).toEqual({ x: 900, y: 500, width: 90, height: 45 });
    expect(dragRect({ x: 900, y: 500 }, { x: 1200, y: 900 }, image, 1)).toEqual({ x: 900, y: 500, width: 100, height: 100 });
    expect(dragRect({ x: 100, y: 100 }, { x: -50, y: 40 }, image, null)).toEqual({ x: 0, y: 40, width: 100, height: 60 });
  });

  it("resizes from each handle, past the other side if dragged there", () => {
    expect(resizeRect(rect, "se", { x: 400, y: 300 }, image, null)).toEqual({ x: 100, y: 100, width: 300, height: 200 });
    expect(resizeRect(rect, "nw", { x: 50, y: 50 }, image, null)).toEqual({ x: 50, y: 50, width: 250, height: 150 });
    expect(resizeRect(rect, "e", { x: 350, y: 999 }, image, null)).toEqual({ x: 100, y: 100, width: 250, height: 100 });
    expect(resizeRect(rect, "n", { x: 0, y: 250 }, image, null)).toEqual({ x: 100, y: 200, width: 200, height: 50 });
    // With a lock, an edge handle grows the other side around the middle.
    expect(resizeRect(rect, "e", { x: 500, y: 0 }, image, 2)).toEqual({ x: 100, y: 50, width: 400, height: 200 });
  });

  it("moves and nudges without leaving the image", () => {
    expect(moveRect(rect, -500, 900, image)).toEqual({ x: 0, y: 500, width: 200, height: 100 });
    expect(nudgeRect(rect, "ArrowRight", 10, false, image, null)).toEqual({ ...rect, x: 110 });
    expect(nudgeRect(rect, "ArrowDown", 1, true, image, null)).toEqual({ ...rect, height: 101 });
    expect(nudgeRect(rect, "ArrowLeft", 900, true, image, null)).toEqual({ ...rect, width: MIN_SIDE });
  });

  it("takes a typed size, moving the selection back if it would not fit", () => {
    expect(sizeRect(rect, "width", 5000, image, null)).toEqual({ x: 0, y: 100, width: 1000, height: 100 });
    expect(sizeRect(rect, "height", 500, image, null)).toEqual({ x: 100, y: 100, width: 200, height: 500 });
    expect(sizeRect(rect, "width", 400, image, 4)).toEqual({ x: 100, y: 100, width: 400, height: 100 });
    expect(sizeRect(rect, "width", 900, image, 1)).toEqual({ x: 100, y: 0, width: 600, height: 600 });
  });

  it("starts in the middle for the keyboard", () => {
    expect(centredRect(image, null)).toEqual({ x: 250, y: 150, width: 500, height: 300 });
    expect(centredRect(image, 1)).toEqual({ x: 350, y: 150, width: 300, height: 300 });
  });
});
