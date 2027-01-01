import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Shape, VectorShape } from "../../lib/annotate";
import type { Frame } from "../../lib/frame";
import { drawText } from "../../lib/textBitmap";
import type { TextBitmap } from "../../lib/textBitmap";
import { copyAnnotated, keepEditorOpen, readAnnotatedText, readCapturePng, saveAnnotated } from "../../lib/bridge";
import type { SaveOutput, TextResult } from "../../lib/bridge";

export type LoadedCapture = { url: string; width: number; height: number };

/** Everything the editor asks of the desktop app, replaceable in tests. */
export type EditorHost = {
  load: (outputHash: string) => Promise<LoadedCapture>;
  copy: (outputHash: string, shapes: VectorShape[], frame?: Frame) => Promise<void>;
  /** Read and copy the text of the picture as it would be exported. */
  readText: (outputHash: string, shapes: VectorShape[], frame?: Frame) => Promise<TextResult>;
  save: (outputHash: string, shapes: VectorShape[], name: string, frame?: Frame, output?: SaveOutput) => Promise<string>;
  minimize: () => Promise<void>;
  toggleMaximize: () => Promise<void>;
  /** Ask to close, which runs the handler given to `onCloseRequested`. */
  close: () => Promise<void>;
  /** Close without asking. */
  destroy: () => Promise<void>;
  /** The user backed out of closing, so a pending Quit is called off. */
  keepOpen: () => Promise<void>;
  /** The picture of a text shape; `null` if it cannot be drawn. */
  drawText: (shape: Shape) => TextBitmap | null;
  /** The handler returns true to keep the window open. */
  onCloseRequested: (handler: () => boolean) => Promise<() => void>;
};

async function load(outputHash: string): Promise<LoadedCapture> {
  const bytes = await readCapturePng(outputHash);
  const url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
  const image = new Image();
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("the capture could not be decoded"));
    image.src = url;
  });
  return { url, width: image.naturalWidth, height: image.naturalHeight };
}

export const tauriHost: EditorHost = {
  load,
  copy: copyAnnotated,
  save: saveAnnotated,
  readText: readAnnotatedText,
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
  destroy: () => getCurrentWindow().destroy(),
  keepOpen: keepEditorOpen,
  drawText,
  onCloseRequested: (handler) =>
    getCurrentWindow().onCloseRequested((event) => {
      if (handler()) event.preventDefault();
    })
};
