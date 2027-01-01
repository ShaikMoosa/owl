/** A stand-in for the desktop app, and the gestures the editor tests share. */
import { act, fireEvent, screen } from "@testing-library/react";
import type { EditorHost } from "./host";
import type { EditorSession } from "../../lib/bridge";
import type { Shape } from "../../lib/annotate";

export const hash = "ab".repeat(32);

export const session = (changes: Partial<EditorSession> = {}): EditorSession => ({
  outputHash: null, name: null, scene: null, zoom: null, unsaved: false, hasFile: false,
  missing: false, error: null, recent: [], ...changes
});

export function fakeHost(overrides: Partial<EditorHost> = {}) {
  let requestClose: () => boolean = () => false;
  const base = {
    load: vi.fn(async () => ({ url: "blob:capture", width: 400, height: 300 })),
    copy: vi.fn<EditorHost["copy"]>(async () => {}),
    readText: vi.fn(async () => ({ text: "", lines: [], language: "en-GB", links: [] as string[], copyError: null })),
    save: vi.fn(async () => "C:\\Pictures\\Owl\\Overview.png"),
    session: vi.fn(async () => session()),
    saveProject: vi.fn<EditorHost["saveProject"]>(async () => "C:\\Pictures\\Owl\\Notes.owl"),
    preview: vi.fn(async () => "blob:preview"),
    locate: vi.fn(async () => {}),
    openFile: vi.fn(async () => {}),
    openRecent: vi.fn(async () => {}),
    captureForEditor: vi.fn(async () => {}),
    saveDraft: vi.fn<EditorHost["saveDraft"]>(async () => {}),
    discardDraft: vi.fn(async () => {}),
    minimize: vi.fn(async () => {}),
    toggleMaximize: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    destroy: vi.fn(async () => {}),
    keepOpen: vi.fn(async () => {}),
    // jsdom has no canvas, so text is a stand-in picture of its box.
    drawText: vi.fn((shape: Shape) => ({
      url: "data:image/png;base64,AA==",
      png: [1],
      width: Math.abs(shape.end.x - shape.start.x) + 1,
      height: 32
    })),
    onCloseRequested: vi.fn(async (handler: () => boolean) => {
      requestClose = handler;
      return () => {};
    })
  } satisfies EditorHost;
  const host = { ...base, ...overrides } as typeof base;
  return { host, requestClose: () => { let kept = false; act(() => { kept = requestClose(); }); return kept; } };
}

export const surface = () => screen.getByTestId("annotate-surface");
export const drawn = () => surface().querySelectorAll("[data-shape]");

export function drag(from: [number, number], to: [number, number]) {
  fireEvent.pointerDown(surface(), { button: 0, clientX: from[0], clientY: from[1] });
  fireEvent.pointerMove(surface(), { clientX: to[0], clientY: to[1] });
  fireEvent.pointerUp(surface(), { clientX: to[0], clientY: to[1] });
}
