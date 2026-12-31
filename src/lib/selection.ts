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

/** The smallest side that can be captured. */
export const MIN_SIDE = 3;

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

const within = (value: number, min: number, max: number) => Math.min(Math.max(value, min), max);

/** The rectangle from a fixed corner to the pointer, in image pixels. */
export function dragRect(anchor: Point, to: Point, image: Size, ratio: number | null): Selection {
  const right = to.x >= anchor.x;
  const down = to.y >= anchor.y;
  const roomX = right ? image.width - anchor.x : anchor.x;
  const roomY = down ? image.height - anchor.y : anchor.y;
  let width = Math.abs(to.x - anchor.x);
  let height = Math.abs(to.y - anchor.y);
  if (ratio === null) {
    width = Math.min(width, roomX);
    height = Math.min(height, roomY);
  } else {
    if (width >= height * ratio) height = width / ratio;
    else width = height * ratio;
    const scale = Math.min(1, width > 0 ? roomX / width : 1, height > 0 ? roomY / height : 1);
    width *= scale;
    height *= scale;
  }
  width = Math.round(width);
  height = Math.round(height);
  return { x: right ? anchor.x : anchor.x - width, y: down ? anchor.y : anchor.y - height, width, height };
}

export function resizeRect(rect: Selection, handle: Handle, to: Point, image: Size, ratio: number | null): Selection {
  const west = handle.includes("w");
  const north = handle.includes("n");
  const anchor = { x: west ? rect.x + rect.width : rect.x, y: north ? rect.y + rect.height : rect.y };
  if (handle.length === 2) return dragRect(anchor, to, image, ratio);
  const sideways = handle === "e" || handle === "w";
  if (ratio === null) {
    const end = sideways ? { x: to.x, y: rect.y + rect.height } : { x: rect.x + rect.width, y: to.y };
    return dragRect(anchor, end, image, null);
  }
  // One side follows the pointer; the other grows around the middle.
  const room = sideways
    ? (west ? anchor.x : image.width - anchor.x)
    : (north ? anchor.y : image.height - anchor.y);
  const pulled = Math.min(Math.abs(sideways ? to.x - anchor.x : to.y - anchor.y), room);
  const width = Math.round(Math.min(sideways ? pulled : pulled * ratio, image.width, image.height * ratio));
  const height = Math.round(width / ratio);
  const forward = sideways ? to.x >= anchor.x : to.y >= anchor.y;
  return sideways
    ? {
        x: forward ? anchor.x : anchor.x - width,
        y: within(Math.round(rect.y + (rect.height - height) / 2), 0, image.height - height),
        width,
        height
      }
    : {
        x: within(Math.round(rect.x + (rect.width - width) / 2), 0, image.width - width),
        y: forward ? anchor.y : anchor.y - height,
        width,
        height
      };
}

export function moveRect(rect: Selection, dx: number, dy: number, image: Size): Selection {
  return {
    ...rect,
    x: within(rect.x + dx, 0, image.width - rect.width),
    y: within(rect.y + dy, 0, image.height - rect.height)
  };
}

/** Set one side to a typed value, keeping the lock and staying on the image. */
export function sizeRect(rect: Selection, side: "width" | "height", value: number, image: Size, ratio: number | null): Selection {
  let width = side === "width" ? within(Math.round(value), MIN_SIDE, image.width) : rect.width;
  let height = side === "height" ? within(Math.round(value), MIN_SIDE, image.height) : rect.height;
  if (ratio !== null) {
    const wanted = side === "width" ? width : height * ratio;
    width = Math.round(Math.min(wanted, image.width, image.height * ratio));
    height = Math.round(width / ratio);
  }
  return { x: Math.min(rect.x, image.width - width), y: Math.min(rect.y, image.height - height), width, height };
}

/** Arrow keys move the selection; with `resize`, they change its size. */
export function nudgeRect(
  rect: Selection, key: string, step: number, resize: boolean, image: Size, ratio: number | null
): Selection {
  const dx = key === "ArrowLeft" ? -step : key === "ArrowRight" ? step : 0;
  const dy = key === "ArrowUp" ? -step : key === "ArrowDown" ? step : 0;
  if (!resize) return moveRect(rect, dx, dy, image);
  return dx !== 0
    ? sizeRect(rect, "width", rect.width + dx, image, ratio)
    : sizeRect(rect, "height", rect.height + dy, image, ratio);
}

/** Where a selection made from the keyboard begins: the middle half. */
export function centredRect(image: Size, ratio: number | null): Selection {
  let width = image.width / 2;
  let height = ratio === null ? image.height / 2 : width / ratio;
  if (height > image.height / 2) {
    height = image.height / 2;
    width = height * (ratio as number);
  }
  return {
    x: Math.round((image.width - width) / 2),
    y: Math.round((image.height - height) / 2),
    width: Math.round(width),
    height: Math.round(height)
  };
}

/** The image pixel under a point of the displayed image. */
export function toImagePoint(at: Point, shown: Size, image: Size): Point {
  return {
    x: within(Math.round(at.x * (image.width / shown.width)), 0, image.width),
    y: within(Math.round(at.y * (image.height / shown.height)), 0, image.height)
  };
}
