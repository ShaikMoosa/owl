import type { Frame } from "./frame";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import snapshot from "../../contracts/actions.golden.json";
import type { ActionDescriptor, ActionSnapshot } from "../contracts/actionTypes";
import type { VectorShape, Scene } from "./annotate";

const browserSnapshot = snapshot as ActionSnapshot;

/** True only when the renderer is hosted by Tauri. */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Read the Rust-owned action registry. In a plain browser (design preview,
 * unit tests) the versioned contract snapshot is the deterministic fallback.
 */
export async function listActions(): Promise<ActionDescriptor[]> {
  if (isTauriRuntime()) return invoke<ActionDescriptor[]>("list_actions");
  return browserSnapshot.actions;
}

export async function describeAction(id: string): Promise<ActionDescriptor> {
  if (isTauriRuntime()) return invoke<ActionDescriptor>("describe_action", { id });
  const action = browserSnapshot.actions.find((candidate) => candidate.id === id);
  if (!action) throw new Error(`unknown action: ${id}`);
  return action;
}

export type Rect = { x: number; y: number; width: number; height: number };
export type TransformOp =
  | { Crop: Rect }
  | { Resize: { width: number; height: number; lock_aspect: boolean } }
  | { RotateQuarter: number }
  | "FlipHorizontal"
  | "FlipVertical"
  | { RotateFree: number };

export type RgbaColor = { r: number; g: number; b: number; a: number };
export type BackgroundPaint =
  | { Solid: RgbaColor }
  | { Gradient: { start: RgbaColor; end: RgbaColor; angle_degrees: number } }
  | { Wallpaper: { preset: string } }
  | { BlurredSource: { radius: number } }
  | "UploadedBackground";
export type BackgroundAlignment =
  | "top_left" | "top" | "top_right"
  | "left" | "center" | "right"
  | "bottom_left" | "bottom" | "bottom_right";
export type BackgroundStyle = {
  paint: BackgroundPaint;
  padding: number;
  shadow: boolean;
  corner_radius: number;
  aspect: { width: number; height: number } | null;
  alignment?: BackgroundAlignment;
};

/** Ask the Rust host to apply a validated pixel transform to PNG bytes. */
export async function transformPng(png: number[], op: TransformOp): Promise<number[]> {
  if (!isTauriRuntime()) throw new Error("PNG transforms require the Owl desktop runtime");
  return invoke<number[]>("transform_png", { png, op });
}

export type UpdateSettings = { currentVersion: string; configured: boolean; checkAutomatically: boolean };
export type AvailableUpdate = { version: string; notes: string | null };

/** Null in a browser, where there is no app to update. */
export async function loadUpdateSettings(): Promise<UpdateSettings | null> {
  return isTauriRuntime() ? invoke<UpdateSettings>("update_settings") : null;
}

export function setUpdateCheck(automatic: boolean): Promise<UpdateSettings> {
  return invoke<UpdateSettings>("set_update_check", { automatic });
}

/** The newer version, or null when this one is the latest. */
export function checkForUpdate(): Promise<AvailableUpdate | null> {
  return invoke<AvailableUpdate | null>("check_for_update");
}

/** Download and run the installer. On Windows Owl ends before this returns. */
export function installUpdate(): Promise<void> {
  return invoke<void>("install_update");
}

/** Ask the Rust host to compose PNG bytes over a validated background. */
export async function composeBackgroundPng(png: number[], style: BackgroundStyle, backgroundPng?: number[]): Promise<number[]> {
  if (!isTauriRuntime()) throw new Error("image composition requires the Owl desktop runtime");
  return invoke<number[]>("compose_background_png", backgroundPng ? { png, style, backgroundPng } : { png, style });
}

export type CollageOptions = {
  width: number;
  height: number;
  gap: number;
  padding: number;
  background: { r: number; g: number; b: number; a: number };
};

/** Ask the Rust host to arrange 2–9 PNGs into a bounded grid. */
export async function composeCollagePng(pngs: number[][], options: CollageOptions): Promise<number[]> {
  if (!isTauriRuntime()) throw new Error("collage composition requires the Owl desktop runtime");
  return invoke<number[]>("compose_collage_png", { pngs, ...options });
}

/** Immutable description of a capture already written to the local store. */
export type CaptureAsset = {
  assetId: string;
  rawHash: string;
  outputHash: string;
  width: number;
  height: number;
  format: string;
};

