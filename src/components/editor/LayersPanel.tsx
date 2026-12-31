import { useRef } from "react";
import type { KeyboardEvent, PointerEvent } from "react";
import type { Shape, ShapeKind } from "../../lib/annotate";
import arrow from "../../assets/annotate/arrow.svg";
import circle from "../../assets/annotate/circle.svg";
import counter from "../../assets/annotate/counter.svg";
import highlighter from "../../assets/annotate/highlighter.svg";
import pencil from "../../assets/annotate/pencil.svg";
import pixelate from "../../assets/annotate/pixelate.svg";
import spotlight from "../../assets/annotate/spotlight.svg";
import text from "../../assets/annotate/text.svg";
import eye from "../../assets/annotate/eye.svg";
import grip from "../../assets/annotate/grip.svg";
import line from "../../assets/annotate/line.svg";
import photo from "../../assets/annotate/photo.svg";
import square from "../../assets/annotate/square.svg";
import squarefill from "../../assets/annotate/squarefill.svg";

const KINDS: Record<ShapeKind, { name: string; icon: string }> = {
  box: { name: "Box", icon: square },
  filledBox: { name: "Filled box", icon: squarefill },
  ellipse: { name: "Ellipse", icon: circle },
  line: { name: "Line", icon: line },
  arrow: { name: "Arrow", icon: arrow },
  redact: { name: "Redaction", icon: pixelate },
  highlighter: { name: "Highlight", icon: highlighter },
  spotlight: { name: "Spotlight", icon: spotlight },
  pencil: { name: "Pencil", icon: pencil },
  counter: { name: "Counter", icon: counter },
  text: { name: "Text", icon: text }
};

/** A row and the gap under it, as laid out in `editor.css`. */
const ROW = 38;

/** Numbered in the order drawn, so a name stays with its shape when reordered. */
export const layerName = (shape: Shape) => `${KINDS[shape.kind].name} ${shape.id.replace(/\D/g, "")}`;

/** The layers of the capture, topmost first (Figma frame 13). */
export default function LayersPanel({ shapes, selectedId, onSelect, onToggle, onPlace, onPlaceEnd }: {
  shapes: Shape[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onToggle: (id: string) => void;
  /** Put a layer at `index` in the pile, 0 at the bottom. `dragging` joins the moves of one drag. */
  onPlace: (id: string, index: number, dragging: boolean) => void;
  onPlaceEnd: () => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const top = [...shapes].reverse();

  function moveBy(id: string, event: KeyboardEvent) {
    const step = event.key === "ArrowUp" ? 1 : event.key === "ArrowDown" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    onPlace(id, shapes.findIndex((shape) => shape.id === id) + step, false);
  }

  function dragTo(id: string, event: PointerEvent) {
    if (event.buttons !== 1) return;
    const row = Math.floor((event.clientY - list.current!.getBoundingClientRect().top) / ROW);
    onPlace(id, shapes.length - 1 - Math.min(Math.max(row, 0), shapes.length - 1), true);
  }

  return (
    <aside className="annotate-layers">
      <h2 id="annotate-layers-title">Layers</h2>
      <ul ref={list} aria-labelledby="annotate-layers-title">
        {top.map((shape) => {
          const name = layerName(shape);
          const state = [shape.id === selectedId && "is-selected", shape.hidden && "is-hidden"];
          return (
            <li key={shape.id} className={state.filter(Boolean).join(" ")}>
              <button
                type="button"
                className="annotate-layer-name"
                aria-pressed={shape.id === selectedId}
                onClick={() => onSelect(shape.id)}
                onKeyDown={(event) => { if (event.altKey) moveBy(shape.id, event); }}
              >
                <img src={KINDS[shape.kind].icon} alt="" />
                <span>{name}</span>
              </button>
              <button
                type="button"
                className="annotate-layer-eye"
                aria-label={`${shape.hidden ? "Show" : "Hide"} ${name}`}
                title={shape.hidden ? "Show" : "Hide"}
                onClick={() => onToggle(shape.id)}
              >
                <img src={eye} alt="" />
              </button>
              <button
                type="button"
                className="annotate-layer-grip"
                aria-label={`Move ${name}`}
                title="Drag, or use the arrow keys"
                onKeyDown={(event) => moveBy(shape.id, event)}
                onPointerDown={(event) => event.currentTarget.setPointerCapture?.(event.pointerId)}
                onPointerMove={(event) => dragTo(shape.id, event)}
                onPointerUp={onPlaceEnd}
                onPointerCancel={onPlaceEnd}
              >
                <img src={grip} alt="" />
              </button>
            </li>
          );
        })}
        <li>
          <span className="annotate-layer-name">
            <img src={photo} alt="" />
            <span>Screenshot</span>
          </span>
        </li>
      </ul>
    </aside>
  );
}
