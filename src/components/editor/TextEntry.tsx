import type { Shape } from "../../lib/annotate";
import { FONTS, LINE_HEIGHT } from "../../lib/textBitmap";

/** A field over the capture, set like the text it becomes. */
export default function TextEntry({ shape, scale, onText, onDone }: {
  shape: Shape;
  scale: number;
  onText: (text: string) => void;
  onDone: () => void;
}) {
  const size = (shape.fontSize ?? 24) * scale;
  const text = shape.text ?? "";
  return (
    <textarea
      className="annotate-text-entry"
      aria-label="Text"
      autoFocus
      spellCheck={false}
      dir="auto"
      rows={text.split("\n").length}
      maxLength={2000}
      value={text}
      style={{
        left: shape.start.x * scale,
        top: shape.start.y * scale,
        width: (Math.abs(shape.end.x - shape.start.x) + 1) * scale,
        color: shape.color,
        font: `600 ${size}px/${LINE_HEIGHT} ${FONTS[shape.font ?? "sans"]}`,
        textAlign: shape.align ?? "left"
      }}
      onFocus={(event) => event.currentTarget.setSelectionRange(text.length, text.length)}
      onChange={(event) => onText(event.target.value)}
      onBlur={onDone}
      onKeyDown={(event) => {
        if (event.key !== "Escape" && !(event.key === "Enter" && (event.ctrlKey || event.metaKey))) return;
        event.preventDefault();
        event.stopPropagation();
        onDone();
      }}
    />
  );
}
