import { memo } from "react";
import {
  arrowHeadPoints, boundsOf, centreOf, controlOf, cornerRadius, canTurn, opacityOf, taperedPoints
} from "../../lib/annotate";
import type { Point, Shape } from "../../lib/annotate";
import { cellGrey, cellSize, PERIOD } from "../../lib/redaction";
import { counterRadius, digitStrokes } from "../../lib/strokes";
import type { TextBitmap } from "../../lib/textBitmap";
import type { LoadedCapture } from "./host";

const at = ({ x, y }: Point) => `${x} ${y}`;
const list = (points: Point[]) => points.map(at).join(" ");

/** The pixels an area mark covers, edges included, as Rust counts them. */
export function areaOf(shape: Shape) {
  const b = boundsOf(shape);
  return { x: b.x - 0.5, y: b.y - 0.5, width: b.width + 1, height: b.height + 1 };
}

const cells = Array.from({ length: PERIOD * PERIOD }, (_, i) => [i % PERIOD, Math.floor(i / PERIOD)]);

/** The mosaic of a redaction, opaque so what it covers cannot be seen here either. */
const Redaction = memo(function Redaction({ shape }: { shape: Shape }) {
  const mode = shape.mode ?? "pixelate";
  const area = areaOf(shape);
  if (mode === "solid") return <rect data-shape={shape.id} fill="#000" {...area} />;
  const cell = cellSize(mode, shape.strength ?? 70);
  const tile = cell * PERIOD;
  const pattern = `annotate-cells-${shape.id}`;
  return (
    <g data-shape={shape.id} data-mode={mode}>
      <pattern id={pattern} patternUnits="userSpaceOnUse" x={area.x} y={area.y} width={tile} height={tile}>
        {cells.map(([column, row]) => {
          const grey = cellGrey(column, row);
          return (
            <rect key={`${column}-${row}`} shapeRendering="crispEdges" fill={`rgb(${grey} ${grey} ${grey})`}
              x={column * cell} y={row * cell} width={cell} height={cell} />
          );
        })}
      </pattern>
      <rect fill={`url(#${pattern})`} {...area} />
      {mode === "blur" && (
        // A nested svg clips the soft edges to the covered area.
        <svg {...area} viewBox={`${area.x} ${area.y} ${area.width} ${area.height}`}>
          <filter id={`${pattern}-blur`}><feGaussianBlur stdDeviation={cell / 2} /></filter>
          <rect fill={`url(#${pattern})`} filter={`url(#${pattern}-blur)`} {...area} />
        </svg>
      )}
    </g>
  );
});

function Arrow({ shape, stroke, common }: { shape: Shape; stroke: object; common: object }) {
  const { start, end, width } = shape;
  if (shape.arrow === "tapered") {
    return <polygon {...common} fill={shape.color} points={list(taperedPoints(start, end, width))} />;
  }
  const control = shape.arrow === "curved" ? controlOf(shape) : null;
  // A head points the way the line arrives at it.
  const head = (from: Point, tip: Point) => {
    const [left, right] = arrowHeadPoints(from, tip, width);
    return `M${at(left)}L${at(tip)}L${at(right)}`;
  };
  const shaft = control ? `M${at(start)}Q${at(control)} ${at(end)}` : `M${at(start)}L${at(end)}`;
  const back = shape.arrow === "double" ? head(end, start) : "";
  return <path {...common} {...stroke} d={`${shaft}${head(control ?? start, end)}${back}`} />;
}

export type MarkData = { numbers: Map<string, number>; bitmaps: Map<string, TextBitmap | null> };

/** The geometry of one shape as SVG, matching what Rust will draw. */
function Mark({ shape, numbers, bitmaps }: { shape: Shape } & MarkData) {
  const b = boundsOf(shape);
  const line = {
    fill: "none",
    stroke: shape.color,
    strokeWidth: shape.width,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const
  };
  const common = { "data-shape": shape.id, opacity: opacityOf(shape) / 100 };
  switch (shape.kind) {
    case "box":
      return <rect {...common} {...line} strokeLinejoin="miter" x={b.x} y={b.y} width={b.width} height={b.height} rx={cornerRadius(shape)} />;
    case "filledBox":
      // Rust fills the first and last pixels whole, half a pixel past their centres.
      return <rect {...common} fill={shape.color} {...areaOf(shape)} rx={cornerRadius(shape)} />;
    case "ellipse":
      return <ellipse {...common} {...line} cx={b.x + b.width / 2} cy={b.y + b.height / 2} rx={Math.max(b.width / 2, 1)} ry={Math.max(b.height / 2, 1)} />;
    case "line":
      return <line {...common} {...line} x1={shape.start.x} y1={shape.start.y} x2={shape.end.x} y2={shape.end.y} />;
    case "arrow":
      return <Arrow shape={shape} stroke={line} common={common} />;
    case "pencil":
      return <polyline {...common} {...line} points={list(shape.points ?? [])} />;
    case "counter": {
      const r = counterRadius(shape.width);
      const number = numbers.get(shape.id) ?? 1;
      return (
        <g {...common} data-number={number}>
          <circle cx={shape.start.x} cy={shape.start.y} r={r + 0.5} fill={shape.color} />
          {digitStrokes(number, shape.start, r).map((stroke, i) => (
            <polyline key={i} {...line} stroke="#FFF" strokeWidth={Math.max(2, Math.round(r / 6))} points={list(stroke)} />
          ))}
        </g>
      );
    }
    case "text": {
      const bitmap = bitmaps.get(shape.id);
      if (!bitmap) return <rect {...common} {...areaOf(shape)} fill="none" />;
      return <image {...common} href={bitmap.url} x={shape.start.x - 0.5} y={shape.start.y - 0.5} width={bitmap.width} height={bitmap.height} />;
    }
    case "redact":
      return <Redaction shape={shape} />;
    case "highlighter":
      return <rect {...common} fill={shape.color} {...areaOf(shape)} />;
    case "spotlight":
      // The dimming is drawn once for all spotlights; this marks where one is.
      return <rect data-shape={shape.id} fill="none" {...areaOf(shape)} />;
  }
}

export const turnedBy = (shape: Shape) => {
  if (!canTurn(shape.kind) || !shape.rotation) return undefined;
  const centre = centreOf(shape);
  return `rotate(${shape.rotation} ${centre.x} ${centre.y})`;
};

/** A shape with its turn and shadow. The shadow sits outside the turn, so it always falls downwards. */
export default function Drawing({ shape, capture, ...data }: { shape: Shape; capture: LoadedCapture } & MarkData) {
  const mark = <g transform={turnedBy(shape)}><Mark shape={shape} {...data} /></g>;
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

/** Everything outside the spotlights, darkened by the last one's amount. */
export function Dimming({ spotlights, capture }: { spotlights: Shape[]; capture: LoadedCapture }) {
  const last = spotlights.at(-1);
  if (!last) return null;
  const all = { x: -0.5, y: -0.5, width: capture.width, height: capture.height };
  return (
    <g pointerEvents="none">
      <mask id="annotate-spotlight" maskUnits="userSpaceOnUse" {...all}>
        <rect fill="#FFF" {...all} />
        {spotlights.map((shape) => <rect key={shape.id} fill="#000" {...areaOf(shape)} />)}
      </mask>
      <rect fill="#000" opacity={(last.dim ?? 60) / 100} mask="url(#annotate-spotlight)" {...all} />
    </g>
  );
}
