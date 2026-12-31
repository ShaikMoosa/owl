import { useRef } from "react";
import type { KeyboardEvent, PointerEvent, ReactNode } from "react";
import { boundsOf, drawOrder, extentOf, handlesOf, isStraight } from "../../lib/annotate";
import type { Point, Shape } from "../../lib/annotate";
import type { Guide } from "../../lib/snap";
import handle from "../../assets/annotate/handle.svg";
import type { LoadedCapture } from "./host";
import Drawing, { Dimming, turnedBy } from "./Marks";
import type { MarkData } from "./Marks";

export type Modifiers = { alt: boolean; shift: boolean };

/** How far above a box or ellipse its turning handle stands, in screen pixels. */
export const ROTATE_GAP = 24;

export default function Stage({
  capture, scale, shapes, selected, guides, drawing, numbers, bitmaps, children,
  onDown, onMove, onUp, onCancel, onEnter, onDouble
}: {
  capture: LoadedCapture;
  scale: number;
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
  const surface = useRef<SVGSVGElement>(null);
  // Pixel (x, y) of the capture has its centre at x + 0.5 on the surface.
  const pointOf = (event: { clientX: number; clientY: number }) => {
    const box = surface.current!.getBoundingClientRect();
    return { x: (event.clientX - box.left) / scale - 0.5, y: (event.clientY - box.top) / scale - 0.5 };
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

  return (
    <div
      className="annotate-stage"
      style={size}
      role="group"
      aria-label="Canvas"
      tabIndex={0}
      onKeyDown={(event: KeyboardEvent) => {
        if (event.key !== "Enter" || event.target !== event.currentTarget) return;
        event.preventDefault();
        onEnter();
      }}
    >
      <img src={capture.url} alt="Capture being annotated" draggable={false} {...size} />
      {layer("annotate-redactions", "redact")}
      {layer("annotate-highlights", "highlighter")}
      <svg
        ref={surface}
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
        </g>
      </svg>
      {children}
    </div>
  );
}
