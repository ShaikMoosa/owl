import { useRef } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import { arrowHeadPoints, boundsOf, centreOf, controlOf, cornerRadius, handlesOf, isStraight, taperedPoints } from "../../lib/annotate";
import type { Point, Shape } from "../../lib/annotate";
import type { Guide } from "../../lib/snap";
import handle from "../../assets/annotate/handle.svg";
import type { LoadedCapture } from "./host";

export type Modifiers = { alt: boolean; shift: boolean };

/** How far above a box or ellipse its turning handle stands, in screen pixels. */
export const ROTATE_GAP = 24;

const at = ({ x, y }: Point) => `${x} ${y}`;

/** The geometry of one shape as SVG, matching what Rust will draw. */
function Mark({ shape }: { shape: Shape }) {
  const b = boundsOf(shape);
  const line = {
    fill: "none",
    stroke: shape.color,
    strokeWidth: shape.width,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const
  };
  const common = { "data-shape": shape.id, opacity: shape.opacity / 100 };
  switch (shape.kind) {
    case "box":
      return <rect {...common} {...line} strokeLinejoin="miter" x={b.x} y={b.y} width={b.width} height={b.height} rx={cornerRadius(shape)} />;
    case "filledBox":
      // Rust fills the first and last pixels whole, half a pixel past their centres.
      return <rect {...common} fill={shape.color} x={b.x - 0.5} y={b.y - 0.5} width={b.width + 1} height={b.height + 1} rx={cornerRadius(shape)} />;
    case "ellipse":
      return <ellipse {...common} {...line} cx={b.x + b.width / 2} cy={b.y + b.height / 2} rx={Math.max(b.width / 2, 1)} ry={Math.max(b.height / 2, 1)} />;
    case "line":
      return <line {...common} {...line} x1={shape.start.x} y1={shape.start.y} x2={shape.end.x} y2={shape.end.y} />;
    case "arrow": {
      const { start, end, width } = shape;
      if (shape.arrow === "tapered") {
        return <polygon {...common} fill={shape.color} points={taperedPoints(start, end, width).map(at).join(" ")} />;
      }
      const curved = shape.arrow === "curved";
      const control = curved ? controlOf(shape) : null;
      // A head points the way the line arrives at it.
      const head = (from: Point, tip: Point) => {
        const [left, right] = arrowHeadPoints(from, tip, width);
        return `M${at(left)}L${at(tip)}L${at(right)}`;
      };
      const shaft = control ? `M${at(start)}Q${at(control)} ${at(end)}` : `M${at(start)}L${at(end)}`;
      const back = shape.arrow === "double" ? head(end, start) : "";
      return <path {...common} {...line} d={`${shaft}${head(control ?? start, end)}${back}`} />;
    }
  }
}

const turnedBy = (shape: Shape) => {
  if (isStraight(shape.kind) || !shape.rotation) return undefined;
  const centre = centreOf(shape);
  return `rotate(${shape.rotation} ${centre.x} ${centre.y})`;
};

/** A shape with its turn and shadow. The shadow sits outside the turn, so it always falls downwards. */
function Drawing({ shape, capture }: { shape: Shape; capture: LoadedCapture }) {
  const mark = <g transform={turnedBy(shape)}><Mark shape={shape} /></g>;
  if (!shape.shadow) return mark;
  const id = `annotate-shadow-${shape.id}`;
  const drop = Math.max(Math.round(shape.width * 0.75), 2);
  const blur = Math.min(Math.max(shape.width, 2), 32);
  return (
    <g filter={`url(#${id})`}>
      <filter id={id} filterUnits="userSpaceOnUse" x={-100} y={-100} width={capture.width + 200} height={capture.height + 200}>
        <feDropShadow dx={0} dy={drop} stdDeviation={blur * 0.6} floodColor="#000" floodOpacity={0.35} />
      </filter>
      {mark}
    </g>
  );
}

export default function Stage({ capture, scale, shapes, selected, guides, drawing, onDown, onMove, onUp, onCancel, onEnter }: {
  capture: LoadedCapture;
  scale: number;
  shapes: Shape[];
  selected: Shape | undefined;
  guides: Guide[];
  drawing: boolean;
  onDown: (point: Point, modifiers: Modifiers) => void;
  onMove: (point: Point, modifiers: Modifiers) => void;
  onUp: (point: Point, modifiers: Modifiers) => void;
  onCancel: () => void;
  /** Enter on the focused canvas. */
  onEnter: () => void;
}) {
  const surface = useRef<SVGSVGElement>(null);
  // Pixel (x, y) of the capture has its centre at x + 0.5 on the surface.
  const pointOf = (event: PointerEvent) => {
    const box = surface.current!.getBoundingClientRect();
    return { x: (event.clientX - box.left) / scale - 0.5, y: (event.clientY - box.top) / scale - 0.5 };
  };
  const held = (event: PointerEvent) => ({ alt: event.altKey, shift: event.shiftKey });
  const size = { width: capture.width * scale, height: capture.height * scale };
  const px = 1 / scale;
  const shown = selected && !selected.hidden ? selected : undefined;
  const handles = shown ? handlesOf(shown, ROTATE_GAP * px) : [];
  const turner = handles.find((item) => item.handle === "rotate");
  const top = handles.find((item) => item.handle === "n");

  return (
    <div
      className="annotate-stage"
      style={size}
      role="group"
      aria-label="Canvas"
      tabIndex={0}
      onKeyDown={(event: KeyboardEvent) => {
        if (event.key !== "Enter") return;
        event.preventDefault();
        onEnter();
      }}
    >
      <img src={capture.url} alt="Capture being annotated" draggable={false} {...size} />
      <svg
        ref={surface}
        data-testid="annotate-surface"
        className={drawing ? "is-drawing" : undefined}
        viewBox={`0 0 ${capture.width} ${capture.height}`}
        {...size}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.currentTarget.setPointerCapture?.(event.pointerId);
          onDown(pointOf(event), held(event));
        }}
        onPointerMove={(event) => onMove(pointOf(event), held(event))}
        onPointerUp={(event) => onUp(pointOf(event), held(event))}
        onPointerCancel={onCancel}
      >
        <g transform="translate(0.5 0.5)">
          {shapes.filter((shape) => !shape.hidden).map((shape) => <Drawing key={shape.id} shape={shape} capture={capture} />)}
          {shown && (
            <g aria-hidden="true">
              {!isStraight(shown.kind) && (
                <rect fill="none" stroke="#2F6BF2" strokeWidth={px} transform={turnedBy(shown)} {...boundsOf(shown)} />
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
    </div>
  );
}
