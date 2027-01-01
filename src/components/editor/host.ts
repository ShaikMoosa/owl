import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Scene, Shape, VectorShape } from "../../lib/annotate";
import type { Frame } from "../../lib/frame";
import { drawText } from "../../lib/textBitmap";
import type { TextBitmap } from "../../lib/textBitmap";
import {
  captureForEditor, copyAnnotated, discardDraft, editorSession, keepEditorOpen, locateOriginal, openFile, openRecentProject,
  projectPreview, readAnnotatedText, readCapturePng, saveAnnotated, saveDraft, saveProject
} from "../../lib/bridge";
import type { EditorSession, SaveOutput, TextResult } from "../../lib/bridge";

export type LoadedCapture = { url: string; width: number; height: number };

/** Everything the editor asks of the desktop app, replaceable in tests. */
export type EditorHost = {
  load: (outputHash: string) => Promise<LoadedCapture>;
  copy: (outputHash: string, shapes: VectorShape[], frame?: Frame) => Promise<void>;
  /** Read and copy the text of the picture as it would be exported. */
  readText: (outputHash: string, shapes: VectorShape[], frame?: Frame) => Promise<TextResult>;
  save: (outputHash: string, shapes: VectorShape[], name: string, frame?: Frame, output?: SaveOutput) => Promise<string>;
  /** What this window was opened for. */
  session: () => Promise<EditorSession>;
  saveProject: (scene: Scene, zoom: number | undefined, drawn: VectorShape[], name?: string) => Promise<string>;
  /** An address for the flattened picture of a project whose original is gone. */
  preview: () => Promise<string>;
  locate: (bytes: ArrayBuffer) => Promise<void>;
  openFile: (bytes: ArrayBuffer, name: string) => Promise<void>;
  openRecent: (index: number) => Promise<void>;
  captureForEditor: () => Promise<void>;
  /** Autosave what is drawn and not saved; `changes` says how much. */
  saveDraft: (scene: Scene, zoom: number | undefined, changes: number) => Promise<void>;
  discardDraft: () => Promise<void>;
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
  session: editorSession,
  saveProject,
  preview: async () => URL.createObjectURL(new Blob([await projectPreview()], { type: "image/png" })),
  locate: locateOriginal,
  openFile,
  openRecent: openRecentProject,
  captureForEditor,
  saveDraft,
  discardDraft,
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
