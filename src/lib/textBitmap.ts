/**
 * Text is drawn by the webview, so every script and emoji it can show works,
 * and the preview and the export are the same pixels (SMO-384).
 */
import type { Shape, TextFont } from "./annotate";

export type TextBitmap = { url: string; png: number[]; width: number; height: number };

export const FONTS: Record<TextFont, string> = {
  sans: '"Segoe UI", system-ui, sans-serif',
  serif: 'Georgia, "Times New Roman", serif',
  mono: '"Cascadia Mono", Consolas, monospace'
};
export const LINE_HEIGHT = 1.35;
const MAX_LINES = 200;

/** Whole characters, keeping emoji made of several code points together. */
function characters(text: string): string[] {
  if (typeof Intl.Segmenter !== "function") return Array.from(text);
  return Array.from(new Intl.Segmenter().segment(text), (part) => part.segment);
}

export function wrapLines(text: string, maxWidth: number, measure: (line: string) => number): string[] {
  const lines: string[] = [];
  for (const paragraph of text.split("\n")) {
    let line = "";
    for (const word of paragraph.split(" ")) {
      const longer = line ? `${line} ${word}` : word;
      if (measure(longer) <= maxWidth) {
        line = longer;
        continue;
      }
      if (line) lines.push(line);
      line = "";
      for (const character of characters(word)) {
        if (line && measure(line + character) > maxWidth) {
          lines.push(line);
          line = "";
        }
        line += character;
      }
    }
    lines.push(line);
  }
  return lines.slice(0, MAX_LINES);
}

/** The text of `shape` as a picture as wide as its box. `null` where there is no canvas. */
export function drawText(shape: Shape): TextBitmap | null {
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");
  if (!context) return null;
  const size = shape.fontSize ?? 24;
  const font = `600 ${size}px ${FONTS[shape.font ?? "sans"]}`;
  const width = Math.max(Math.round(Math.abs(shape.end.x - shape.start.x)) + 1, 1);
  context.font = font;
  const lines = wrapLines(shape.text ?? "", width, (line) => context.measureText(line).width);
  canvas.width = width;
  canvas.height = Math.ceil(lines.length * size * LINE_HEIGHT);
  // Sizing the canvas clears its settings.
  context.font = font;
  context.fillStyle = shape.color;
  context.textBaseline = "middle";
  const align = shape.align ?? "left";
  context.textAlign = align;
  const x = align === "left" ? 0 : align === "right" ? width : width / 2;
  lines.forEach((line, i) => context.fillText(line, x, (i + 0.5) * size * LINE_HEIGHT));
  const url = canvas.toDataURL("image/png");
  const png = Array.from(atob(url.slice(url.indexOf(",") + 1)), (byte) => byte.charCodeAt(0));
  return { url, png, width: canvas.width, height: canvas.height };
}

/** How many drawn texts are kept. */
const KEPT = 64;

/**
 * `draw`, remembering its pictures, so that moving things about does not draw
 * the text again. The key holds everything `drawText` reads from a shape.
 */
export function remembered(draw: (shape: Shape) => TextBitmap | null): (shape: Shape) => TextBitmap | null {
  const drawn = new Map<string, TextBitmap>();
  return (shape) => {
    const key = JSON.stringify([
      shape.text, Math.abs(shape.end.x - shape.start.x), shape.fontSize, shape.font, shape.align, shape.color
    ]);
    const kept = drawn.get(key);
    if (kept) return kept;
    const bitmap = draw(shape);
    if (!bitmap) return null;
    drawn.set(key, bitmap);
    if (drawn.size > KEPT) drawn.delete(drawn.keys().next().value!);
    return bitmap;
  };
}
