/**
 * How the finished picture is cut and turned (SMO-386). Shapes stay in capture
 * pixels; `owl-core`'s `apply_frame` does the same to the drawn image: crop,
 * then flip, then turn clockwise, then resize.
 */
import type { Point, Size } from "./annotate";

export type Rect = { x: number; y: number; width: number; height: number };
export type Frame = { crop?: Rect; flipH?: boolean; flipV?: boolean; angle: number; size?: Size };

/** `owl-core`'s `MAX_FRAMED_PIXELS`: the most an exported picture may hold. */
export const MAX_FRAMED_PIXELS = 100_000_000;

export const NO_FRAME: Frame = { angle: 0 };

/** The part of the capture that is kept. */
export const regionOf = (frame: Frame, capture: Size): Rect =>
  frame.crop ?? { x: 0, y: 0, width: capture.width, height: capture.height };

/** The size of the picture once turned, before any resize. */
export function turnedSize(frame: Frame, capture: Size): Size {
  const { width, height } = regionOf(frame, capture);
  if (frame.angle % 180 === 0) return { width, height };
  if (frame.angle % 90 === 0) return { width: height, height: width };
  const radians = (frame.angle * Math.PI) / 180;
  const [cos, sin] = [Math.abs(Math.cos(radians)), Math.abs(Math.sin(radians))];
  return { width: Math.ceil(width * cos + height * sin), height: Math.ceil(width * sin + height * cos) };
}

export const outputSize = (frame: Frame, capture: Size) => frame.size ?? turnedSize(frame, capture);

/** A free turn makes its full square before any resize, so both are counted. */
export const tooLarge = (frame: Frame, capture: Size) =>
  [turnedSize(frame, capture), outputSize(frame, capture)]
    .some(({ width, height }) => width * height > MAX_FRAMED_PIXELS);

/** The capture point shown `dx, dy` capture pixels from the middle of the picture. */
export function toSource(dx: number, dy: number, frame: Frame, capture: Size): Point {
  const region = regionOf(frame, capture);
  const radians = (-frame.angle * Math.PI) / 180;
  const [cos, sin] = [Math.cos(radians), Math.sin(radians)];
  const x = (dx * cos - dy * sin) * (frame.flipH ? -1 : 1);
  const y = (dx * sin + dy * cos) * (frame.flipV ? -1 : 1);
  return { x: region.x + region.width / 2 + x, y: region.y + region.height / 2 + y };
}

/** A turn in (-180, 180], whole degrees. */
export function turnOf(degrees: number): number {
  const turn = ((Math.round(degrees) % 360) + 360) % 360;
  return turn > 180 ? turn - 360 : turn;
}

/** The largest rectangle of `ratio` (width over height) in the middle of `rect`. */
export function applyAspect(rect: Rect, ratio: number): Rect {
  const width = Math.round(Math.min(rect.width, rect.height * ratio));
  const height = Math.round(Math.min(rect.height, rect.width / ratio));
  return {
    x: rect.x + Math.round((rect.width - width) / 2),
    y: rect.y + Math.round((rect.height - height) / 2),
    width,
    height
  };
}

/** The top and bottom handles, and the right edge for the keyboard. */
export type Side = "n" | "s" | "e";

/**
 * `rect` after one side was dragged, brought back to `ratio`: the other sides
 * move about their middle, and all of it stays on the capture.
 */
export function fromSide(rect: Rect, side: Side, ratio: number, image: Size): Rect {
  const across = side === "e";
  const wanted = across ? { width: rect.width, height: rect.width / ratio } : { width: rect.height * ratio, height: rect.height };
  // The dragged side's direction has only the room beyond the opposite side.
  const roomX = side === "e" ? image.width - rect.x : image.width;
  const roomY = side === "s" ? image.height - rect.y : side === "n" ? rect.y + rect.height : image.height;
  const scale = Math.min(1, roomX / wanted.width, roomY / wanted.height);
  const width = Math.max(1, Math.round(wanted.width * scale));
  const height = Math.max(1, Math.round(wanted.height * scale));
  const middled = (start: number, was: number, now: number, limit: number) =>
    Math.min(Math.max(Math.round(start + (was - now) / 2), 0), limit - now);
  return {
    x: side === "e" ? rect.x : middled(rect.x, rect.width, width, image.width),
    y: side === "s" ? rect.y : side === "n" ? rect.y + rect.height - height : middled(rect.y, rect.height, height, image.height),
    width,
    height
  };
}
