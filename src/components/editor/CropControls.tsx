import { useState } from "react";
import { FlipHorizontal2, FlipVertical2, RotateCcw, RotateCw } from "lucide-react";
import type { Size } from "../../lib/annotate";
import { outputSize, tooLarge, turnedSize, turnOf } from "../../lib/frame";
import type { Frame, Rect } from "../../lib/frame";

export const ASPECTS = [
  { value: "free", name: "Freeform" },
  { value: "original", name: "Original" },
  { value: "1:1", name: "1:1" },
  { value: "4:3", name: "4:3" },
  { value: "16:9", name: "16:9" }
];
const MAX_SIDE = 16000;

/** The bar under the capture while cropping (Figma frame 06). */
export function CropBar({ rect, aspect, onAspect, onFrame, onCancel, onApply }: {
  rect: Rect;
  aspect: string;
  onAspect: (aspect: string) => void;
  onFrame: () => void;
  onCancel: () => void;
  onApply: () => void;
}) {
  return (
    <div className="annotate-crop-bar" role="group" aria-label="Crop">
      <select aria-label="Aspect ratio" value={aspect} onChange={(event) => onAspect(event.target.value)}>
        {ASPECTS.map((item) => <option key={item.value} value={item.value}>{item.name}</option>)}
      </select>
      <span data-testid="crop-size">{rect.width} × {rect.height}</span>
      <button type="button" className="annotate-button" onClick={onFrame}>Resize &amp; rotate</button>
      <button type="button" className="annotate-button" onClick={onCancel}>Cancel</button>
      <button type="button" className="annotate-button annotate-primary" aria-label="Apply crop" onClick={onApply}>Crop</button>
    </div>
  );
}

/** Size, turn and flips, shown on the capture before they are applied (Figma frame 07). */
export function FramePopover({ frame, capture, onFrame, onReset, onApply }: {
  frame: Frame;
  capture: Size;
  onFrame: (frame: Frame) => void;
  onReset: () => void;
  onApply: () => void;
}) {
  const [lock, setLock] = useState(true);
  const size = outputSize(frame, capture);
  const refused = tooLarge(frame, capture);

  function setSide(side: "width" | "height", text: string) {
    const value = Math.round(Number(text));
    if (!Number.isFinite(value) || value < 1 || value > MAX_SIDE) return;
    const shape = turnedSize(frame, capture);
    const other = side === "width" ? "height" : "width";
    const paired = lock ? Math.max(1, Math.round((value * shape[other]) / shape[side])) : size[other];
    onFrame({ ...frame, size: { ...size, [side]: value, [other]: paired } });
  }

  // A new turn gives a new shape, so a chosen size no longer fits it.
  const turn = (patch: Partial<Frame>) => {
    const next = { ...frame, ...patch };
    delete next.size;
    onFrame(next);
  };
  // Flipping what is seen is flipping first and turning the other way.
  const flip = (key: "flipH" | "flipV") => {
    const next: Frame = { ...frame, [key]: !frame[key], angle: turnOf(-frame.angle) };
    if (!next[key]) delete next[key];
    onFrame(next);
  };

  const field = (side: "width" | "height", name: string) => (
    <label className="annotate-row">
      <span>{name}</span>
      <span className="annotate-size annotate-size-field">
        <input type="number" min={1} max={MAX_SIDE} aria-label={name}
          value={size[side]} onChange={(event) => setSide(side, event.target.value)} />
        px
      </span>
    </label>
  );
  const action = (name: string, Icon: typeof RotateCw, onClick: () => void) => (
    <button type="button" className="annotate-button" aria-label={name} title={name} onClick={onClick}>
      <Icon size={16} />
    </button>
  );

  return (
    <section className="annotate-popover annotate-style-popover" aria-label="Resize and rotate">
      <h2>Resize &amp; rotate</h2>
      {field("width", "Width")}
      {field("height", "Height")}
      <label className="annotate-check">
        <input type="checkbox" checked={lock} onChange={(event) => setLock(event.target.checked)} />
        Lock aspect ratio
      </label>
      <label className="annotate-row">
        <span>Rotate</span>
        <input type="range" className="annotate-slider" min={-180} max={180} value={frame.angle}
          style={{ "--filled": `${((frame.angle + 180) / 360) * 100}%` } as Record<string, string>}
          onChange={(event) => turn({ angle: Number(event.target.value) })} />
      </label>
      <div className="annotate-frame-actions">
        {action("Rotate right", RotateCw, () => turn({ angle: turnOf(frame.angle + 90) }))}
        {/* Lucide names these by their axis: the upright one mirrors left to right. */}
        {action("Flip horizontal", FlipVertical2, () => flip("flipH"))}
        {action("Flip vertical", FlipHorizontal2, () => flip("flipV"))}
        {action("Rotate left", RotateCcw, () => turn({ angle: turnOf(frame.angle - 90) }))}
      </div>
      {refused && <p className="annotate-caption" role="alert">This picture is too large to export. Choose a smaller size.</p>}
      <div className="annotate-frame-actions">
        <button type="button" className="annotate-button" onClick={onReset}>Reset</button>
        <button type="button" className="annotate-button annotate-primary" disabled={refused} onClick={onApply}>Apply</button>
      </div>
    </section>
  );
}
