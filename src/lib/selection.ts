import type { Selection } from "./bridge";

type Point = { x: number; y: number };
type Size = { width: number; height: number };

/** Map a drag on the displayed image (CSS pixels) to image pixels. */
export function toImageRect(from: Point, to: Point, shown: Size, image: Size): Selection {
  const scaleX = image.width / shown.width;
  const scaleY = image.height / shown.height;
  const clamp = (value: number, max: number) => Math.min(Math.max(value, 0), max);
  const left = clamp(Math.round(Math.min(from.x, to.x) * scaleX), image.width);
  const top = clamp(Math.round(Math.min(from.y, to.y) * scaleY), image.height);
  const right = clamp(Math.round(Math.max(from.x, to.x) * scaleX), image.width);
  const bottom = clamp(Math.round(Math.max(from.y, to.y) * scaleY), image.height);
  return { x: left, y: top, width: right - left, height: bottom - top };
}
