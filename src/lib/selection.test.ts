import { describe, expect, it } from "vitest";
import { toImageRect } from "./selection";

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