/** Capture the cursor display (or a specific monitor id) into the local store. */
export async function captureAsset(displayId?: string, includeCursor = false, hideDesktopIcons = false): Promise<CaptureAsset> {
  if (!isTauriRuntime()) throw new Error("display capture requires the Owl desktop runtime");
  return invoke<CaptureAsset>("capture_asset", { displayId: displayId ?? null, includeCursor, hideDesktopIcons });
}

/** Saved pixels whose processing still has to succeed. */
export type RawCapture = { rawHash: string; width: number; height: number };

/** Re-run processing for a capture whose pixels were saved. */
export async function retryCapture(raw: RawCapture): Promise<CaptureAsset> {
  if (!isTauriRuntime()) throw new Error("display capture requires the Owl desktop runtime");
  return invoke<CaptureAsset>("retry_capture", { raw });
}

/** Put a stored capture on the clipboard. */
export async function copyCapture(outputHash: string): Promise<void> {
  if (!isTauriRuntime()) throw new Error("copy requires the Owl desktop runtime");
  return invoke<void>("copy_capture", { outputHash });
}

/** Save a stored capture to the Pictures folder; resolves to the file path. */
export async function saveCapture(outputHash: string, date: string, time: string): Promise<string> {
  if (!isTauriRuntime()) throw new Error("save requires the Owl desktop runtime");
  return invoke<string>("save_capture", { outputHash, date, time });
}

/** Read the lossless PNG derivative of a stored capture. */
export async function readCapturePng(outputHash: string): Promise<ArrayBuffer> {
  if (!isTauriRuntime()) throw new Error("display capture requires the Owl desktop runtime");
  return invoke<ArrayBuffer>("read_capture_png", { outputHash });
}

/** Open the Annotate window on a stored capture. */
export async function openEditor(outputHash: string): Promise<void> {
  if (!isTauriRuntime()) throw new Error("annotating requires the Owl desktop runtime");
  return invoke<void>("open_editor", { outputHash });
}

/** The user backed out of closing an editor, so a pending Quit is called off. */
export async function keepEditorOpen(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("keep_open");
}

/** Put a capture with these shapes drawn on it on the clipboard. */
export async function copyAnnotated(outputHash: string, shapes: VectorShape[], frame?: Frame): Promise<void> {
  if (!isTauriRuntime()) throw new Error("copy requires the Owl desktop runtime");
  return invoke<void>("copy_annotated", { outputHash, shapes, frame });
}

/** Read the capture with these shapes on it, as it would be exported, and copy what it says. */
export async function readAnnotatedText(outputHash: string, shapes: VectorShape[], frame?: Frame): Promise<TextResult> {
  if (!isTauriRuntime()) throw new Error("reading text requires the Owl desktop runtime");
  return invoke<TextResult>("read_annotated_text", { outputHash, shapes, frame });
}

/** What Save as writes. `quality` (1–100) is JPEG's; PNG and WebP keep every pixel. */
export type SaveOutput = { format: "png" | "jpeg" | "webp"; quality?: number };

/** Save a capture with these shapes drawn on it; resolves to the new file's path. */
export async function saveAnnotated(
  outputHash: string, shapes: VectorShape[], name: string, frame?: Frame, output?: SaveOutput
): Promise<string> {
  if (!isTauriRuntime()) throw new Error("save requires the Owl desktop runtime");
  return invoke<string>("save_annotated", { outputHash, shapes, name, frame, ...output });
}

/** What an editor window starts with. */
export type EditorSession = {
  outputHash: string | null;
  /** The project's name, if the window is working on one. */
  name: string | null;
  scene: Scene | null;
  zoom: number | null;
  /** What it starts with is in no file. */
  unsaved: boolean;
  /** Save can write to a project file without asking for a name. */
  hasFile: boolean;
  /** The project's original image is gone. */
  missing: boolean;
  /** Why there is nothing to show. */
  error: string | null;
  /** Names of recent projects, for the empty editor. */
  recent: string[];
};

export async function editorSession(): Promise<EditorSession> {
  if (!isTauriRuntime()) throw new Error("editing requires the Owl desktop runtime");
  return invoke<EditorSession>("editor_session");
}

/**
 * Save the drawing as a project: a new file called `name`, or without a name
 * the file this window already has. Resolves to the file's path.
 */
export async function saveProject(
  scene: Scene, zoom: number | undefined, drawn: VectorShape[], name?: string
): Promise<string> {
  if (!isTauriRuntime()) throw new Error("save requires the Owl desktop runtime");
  return invoke<string>("save_project", { scene, zoom, drawn, name });
}

