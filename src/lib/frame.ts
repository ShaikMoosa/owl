/**
 * How the finished picture is cut and turned (SMO-386). Shapes stay in capture
 * pixels; `owl-core`'s `apply_frame` does the same to the drawn image: crop,
 * then flip, then turn clockwise, then resize.
 */
import type { Point, Size } from "./annotate";

export type Rect = { x: number; y: number; width: number; height: number };
export type Frame = { crop?: Rect; flipH?: boolean; flipV?: boolean; angle: number; size?: Size };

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
