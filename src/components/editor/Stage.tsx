import { useRef } from "react";
import type { KeyboardEvent, PointerEvent, ReactNode } from "react";
import { boundsOf, cropEdges, drawOrder, extentOf, handlesOf, isStraight } from "../../lib/annotate";
import type { Point, Shape } from "../../lib/annotate";
import { regionOf, toSource, turnedSize } from "../../lib/frame";
import type { Frame, Rect } from "../../lib/frame";
import type { Guide } from "../../lib/snap";
import handle from "../../assets/annotate/handle.svg";
import type { LoadedCapture } from "./host";
import Drawing, { Dimming, turnedBy } from "./Marks";
import type { MarkData } from "./Marks";

export type Modifiers = { alt: boolean; shift: boolean };

/** How far above a box or ellipse its turning handle stands, in screen pixels. */
export const ROTATE_GAP = 24;

export default function Stage({
  capture, scale, frame, crop, shapes, selected, guides, drawing, numbers, bitmaps, children,
  onDown, onMove, onUp, onCancel, onEnter, onDouble
}: {
  capture: LoadedCapture;
  scale: number;
  /** How the picture is cut and turned as shown. */
  frame: Frame;
  /** The rectangle being chosen, while cropping. */
  crop?: Rect;
  shapes: Shape[];
  selected: Shape | undefined;
  guides: Guide[];
  drawing: boolean;
  /** The text being typed, laid over the capture. */
  children?: ReactNode;
  onDown: (point: Point, modifiers: Modifiers) => void;
  onMove: (point: Point, modifiers: Modifiers) => void;
  onUp: (point: Point, modifiers: Modifiers) => void;
  onCancel: () => void;
  /** Enter on the focused canvas. */
  onEnter: () => void;
  onDouble: (point: Point) => void;
} & MarkData) {
  const picture = useRef<HTMLDivElement>(null);
  const turned = turnedSize(frame, capture);
  const region = regionOf(frame, capture);
  // Pixel (x, y) of the capture has its centre at x + 0.5 on the sheet.
  const pointOf = (event: { clientX: number; clientY: number }) => {
    // The picture's box is never itself turned, so its corner is reliable.
    const box = picture.current!.getBoundingClientRect();
    const source = toSource(
      (event.clientX - box.left) / scale - turned.width / 2,
      (event.clientY - box.top) / scale - turned.height / 2,
      frame, capture
    );
    return { x: source.x - 0.5, y: source.y - 0.5 };
  };
  const held = (event: PointerEvent) => ({ alt: event.altKey, shift: event.shiftKey });
  const size = { width: capture.width * scale, height: capture.height * scale };
  const viewBox = `0 0 ${capture.width} ${capture.height}`;
  const px = 1 / scale;
  const shown = selected && !selected.hidden ? selected : undefined;
  const handles = shown ? handlesOf(shown, ROTATE_GAP * px) : [];
  const turner = handles.find((item) => item.handle === "rotate");
  const top = handles.find((item) => item.handle === "n");
  const visible = drawOrder(shapes.filter((shape) => !shape.hidden));
  const data = { capture, numbers, bitmaps };
  const draw = (wanted: (shape: Shape) => boolean) =>
    visible.filter(wanted).map((shape) => <Drawing key={shape.id} shape={shape} {...data} />);
  // Layers that sit under the pointer's surface, so each can blend on its own.
  const layer = (name: string, kind: Shape["kind"]) => (
    <svg className={name} viewBox={viewBox} aria-hidden="true" {...size}>
      <g transform="translate(0.5 0.5)">{draw((shape) => shape.kind === kind)}</g>
    </svg>
  );

  const flip = `scale(${frame.flipH ? -1 : 1}, ${frame.flipV ? -1 : 1})`;
  const cropHandles = crop ? handlesOf(cropEdges(crop)) : [];

  return (
    <div
      ref={picture}
      className="annotate-stage"
      style={{ width: turned.width * scale, height: turned.height * scale }}
      role="group"
      aria-label="Canvas"
      tabIndex={0}
      onKeyDown={(event: KeyboardEvent) => {
        if (event.key !== "Enter" || event.target !== event.currentTarget) return;
        event.preventDefault();
        onEnter();
      }}
    >
      <div
        className="annotate-window"
        style={{
          width: region.width * scale,
          height: region.height * scale,
          left: ((turned.width - region.width) * scale) / 2,
          top: ((turned.height - region.height) * scale) / 2,
          transform: `rotate(${frame.angle}deg) ${flip}`,
          overflow: frame.crop ? "hidden" : "visible"
        }}
      >
      <div className="annotate-sheet" style={{ ...size, left: -region.x * scale, top: -region.y * scale }}>
      <img src={capture.url} alt="Capture being annotated" draggable={false} {...size} />
      {layer("annotate-redactions", "redact")}
      {layer("annotate-highlights", "highlighter")}
      <svg
        data-testid="annotate-surface"
        className={drawing ? "is-drawing" : undefined}
        viewBox={viewBox}
        {...size}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture?.(event.pointerId);
          onDown(pointOf(event), held(event));
        }}
        onPointerMove={(event) => onMove(pointOf(event), held(event))}
        onPointerUp={(event) => onUp(pointOf(event), held(event))}
        onPointerCancel={onCancel}
        onDoubleClick={(event) => onDouble(pointOf(event))}
      >
        <g transform="translate(0.5 0.5)">
          <Dimming spotlights={visible.filter((shape) => shape.kind === "spotlight")} capture={capture} />
          {draw((shape) => shape.kind !== "redact" && shape.kind !== "highlighter")}
          {shown && (
            <g aria-hidden="true">
              {!isStraight(shown.kind) && (
                <rect fill="none" stroke="#2F6BF2" strokeWidth={px} transform={turnedBy(shown)}
                  {...(handles.length > 0 ? boundsOf(shown) : extentOf(shown))} />
              )}
              {turner && top && (
                <line stroke="#2F6BF2" strokeWidth={px} x1={top.point.x} y1={top.point.y} x2={turner.point.x} y2={turner.point.y} />
              )}
              {handles.map((item) => (
                <image key={item.handle} data-handle={item.handle} href={handle} x={item.point.x - 5 * px} y={item.point.y - 5 * px} width={10 * px} height={10 * px} />
              ))}
            </g>
          )}
          {guides.map((guide) => guide.axis === "x"
            ? <line key={`x${guide.at}`} data-guide="x" className="annotate-guide" strokeWidth={px} x1={guide.at} x2={guide.at} y1={-0.5} y2={capture.height - 0.5} />
            : <line key={`y${guide.at}`} data-guide="y" className="annotate-guide" strokeWidth={px} x1={-0.5} x2={capture.width - 0.5} y1={guide.at} y2={guide.at} />)}
          {crop && (
            <g aria-hidden="true">
              <path fill="#000" fillOpacity={0.45} fillRule="evenodd"
                d={`M-0.5 -0.5h${capture.width}v${capture.height}h${-capture.width}z M${crop.x - 0.5} ${crop.y - 0.5}h${crop.width}v${crop.height}h${-crop.width}z`} />
              <rect fill="none" stroke="#FFF" strokeWidth={2 * px} x={crop.x - 0.5} y={crop.y - 0.5} width={crop.width} height={crop.height} />
              {cropHandles.map((item) => (
                // Kept inside the capture, so a handle on its edge is whole.
                <rect key={item.handle} data-handle={item.handle} fill="#FFF" stroke="#2F6BF2" strokeWidth={px}
                  x={Math.min(Math.max(item.point.x - 5 * px, -0.5), capture.width - 0.5 - 10 * px)}
                  y={Math.min(Math.max(item.point.y - 5 * px, -0.5), capture.height - 0.5 - 10 * px)}
                  width={10 * px} height={10 * px} />
              ))}
            </g>
          )}
        </g>
      </svg>
      {children}
      </div>
      </div>
    </div>
  );
}