/** The flattened picture of a project whose original is missing. */
export async function projectPreview(): Promise<ArrayBuffer> {
  if (!isTauriRuntime()) throw new Error("previews require the Owl desktop runtime");
  return invoke<ArrayBuffer>("project_preview");
}

/** Give a project its original back; only the identical picture is accepted. */
export async function locateOriginal(bytes: ArrayBuffer): Promise<void> {
  if (!isTauriRuntime()) throw new Error("opening files requires the Owl desktop runtime");
  return invoke<void>("locate_original", bytes);
}

export async function openRecentProject(index: number): Promise<void> {
  if (!isTauriRuntime()) throw new Error("opening projects requires the Owl desktop runtime");
  return invoke<void>("open_recent", { index });
}

/** Choose an area from an empty editor, and annotate what is captured. */
export async function captureForEditor(): Promise<void> {
  if (!isTauriRuntime()) throw new Error("area capture requires the Owl desktop runtime");
  return invoke<void>("capture_for_editor");
}

/** Keep what a window has drawn and not saved, in case Owl ends first. */
export async function saveDraft(scene: Scene, zoom: number | undefined, changes: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("save_draft", { scene, zoom, changes });
}

export async function discardDraft(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("discard_draft");
}

/** One piece of work left unsaved by a run that ended unexpectedly. */
export type Recoverable = {
  id: string;
  title: string;
  project: boolean;
  changes: number;
  /** Why it cannot be reopened. */
  problem: string | null;
};

export async function recoveryList(): Promise<Recoverable[]> {
  if (!isTauriRuntime()) return [];
  return invoke<Recoverable[]>("recovery_list");
}

export async function recoveryReopen(ids: string[]): Promise<void> {
  if (!isTauriRuntime()) throw new Error("recovery requires the Owl desktop runtime");
  return invoke<void>("recovery_reopen", { ids });
}

/** A rectangle in the frozen image's physical pixels. */
export type Selection = { x: number; y: number; width: number; height: number };

/** Freeze the display under the cursor and open the selection overlay. */
export async function beginAreaCapture(includeCursor: boolean, hideDesktopIcons: boolean): Promise<void> {
  if (!isTauriRuntime()) throw new Error("area capture requires the Owl desktop runtime");
  return invoke<void>("begin_area_capture", { includeCursor, hideDesktopIcons });
}

/** Capture the last area again; the overlay opens if it cannot be. */
export async function capturePreviousArea(includeCursor: boolean, hideDesktopIcons: boolean): Promise<void> {
  if (!isTauriRuntime()) throw new Error("area capture requires the Owl desktop runtime");
  return invoke<void>("capture_previous_area", { includeCursor, hideDesktopIcons });
}

/** Why the overlay opened in place of the previous area; `null` otherwise. */
export async function areaNotice(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("area_notice");
}

export async function areaBackdrop(): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("area_backdrop");
}

/** Freeze the display under the cursor and open the overlay to pick a window. */
export async function beginWindowCapture(includeCursor: boolean, hideDesktopIcons: boolean): Promise<void> {
  if (!isTauriRuntime()) throw new Error("window capture requires the Owl desktop runtime");
  return invoke<void>("begin_window_capture", { includeCursor, hideDesktopIcons });
}

/** A window on the frozen display, measured in its pixels; `icon` is a PNG. */
export type WindowChoice = {
  id: number;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  icon: number[] | null;
};

/** The windows that can be picked on the frozen display, front first. */
export async function areaWindows(): Promise<WindowChoice[]> {
  return invoke<WindowChoice[]>("area_windows");
}

/** Capture a picked window; rejects, leaving the overlay open, if it cannot be. */
export async function captureAreaWindow(id: number): Promise<void> {
  return invoke<void>("capture_area_window", { id });
}

/**
 * Close the overlay; `null` cancels without capturing. `remember` keeps the
 * selection for Capture previous area.
 */
export async function finishAreaCapture(selection: Selection | null, remember = true): Promise<void> {
  return invoke<void>("finish_area_capture", { selection, remember });
}

export type TextLine = { text: string; bounds: Selection; confidence: number | null };
export type TextResult = {
  text: string;
  lines: TextLine[];
  language: string;
  links: string[];
  copyError: string | null;
};

/** Freeze the display and open the overlay with the All-In-One mode bar. */
export async function beginAllInOne(includeCursor: boolean, hideDesktopIcons: boolean): Promise<void> {
  if (!isTauriRuntime()) throw new Error("capture requires the Owl desktop runtime");
  return invoke<void>("begin_all_in_one", { includeCursor, hideDesktopIcons });
}

