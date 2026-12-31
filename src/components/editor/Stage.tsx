import { useRef } from "react";
import type { PointerEvent } from "react";
import { arrowHeadPoints, boundsOf, cornerRadius, handlesOf } from "../../lib/annotate";
import type { Point, Shape } from "../../lib/annotate";
import handle from "../../assets/annotate/handle.svg";
import type { LoadedCapture } from "./host";

/** One shape as SVG, matching what Rust will draw into the image. */
function Drawing({ shape }: { shape: Shape }) {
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
      const [left, right] = arrowHeadPoints(shape.start, shape.end, shape.width);
      const tip = `${shape.end.x} ${shape.end.y}`;
      return <path {...common} {...line} d={`M${shape.start.x} ${shape.start.y}L${tip}M${left.x} ${left.y}L${tip}L${right.x} ${right.y}`} />;
    }
  }
}

export default function Stage({ capture, scale, shapes, selected, drawing, onDown, onMove, onUp, onCancel }: {
  capture: LoadedCapture;
  scale: number;
  shapes: Shape[];
  selected: Shape | undefined;
  drawing: boolean;
  onDown: (point: Point) => void;
  onMove: (point: Point) => void;
  onUp: (point: Point) => void;
  onCancel: () => void;
}) {
  const surface = useRef<SVGSVGElement>(null);
  // Pixel (x, y) of the capture has its centre at x + 0.5 on the surface.
  const pointOf = (event: PointerEvent) => {
    const box = surface.current!.getBoundingClientRect();
    return { x: (event.clientX - box.left) / scale - 0.5, y: (event.clientY - box.top) / scale - 0.5 };
  };
  const size = { width: capture.width * scale, height: capture.height * scale };
  const px = 1 / scale;
  const bounds = selected && boundsOf(selected);

  return (
    <div className="annotate-stage" style={size}>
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
          onDown(pointOf(event));
        }}
        onPointerMove={(event) => onMove(pointOf(event))}
        onPointerUp={(event) => onUp(pointOf(event))}
        onPointerCancel={onCancel}
      >
        <g transform="translate(0.5 0.5)">
          {shapes.map((shape) => <Drawing key={shape.id} shape={shape} />)}
          {selected && bounds && (
            <g aria-hidden="true">
              {selected.kind !== "line" && selected.kind !== "arrow" && (
                <rect fill="none" stroke="#2F6BF2" strokeWidth={px} {...bounds} />
              )}
              {handlesOf(selected).map((item) => (
                <image key={item.handle} href={handle} x={item.point.x - 5 * px} y={item.point.y - 5 * px} width={10 * px} height={10 * px} />
              ))}
            </g>
          )}
        </g>
      </svg>
    </div>
  );
}