/** Freeze the display and choose an area whose text is to be copied. */
export async function beginTextCapture(includeCursor: boolean, hideDesktopIcons: boolean): Promise<void> {
  if (!isTauriRuntime()) throw new Error("text capture requires the Owl desktop runtime");
  return invoke<void>("begin_text_capture", { includeCursor, hideDesktopIcons });
}

/** Read an area of the frozen display and copy it; the overlay stays open. */
export async function readAreaText(selection: Selection): Promise<TextResult> {
  return invoke<TextResult>("read_area_text", { selection });
}

/** Read a saved capture and copy its text. */
export async function readCaptureText(outputHash: string): Promise<TextResult> {
  return invoke<TextResult>("read_capture_text", { outputHash });
}

export async function copyText(text: string): Promise<void> {
  return invoke<void>("copy_text", { text });
}

/** Open a picture or a project the user chose, dropped or pasted, in Annotate. */
export async function openFile(bytes: ArrayBuffer, name: string): Promise<void> {
  if (!isTauriRuntime()) throw new Error("opening files requires the Owl desktop runtime");
  // Headers carry plain ASCII, so the name is encoded.
  return invoke<void>("open_file", bytes, { headers: { "x-owl-name": encodeURIComponent(name) } });
}

/** Bring the Owl window forward. */
export async function showWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("show_window");
}

/** Results of an area capture, which finishes after the overlay has closed. */
export async function onAreaResult(
  captured: (asset: CaptureAsset) => void,
  failed: (failure: unknown) => void
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const stops = await Promise.all([
    listen<CaptureAsset>("owl://captured", (event) => captured(event.payload)),
    listen<unknown>("owl://capture-failed", (event) => failed(event.payload))
  ]);
  return () => stops.forEach((stop) => stop());
}

/** A capture was saved but could not be added to History. */
export async function onHistoryFailed(handler: (message: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>("owl://history-failed", (event) => handler(event.payload));
}

/** One capture in history. */
export type HistoryEntry = CaptureAsset & { createdAtMs: number; pinned: boolean };

export async function listHistory(): Promise<HistoryEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HistoryEntry[]>("history_list");
}

export async function historyThumbnail(assetId: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("history_thumbnail", { assetId });
}

export async function pinHistory(assetId: string, pinned: boolean): Promise<void> {
  return invoke<void>("history_pin", { assetId, pinned });
}

/** Permanently delete a capture from history and disk. */
export async function deleteHistory(assetId: string): Promise<void> {
  return invoke<void>("history_delete", { assetId });
}

/** Set a damaged history database aside; resolves to the kept copy's path. */
export async function resetHistory(): Promise<string> {
  return invoke<string>("history_reset");
}

export type ShortcutRow = {
  actionId: string;
  label: string;
  group: string;
  /** The keys, whether or not the shortcut is switched on. */
  shortcut: string | null;
  enabled: boolean;
  /** Differs from what Owl ships with. */
  changed: boolean;
  conflict: string | null;
};

export async function listShortcuts(): Promise<ShortcutRow[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ShortcutRow[]>("shortcut_list");
}

export async function setShortcut(actionId: string, accelerator: string | null, enabled: boolean): Promise<ShortcutRow[]> {
  return invoke<ShortcutRow[]>("set_shortcut", { actionId, accelerator, enabled });
}

/** One action back to its default, or all of them for `null`. */
export async function resetShortcuts(actionId: string | null): Promise<ShortcutRow[]> {
  return invoke<ShortcutRow[]>("reset_shortcuts", { actionId });
}

/** How text is read: `language` is "auto" or one of `languages`. */
export type TextOptions = {
  language: string;
  /** The languages Windows can read here. */
  languages: string[];
  keepLineBreaks: boolean;
  detectLinks: boolean;
};
export type TextOptionsChange = Partial<Omit<TextOptions, "languages">>;

export async function loadTextSettings(): Promise<TextOptions | null> {
  if (!isTauriRuntime()) return null;
  return invoke<TextOptions>("text_settings");
}

/** Change only the settings named, and resolve to all of them as saved. */
export async function saveTextSettings(change: TextOptionsChange): Promise<TextOptions> {
  return invoke<TextOptions>("set_text_settings", { change });
}

/** While recording, Owl lets go of its own shortcuts so they reach the page. */
export async function recordShortcut(recording: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("record_shortcut", { recording });
}

/** Actions requested from outside the window: global shortcuts and the tray. */
export async function onAction(handler: (actionId: string) => void): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  return listen<string>("owl://action", (event) => handler(event.payload));
}
