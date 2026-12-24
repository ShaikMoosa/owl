import { useEffect, useMemo, useRef, useState } from "react";
import { composeBackgroundPng, composeCollagePng, transformPng } from "../lib/bridge";
import type { BackgroundAlignment, BackgroundPaint, BackgroundStyle, RgbaColor, TransformOp } from "../lib/bridge";
import { Button, Icon, SectionLabel } from "./owl-ui";

const PADDING_STYLE: BackgroundStyle = {
  paint: { Solid: { r: 7, g: 12, b: 24, a: 255 } },
  padding: 0,
  shadow: false,
  corner_radius: 0,
  aspect: null,
  alignment: "center"
};
export const ASPECT_PRESETS = [
  { id: "original", label: "Original", aspect: null },
  { id: "square", label: "1:1", aspect: { width: 1, height: 1 } },
  { id: "wide", label: "16:9", aspect: { width: 16, height: 9 } },
  { id: "classic", label: "4:3", aspect: { width: 4, height: 3 } },
  { id: "portrait", label: "9:16", aspect: { width: 9, height: 16 } }
] as const;
export const BACKGROUND_PAINTS = [
  {
    id: "midnight",
    label: "Midnight",
    paint: { Solid: { r: 7, g: 12, b: 24, a: 255 } }
  },
  {
    id: "ocean",
    label: "Ocean gradient",
    paint: {
      Gradient: {
        start: { r: 11, g: 35, b: 71, a: 255 },
        end: { r: 53, g: 104, b: 240, a: 255 },
        angle_degrees: 135
      }
    }
  },
  {
    id: "paper",
    label: "Paper",
    paint: { Solid: { r: 244, g: 240, b: 228, a: 255 } }
  },
  {
    id: "sunset",
    label: "Sunset",
    paint: {
      Gradient: {
        start: { r: 245, g: 128, b: 80, a: 255 },
        end: { r: 120, g: 48, b: 140, a: 255 },
        angle_degrees: 135
      }
    }
  },
  {
    id: "aurora",
    label: "Aurora",
    paint: {
      Gradient: {
        start: { r: 24, g: 120, b: 112, a: 255 },
        end: { r: 116, g: 71, b: 224, a: 255 },
        angle_degrees: 45
      }
    }
  },
  {
    id: "soft",
    label: "Blurred capture",
    paint: { BlurredSource: { radius: 24 } }
  }
] as const satisfies readonly { id: string; label: string; paint: BackgroundPaint }[];
export const ALIGNMENT_PRESETS = [
  { id: "top_left", label: "Top left" },
  { id: "top", label: "Top" },
  { id: "top_right", label: "Top right" },
  { id: "left", label: "Left" },
  { id: "center", label: "Center" },
  { id: "right", label: "Right" },
  { id: "bottom_left", label: "Bottom left" },
  { id: "bottom", label: "Bottom" },
  { id: "bottom_right", label: "Bottom right" }
] as const satisfies readonly { id: BackgroundAlignment; label: string }[];
const COLLAGE_OPTIONS = {
  width: 1200,
  height: 600,
  gap: 16,
  padding: 24,
  background: { r: 7, g: 12, b: 24, a: 255 }
};
type CollageInput = { name: string; bytes: number[] };
export const MAX_COLLAGE_INPUT_BYTES = 16 * 1024 * 1024;
export const MAX_COLLAGE_PROJECT_BYTES = 24 * 1024 * 1024;
export const MAX_UPLOADED_BACKGROUND_BYTES = 16 * 1024 * 1024;
export type CollageProject = {
  version: 1;
  canvas: typeof COLLAGE_OPTIONS;
  images: { name: string; data: string }[];
};
function bytesToBase64(bytes: number[]): string {
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.slice(offset, offset + 0x8000));
  }
  return btoa(binary);
}
function base64ToBytes(data: string): number[] {
  const binary = atob(data);
  return Array.from(binary, (character) => character.charCodeAt(0));
}
function hasPngSignature(bytes: number[]): boolean {
  const signature = [137, 80, 78, 71, 13, 10, 26, 10];
  return bytes.length >= signature.length && signature.every((value, index) => bytes[index] === value);
}
export function serializeCollageProject(inputs: CollageInput[]): string {
  const project: CollageProject = {
    version: 1,
    canvas: COLLAGE_OPTIONS,
    images: inputs.map((input) => ({ name: input.name, data: bytesToBase64(input.bytes) }))
  };
  return JSON.stringify(project);
}
export function parseCollageProject(text: string, fileName = "project"): CollageInput[] {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    throw new Error(`${fileName} is not valid JSON`);
  }
  const project = raw as { version?: unknown; canvas?: unknown; images?: unknown };
  if (!project || typeof project !== "object" || project.version !== 1) {
    throw new Error("unsupported collage project version");
  }
  const canvas = project.canvas as Partial<typeof COLLAGE_OPTIONS> | undefined;
  const background = canvas?.background as Partial<typeof COLLAGE_OPTIONS.background> | undefined;
  if (!canvas || typeof canvas !== "object" || canvas.width !== COLLAGE_OPTIONS.width || canvas.height !== COLLAGE_OPTIONS.height || canvas.gap !== COLLAGE_OPTIONS.gap || canvas.padding !== COLLAGE_OPTIONS.padding || !background || background.r !== COLLAGE_OPTIONS.background.r || background.g !== COLLAGE_OPTIONS.background.g || background.b !== COLLAGE_OPTIONS.background.b || background.a !== COLLAGE_OPTIONS.background.a) {
    throw new Error("collage canvas settings are not supported by this workbench");
  }
  if (!Array.isArray(project.images) || project.images.length < 2 || project.images.length > 9) {
    throw new Error("collage project must contain between 2 and 9 images");
  }
  let totalBytes = 0;
  return project.images.map((item: unknown, index: number) => {
    const image = item as { name?: unknown; data?: unknown } | null;
    if (!image || typeof image.name !== "string" || !image.name.trim() || image.name.length > 255 || typeof image.data !== "string") {
      throw new Error(`collage image ${index + 1} is invalid`);
    }
    const remainingBytes = MAX_COLLAGE_INPUT_BYTES - totalBytes;
    if (image.data.length > Math.ceil(remainingBytes / 3) * 4) {
      throw new Error("collage inputs exceed the 16 MB aggregate byte budget");
    }
    let bytes: number[];
    try {
      bytes = base64ToBytes(image.data);
    } catch {
      throw new Error(`collage image ${index + 1} has invalid base64 data`);
    }
    if (!hasPngSignature(bytes)) throw new Error(`collage image ${index + 1} is not a valid PNG`);
    totalBytes += bytes.length;
    if (totalBytes > MAX_COLLAGE_INPUT_BYTES) throw new Error("collage inputs exceed the 16 MB aggregate byte budget");
    return { name: image.name, bytes };
  });
}
type AspectId = (typeof ASPECT_PRESETS)[number]["id"] | "custom";
type BackgroundId = (typeof BACKGROUND_PAINTS)[number]["id"] | "custom" | "uploaded";
type AlignmentId = (typeof ALIGNMENT_PRESETS)[number]["id"];
export type BrandPreset = {
  version: number;
  aspectId: AspectId;
  backgroundId: BackgroundId;
  padding: number;
  customAspect?: { width: number; height: number };
  customBackground?: RgbaColor;
  alignment: AlignmentId;
  shadow: boolean;
  cornerRadius: number;
};
export const BRAND_STORAGE_KEY = "owl.image-workbench.brand-preset.v1";
export const BRAND_LIBRARY_STORAGE_KEY = "owl.image-workbench.brand-library.v1";
export const AUTO_APPLY_STORAGE_KEY = "owl.image-workbench.auto-apply.v1";
export const RECENT_BACKGROUNDS_STORAGE_KEY = "owl.image-workbench.recent-backgrounds.v1";
const DEFAULT_BRAND: BrandPreset = { version: 0, aspectId: "original", backgroundId: "midnight", padding: 24, alignment: "center", shadow: false, cornerRadius: 0 };
export type NamedBrandPreset = BrandPreset & { name: string };

function parseBrandPreset(value: unknown): BrandPreset | null {
  const raw = value as Partial<BrandPreset> | null;
    if (!raw || !Number.isInteger(raw.version) || (raw.version ?? 0) < 1) return null;
    if (raw.aspectId !== "custom" && !ASPECT_PRESETS.some((preset) => preset.id === raw.aspectId)) return null;
    if (raw.aspectId === "custom") {
      const custom = raw.customAspect;
      if (!custom || !Number.isInteger(custom.width) || !Number.isInteger(custom.height) || custom.width < 1 || custom.height < 1 || custom.width > 20_000 || custom.height > 20_000) return null;
    }
    if (raw.backgroundId !== "custom" && !BACKGROUND_PAINTS.some((preset) => preset.id === raw.backgroundId)) return null;
    if (raw.backgroundId === "custom") {
      const custom = raw.customBackground;
      if (!custom || ![custom.r, custom.g, custom.b, custom.a].every((channel) => Number.isInteger(channel) && channel >= 0 && channel <= 255)) return null;
    }
    if (!Number.isInteger(raw.padding) || (raw.padding ?? -1) < 0 || (raw.padding ?? 257) > 256) return null;
    const alignment = raw.alignment ?? "center";
    if (!ALIGNMENT_PRESETS.some((preset) => preset.id === alignment)) return null;
    const shadow = raw.shadow ?? false;
    const cornerRadius = raw.cornerRadius ?? 0;
    if (typeof shadow !== "boolean" || !Number.isInteger(cornerRadius) || cornerRadius < 0 || cornerRadius > 256) return null;
    return { ...raw, alignment, shadow, cornerRadius } as BrandPreset;
}
export function readBrandPreset(): BrandPreset | null {
  try {
    return parseBrandPreset(JSON.parse(localStorage.getItem(BRAND_STORAGE_KEY) ?? "null"));
  } catch {
    return null;
  }
}
export function readBrandLibrary(): NamedBrandPreset[] {
  try {
    const raw = JSON.parse(localStorage.getItem(BRAND_LIBRARY_STORAGE_KEY) ?? "[]") as unknown;
    if (!Array.isArray(raw)) return [];
    const names = new Set<string>();
    const presets: NamedBrandPreset[] = [];
    for (const item of raw.slice(0, 20)) {
      const candidate = item as { name?: unknown } | null;
      if (!candidate || typeof candidate.name !== "string") continue;
      const name = candidate.name.trim();
      if (!name || name.length > 40 || names.has(name.toLowerCase())) continue;
      const preset = parseBrandPreset(candidate);
      if (!preset) continue;
      names.add(name.toLowerCase());
      presets.push({ ...preset, name });
    }
    return presets;
  } catch {
    return [];
  }
}
function persistBrand(preset: BrandPreset | null): boolean {
  try {
    if (preset) localStorage.setItem(BRAND_STORAGE_KEY, JSON.stringify(preset));
    else localStorage.removeItem(BRAND_STORAGE_KEY);
    return true;
  } catch {
    return false;
  }
}
function persistBrandLibrary(library: NamedBrandPreset[]): boolean {
  try {
    localStorage.setItem(BRAND_LIBRARY_STORAGE_KEY, JSON.stringify(library));
    return true;
  } catch {
    return false;
  }
}
function readAutoApply(): boolean {
  try {
    return localStorage.getItem(AUTO_APPLY_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}
function persistAutoApply(value: boolean): boolean {
  try {
    localStorage.setItem(AUTO_APPLY_STORAGE_KEY, String(value));
    return true;
  } catch {
    return false;
  }
}
function readRecentBackgrounds(): BackgroundId[] {
  try {
    const raw = JSON.parse(localStorage.getItem(RECENT_BACKGROUNDS_STORAGE_KEY) ?? "[]") as unknown;
    if (!Array.isArray(raw)) return [];
    const ids: BackgroundId[] = [];
    for (const item of raw.slice(0, 8)) {
      if (typeof item === "string" && BACKGROUND_PAINTS.some((preset) => preset.id === item) && !ids.includes(item as BackgroundId)) {
        ids.push(item as BackgroundId);
      }
    }
    return ids;
  } catch {
    return [];
  }
}
function persistRecentBackgrounds(ids: BackgroundId[]): boolean {
  try {
    localStorage.setItem(RECENT_BACKGROUNDS_STORAGE_KEY, JSON.stringify(ids));
    return true;
  } catch {
    return false;
  }
}
export function readPngDimensions(bytes: number[] | null): { width: number; height: number } | null {
  if (!bytes || bytes.length < 24) return null;
  if (!hasPngSignature(bytes)) return null;
  const view = new DataView(Uint8Array.from(bytes.slice(0, 24)).buffer);
  const width = view.getUint32(16, false);
  const height = view.getUint32(20, false);
  return width > 0 && height > 0 ? { width, height } : null;
}
function plannedOutputSize(size: { width: number; height: number }, padding: number, aspect: { width: number; height: number } | null): { width: number; height: number } | null {
  const requiredW = size.width + padding * 2;
  const requiredH = size.height + padding * 2;
  let width = requiredW;
  let height = requiredH;
  if (aspect) {
    width = Math.max(requiredW, Math.ceil(requiredH * aspect.width / aspect.height));
    height = Math.ceil(width * aspect.height / aspect.width);
  }
  if (width > 0xffffffff || height > 0xffffffff || width * height > 25_000_000) return null;
  return { width, height };
}
function paintPreviewStyle(paint: BackgroundPaint): { background: string } {
  if (typeof paint === "object" && "Solid" in paint) return { background: `rgb(${paint.Solid.r}, ${paint.Solid.g}, ${paint.Solid.b})` };
  if (typeof paint === "object" && "Gradient" in paint) {
    return {
      background: `linear-gradient(${paint.Gradient.angle_degrees + 90}deg, rgb(${paint.Gradient.start.r}, ${paint.Gradient.start.g}, ${paint.Gradient.start.b}), rgb(${paint.Gradient.end.r}, ${paint.Gradient.end.g}, ${paint.Gradient.end.b}))`
    };
  }
  return { background: "rgb(7, 12, 24)" };
}
function rgbaToHex(color: RgbaColor): string {
  return `#${[color.r, color.g, color.b].map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Local image workbench. Pixel edits are performed by Rust; this surface only
 * uploads PNG bytes, requests validated operations and previews the result.
 */
export default function ImageWorkbench() {
  const [initialBrand] = useState(readBrandPreset);
  const [initialLibrary] = useState(readBrandLibrary);
  const [original, setOriginal] = useState<number[] | null>(null);
  const [png, setPng] = useState<number[] | null>(null);
  const [undoStack, setUndoStack] = useState<number[][]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState(initialBrand ? `Restored saved brand preset v${initialBrand.version}.` : "Choose a PNG capture, then apply a transform or padded background.");
  const [savedBrand, setSavedBrand] = useState<BrandPreset | null>(initialBrand);
  const [brandLibrary, setBrandLibrary] = useState<NamedBrandPreset[]>(initialLibrary);
  const [presetName, setPresetName] = useState("");
  const [autoApply, setAutoApply] = useState(readAutoApply);
  const [recentBackgrounds, setRecentBackgrounds] = useState<BackgroundId[]>(readRecentBackgrounds);
  const [brandHistory, setBrandHistory] = useState<BrandPreset[]>([]);
  const [brandHighWater, setBrandHighWater] = useState(Math.max(initialBrand?.version ?? 0, ...initialLibrary.map((preset) => preset.version), 0));
  const [aspectId, setAspectId] = useState<AspectId>(initialBrand?.aspectId ?? "original");
  const [customWidth, setCustomWidth] = useState(String(initialBrand?.customAspect?.width ?? 16));
  const [customHeight, setCustomHeight] = useState(String(initialBrand?.customAspect?.height ?? 9));
  const [customAspect, setCustomAspect] = useState<{ width: number; height: number } | null>(initialBrand?.aspectId === "custom" ? initialBrand.customAspect ?? null : null);
  const selectedAspect = aspectId === "custom" && customAspect
    ? { id: "custom", label: `${customAspect.width}:${customAspect.height}`, aspect: customAspect }
    : ASPECT_PRESETS.find((preset) => preset.id === aspectId) ?? ASPECT_PRESETS[0];
  const [backgroundId, setBackgroundId] = useState<BackgroundId>(initialBrand?.backgroundId ?? "midnight");
  const [customColor, setCustomColor] = useState(initialBrand?.customBackground ? rgbaToHex(initialBrand.customBackground) : "#123456");
  const [customBackground, setCustomBackground] = useState<RgbaColor | null>(initialBrand?.backgroundId === "custom" ? initialBrand.customBackground ?? null : null);
  const [uploadedBackground, setUploadedBackground] = useState<number[] | null>(null);
  const [uploadedBackgroundName, setUploadedBackgroundName] = useState("");
  const selectedBackground = backgroundId === "custom" && customBackground
    ? { id: "custom" as const, label: `Custom ${customColor}`, paint: { Solid: customBackground } as BackgroundPaint }
    : backgroundId === "uploaded" && uploadedBackground
      ? { id: "uploaded" as const, label: `Uploaded ${uploadedBackgroundName}`, paint: "UploadedBackground" as BackgroundPaint }
    : BACKGROUND_PAINTS.find((preset) => preset.id === backgroundId) ?? BACKGROUND_PAINTS[0];
  const [alignment, setAlignment] = useState<AlignmentId>(initialBrand?.alignment ?? "center");
  const selectedAlignment = ALIGNMENT_PRESETS.find((preset) => preset.id === alignment) ?? ALIGNMENT_PRESETS[4];
  const [shadow, setShadow] = useState(initialBrand?.shadow ?? false);
  const [cornerRadius, setCornerRadius] = useState(initialBrand?.cornerRadius ?? 0);
  const [padding, setPadding] = useState(initialBrand?.padding ?? 24);
  const [collageInputs, setCollageInputs] = useState<CollageInput[]>([]);
  const [collageHistory, setCollageHistory] = useState<CollageInput[][]>([]);
  const collageLoadInFlight = useRef(false);
  const previewUrl = useMemo(() => {
    if (!png || typeof URL.createObjectURL !== "function") return null;
    return URL.createObjectURL(new Blob([new Uint8Array(png)], { type: "image/png" }));
  }, [png]);
  const sourceSize = useMemo(() => readPngDimensions(png), [png]);
  const outputSize = useMemo(() => sourceSize ? plannedOutputSize(sourceSize, padding, aspectId === "custom" ? customAspect : selectedAspect.aspect) : null, [sourceSize, padding, aspectId, customAspect, selectedAspect.aspect]);
  useEffect(() => () => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  }, [previewUrl]);

  async function composeWithActiveStyle(input: number[]): Promise<number[]> {
    const style: BackgroundStyle = {
      ...PADDING_STYLE,
      padding,
      paint: selectedBackground.paint,
      aspect: selectedAspect.aspect,
      alignment,
      shadow,
      corner_radius: cornerRadius
    };
    return backgroundId === "uploaded" && uploadedBackground
      ? composeBackgroundPng(input, style, uploadedBackground)
      : composeBackgroundPng(input, style);
  }

  async function loadFile(file: File | undefined) {
    if (!file) return;
    if (file.type !== "image/png") {
      setMessage("Only PNG captures are supported by this workbench. Export other images as PNG first.");
      return;
    }
    setBusy(true);
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      if (bytes.length < 8) throw new Error("The selected file is not a valid PNG.");
      let displayed = bytes;
      const history: number[][] = [];
      let loadedMessage = `Loaded ${file.name}. Edits are non-destructive until you download a copy.`;
      if (autoApply) {
        try {
          displayed = await composeWithActiveStyle(bytes);
          history.push(bytes);
          loadedMessage = `Loaded ${file.name} and auto-applied ${selectedBackground.label} / ${selectedAspect.label} / ${padding} px / ${selectedAlignment.label}.`;
        } catch (error) {
          loadedMessage = `Loaded ${file.name}, but auto-apply failed: ${errorMessage(error)}`;
        }
      }
      setOriginal(bytes);
      setPng(displayed);
      setUndoStack(history);
      setMessage(loadedMessage);
    } catch (error) {
      setMessage(`Could not read the PNG: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function apply(op: TransformOp, description: string) {
    if (!png) return;
    setBusy(true);
    try {
      const result = await transformPng(png, op);
      setUndoStack((previous) => [...previous, png]);
      setPng(result);
      setMessage(`${description} applied by the Rust image pipeline.`);
    } catch (error) {
      setMessage(`Transform failed: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function compose() {
    if (!png) return;
    setBusy(true);
    try {
      const result = await composeWithActiveStyle(png);
      setUndoStack((previous) => [...previous, png]);
      setPng(result);
      if (backgroundId !== "custom" && backgroundId !== "uploaded") {
        const nextRecent = [backgroundId, ...recentBackgrounds.filter((id) => id !== backgroundId)].slice(0, 8);
        if (persistRecentBackgrounds(nextRecent)) setRecentBackgrounds(nextRecent);
      }
      setMessage(`Added a ${padding} px ${selectedBackground.label} padded background (${selectedAspect.label} aspect, ${selectedAlignment.label} alignment) around the current image.`);
    } catch (error) {
      setMessage(`Background composition failed: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function loadCollage(selected: File[], append = false) {
    if (collageLoadInFlight.current) {
      setMessage("A collage file selection is already being processed. Wait for it to finish.");
      return;
    }
    const minimum = append ? 1 : 2;
    if (selected.length < minimum || selected.length > 9) {
      setMessage("Choose between 2 and 9 PNG captures to make a collage.");
      return;
    }
    if (append && collageInputs.length + selected.length > 9) {
      setMessage("Collage supports at most 9 images. Remove or undo some inputs before adding more.");
      return;
    }
    collageLoadInFlight.current = true;
    setBusy(true);
    try {
      const loaded: CollageInput[] = [];
      let totalBytes = append ? collageInputs.reduce((sum, input) => sum + input.bytes.length, 0) : 0;
      for (const file of selected) {
        if (file.type !== "image/png") throw new Error(`${file.name} is not a PNG capture`);
        if (typeof file.size === "number" && file.size > MAX_COLLAGE_INPUT_BYTES) {
          throw new Error("collage inputs exceed the 16 MB aggregate byte budget");
        }
        const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
        if (!hasPngSignature(bytes)) throw new Error(`${file.name} is not a valid PNG`);
        totalBytes += bytes.length;
        if (totalBytes > MAX_COLLAGE_INPUT_BYTES) {
          throw new Error("collage inputs exceed the 16 MB aggregate byte budget");
        }
        loaded.push({ name: file.name, bytes });
      }
      if (append) {
        setCollageHistory((previous) => [...previous, collageInputs]);
        setCollageInputs((previous) => [...previous, ...loaded]);
        setMessage(`Added ${loaded.length} ${loaded.length === 1 ? "capture" : "captures"} to the collage (total ${collageInputs.length + loaded.length}).`);
      } else {
        setCollageInputs(loaded);
        setCollageHistory([]);
        setMessage(`Selected ${loaded.length} captures for a ${loaded.length === 2 ? "2-up" : loaded.length === 3 ? "3-up" : "grid"} collage.`);
      }
    } catch (error) {
      setMessage(`Could not prepare the collage: ${errorMessage(error)}`);
    } finally {
      collageLoadInFlight.current = false;
      setBusy(false);
    }
  }

  async function composeCollage() {
    if (collageInputs.length < 2) return;
    setBusy(true);
    try {
      const result = await composeCollagePng(collageInputs.map((input) => input.bytes), COLLAGE_OPTIONS);
      if (png) setUndoStack((previous) => [...previous, png]);
      setPng(result);
      if (!original) setOriginal(result);
      const columns = Math.ceil(Math.sqrt(collageInputs.length));
      const rows = Math.ceil(collageInputs.length / columns);
      setMessage(`Rendered a ${collageInputs.length}-image collage (${columns}×${rows}) on a 1200×600 canvas.`);
    } catch (error) {
      setMessage(`Collage composition failed: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  function moveCollage(index: number, direction: -1 | 1) {
    const target = index + direction;
    if (target < 0 || target >= collageInputs.length) return;
    const next = [...collageInputs];
    [next[index], next[target]] = [next[target], next[index]];
    setCollageHistory((previous) => [...previous, collageInputs]);
    setCollageInputs(next);
    setMessage(`Moved ${next[target].name} to position ${target + 1}.`);
  }

  function removeCollage(index: number) {
    const removed = collageInputs[index];
    if (!removed) return;
    setCollageHistory((previous) => [...previous, collageInputs]);
    setCollageInputs((previous) => previous.filter((_, current) => current !== index));
    setMessage(`Removed ${removed.name} from the collage.`);
  }

  function undoCollageEdit() {
    const previous = collageHistory[collageHistory.length - 1];
    if (!previous) return;
    setCollageInputs(previous);
    setCollageHistory((history) => history.slice(0, -1));
    setMessage("Restored the previous collage input order.");
  }

  function saveCollageProject() {
    if (collageInputs.length < 2) return;
    try {
      const text = serializeCollageProject(collageInputs);
      if (typeof URL.createObjectURL !== "function") throw new Error("download is unavailable in this runtime");
      const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "owl-collage.owl.json";
      anchor.click();
      setTimeout(() => URL.revokeObjectURL(url), 0);
      setMessage(`Saved collage project owl-collage.owl.json (${collageInputs.length} images, editable).`);
    } catch (error) {
      setMessage(`Could not save collage project: ${errorMessage(error)}`);
    }
  }

  async function openCollageProject(file: File | undefined) {
    if (!file) return;
    if (typeof file.size === "number" && file.size > MAX_COLLAGE_PROJECT_BYTES) {
      setMessage("Could not open collage project: project file exceeds the 24 MB project budget.");
      return;
    }
    setBusy(true);
    try {
      const text = typeof file.text === "function" ? await file.text() : new TextDecoder().decode(await file.arrayBuffer());
      if (text.length > MAX_COLLAGE_PROJECT_BYTES) {
        throw new Error("project file exceeds the 24 MB project budget");
      }
      const inputs = parseCollageProject(text, file.name);
      setCollageInputs(inputs);
      setCollageHistory([]);
      setMessage(`Opened collage project “${file.name}” with ${inputs.length} editable captures.`);
    } catch (error) {
      setMessage(`Could not open collage project: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  function saveBrand() {
    if (backgroundId === "uploaded") {
      setMessage("Uploaded backgrounds are not stored in brand presets. Choose a built-in or custom solid color to save one.");
      return;
    }
    const next: BrandPreset = {
      version: brandHighWater + 1,
      aspectId,
      backgroundId,
      padding,
      alignment,
      shadow,
      cornerRadius,
      customAspect: aspectId === "custom" && customAspect ? customAspect : undefined,
      customBackground: backgroundId === "custom" && customBackground ? customBackground : undefined
    };
    if (!persistBrand(next)) {
      setMessage("Could not save brand preset: persistent storage is unavailable.");
      return;
    }
    setBrandHistory((previous) => [...previous, savedBrand ?? DEFAULT_BRAND]);
    setBrandHighWater(next.version);
    setSavedBrand(next);
    setMessage(`Saved brand preset v${next.version}: ${selectedAspect.label}, ${selectedBackground.label}, ${padding} px.`);
  }

  function saveNamedPreset() {
    if (backgroundId === "uploaded") {
      setMessage("Uploaded backgrounds are not stored in named presets. Choose a built-in or custom solid color to save one.");
      return;
    }
    const name = presetName.trim();
    if (!name || name.length > 40) {
      setMessage("Enter a preset name between 1 and 40 characters.");
      return;
    }
    const next: NamedBrandPreset = {
      name,
      version: brandHighWater + 1,
      aspectId,
      backgroundId,
      padding,
      alignment,
      shadow,
      cornerRadius,
      customAspect: aspectId === "custom" && customAspect ? customAspect : undefined,
      customBackground: backgroundId === "custom" && customBackground ? customBackground : undefined
    };
    if (!persistBrand(next)) {
      setMessage("Could not save named preset: persistent storage is unavailable.");
      return;
    }
    const existing = brandLibrary.findIndex((preset) => preset.name.toLowerCase() === name.toLowerCase());
    const updated = existing >= 0
      ? brandLibrary.map((preset, index) => index === existing ? next : preset)
      : [...brandLibrary, next].slice(-20);
    if (!persistBrandLibrary(updated)) {
      if (persistBrand(savedBrand)) {
        setMessage("Could not save named preset: preset library storage is unavailable.");
        return;
      }
      // Both the library write and rollback failed. The active style was
      // already persisted as `next`; accept that fact in memory so reload and
      // versioning cannot diverge from storage.
      setBrandHistory((previous) => [...previous, savedBrand ?? DEFAULT_BRAND]);
      setBrandHighWater(next.version);
      setSavedBrand(next);
      setMessage(`Saved “${name}” as the active style v${next.version}, but could not write the preset library.`);
      return;
    }
    setBrandLibrary(updated);
    setBrandHistory((previous) => [...previous, savedBrand ?? DEFAULT_BRAND]);
    setBrandHighWater(next.version);
    setSavedBrand(next);
    setMessage(`Saved named preset “${name}” v${next.version}.`);
  }

  function applyNamedPreset(preset: NamedBrandPreset) {
    const previous = savedBrand ?? DEFAULT_BRAND;
    const persisted = restoreBrand(preset);
    setBrandHistory((history) => [...history, previous]);
    if (!persisted) {
      setMessage("Applied the named preset in memory, but could not update persistent storage.");
      return;
    }
    setPresetName(preset.name);
    setMessage(`Applied named preset “${preset.name}” v${preset.version}.`);
  }

  function deleteNamedPreset(name: string) {
    const updated = brandLibrary.filter((preset) => preset.name !== name);
    if (!persistBrandLibrary(updated)) {
      setMessage("Could not delete the named preset: preset library storage is unavailable.");
      return;
    }
    setBrandLibrary(updated);
    setMessage(`Deleted named preset “${name}”. The current style is unchanged.`);
  }

  function applyCustomAspect() {
    const width = Number(customWidth);
    const height = Number(customHeight);
    if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 || width > 20_000 || height > 20_000) {
      setMessage("Custom aspect dimensions must be whole numbers between 1 and 20,000.");
      return;
    }
    setCustomAspect({ width, height });
    setAspectId("custom");
    setMessage(`Custom aspect ${width}:${height} selected.`);
  }

  function applyCustomColor() {
    const raw = customColor.trim().toLowerCase();
    if (!/^#[0-9a-f]{6}$/.test(raw)) {
      setMessage("Use a six-digit hex color such as #123abc.");
      return;
    }
    setCustomColor(raw);
    setCustomBackground({
      r: parseInt(raw.slice(1, 3), 16),
      g: parseInt(raw.slice(3, 5), 16),
      b: parseInt(raw.slice(5, 7), 16),
      a: 255
    });
    setBackgroundId("custom");
    setMessage(`Custom background ${raw} selected.`);
  }

  async function loadUploadedBackground(file: File | undefined) {
    if (!file) return;
    if (file.type !== "image/png") {
      setMessage("Uploaded backgrounds must be PNG captures.");
      return;
    }
    if (typeof file.size === "number" && file.size > MAX_UPLOADED_BACKGROUND_BYTES) {
      setMessage("Uploaded background exceeds the 16 MB byte budget.");
      return;
    }
    setBusy(true);
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      if (!hasPngSignature(bytes)) throw new Error("not a valid PNG capture");
      if (bytes.length > MAX_UPLOADED_BACKGROUND_BYTES) throw new Error("exceeds the 16 MB byte budget");
      setUploadedBackground(bytes);
      setUploadedBackgroundName(file.name);
      setBackgroundId("uploaded");
      setMessage(`Uploaded background “${file.name}” selected.`);
    } catch (error) {
      setMessage(`Could not load uploaded background: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  function restoreBrand(preset: BrandPreset): boolean {
    setAspectId(preset.aspectId);
    setBackgroundId(preset.backgroundId);
    if (preset.backgroundId === "custom" && preset.customBackground) {
      setCustomBackground(preset.customBackground);
      setCustomColor(rgbaToHex(preset.customBackground));
    }
    setPadding(preset.padding);
    setAlignment(preset.alignment);
    setShadow(preset.shadow);
    setCornerRadius(preset.cornerRadius);
    if (preset.aspectId === "custom" && preset.customAspect) {
      setCustomAspect(preset.customAspect);
      setCustomWidth(String(preset.customAspect.width));
      setCustomHeight(String(preset.customAspect.height));
    }
    if (preset.version === 0) {
      setSavedBrand(null);
      return persistBrand(null);
    } else {
      setSavedBrand(preset);
      return persistBrand(preset);
    }
  }

  function undoBrand() {
    const previous = brandHistory[brandHistory.length - 1];
    if (!previous) return;
    setBrandHistory((history) => history.slice(0, -1));
    const persisted = restoreBrand(previous);
    setMessage(
      persisted
        ? previous.version === 0
          ? "Restored built-in brand defaults."
          : `Restored brand preset v${previous.version}.`
        : "Restored the style in memory, but could not update persistent storage."
    );
  }

  function resetBrand() {
    const persisted = restoreBrand(DEFAULT_BRAND);
    setBrandHistory([]);
    setMessage(
      persisted
        ? "Reset aspect, paint and padding to built-in brand defaults."
        : "Reset the style in memory, but could not update persistent storage."
    );
  }

  function updateAutoApply(next: boolean) {
    if (!persistAutoApply(next)) {
      setMessage("Could not update auto-apply: persistent storage is unavailable.");
      return;
    }
    setAutoApply(next);
    setMessage(next ? "Auto-apply enabled for newly loaded captures." : "Auto-apply disabled for newly loaded captures.");
  }

  function undo() {
    const prior = undoStack[undoStack.length - 1];
    if (prior === undefined) return;
    setPng(prior);
    setUndoStack((previous) => previous.slice(0, -1));
    setMessage("Restored the previous image state.");
  }

  function reset() {
    if (!original) return;
    setPng(original);
    setUndoStack([]);
    setMessage("Restored the original PNG captured from disk.");
  }

  function download() {
    if (!png || typeof URL.createObjectURL !== "function") return;
    const url = URL.createObjectURL(new Blob([new Uint8Array(png)], { type: "image/png" }));
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "owl-edit.png";
    anchor.click();
    setTimeout(() => URL.revokeObjectURL(url), 0);
    setMessage("Downloaded owl-edit.png. The original file was not modified.");
  }

  return (
    <section className="image-workbench" aria-labelledby="workbench-title" aria-busy={busy}>
      <div className="eyebrow"><span className="eyebrow-dot" /> OWL / ANNOTATE · LOCAL PNG WORKBENCH</div>
      <h1 id="workbench-title">Polish a capture.</h1>
      <p className="hero-lede">Open a PNG from disk. Cropping, resizing, flips, rotation and padded backgrounds run in Rust and never overwrite the source.</p>

      <div className="hero-actions">
        <label className="file-pick">
          <span>Choose a PNG capture to annotate</span>
          <input type="file" accept="image/png" disabled={busy} aria-label="PNG file" onChange={(event) => void loadFile(event.target.files?.[0])} />
        </label>
      </div>

      <div role="group" aria-label="Aspect ratio presets" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "20px 0 0" }}>
        {ASPECT_PRESETS.map((preset) => (
          <button key={preset.id} type="button" className={`dock-tool ${preset.id === aspectId ? "is-active" : ""}`.trim()} aria-pressed={preset.id === aspectId} onClick={() => setAspectId(preset.id)}>
            {preset.label}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Background paint presets" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "12px 0 0" }}>
        {BACKGROUND_PAINTS.map((preset) => (
          <button key={preset.id} type="button" className={`dock-tool ${preset.id === backgroundId ? "is-active" : ""}`.trim()} aria-pressed={preset.id === backgroundId} onClick={() => setBackgroundId(preset.id)}>
            {preset.label}
          </button>
        ))}
        <button type="button" className={`dock-tool ${backgroundId === "uploaded" ? "is-active" : ""}`.trim()} aria-pressed={backgroundId === "uploaded"} disabled={!uploadedBackground} onClick={() => uploadedBackground && setBackgroundId("uploaded")}>Uploaded background</button>
      </div>
      <div role="group" aria-label="Custom background controls" style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
        <span aria-label="Custom background swatch" aria-hidden="true" style={{ ...paintPreviewStyle({ Solid: customBackground ?? { r: 18, g: 52, b: 86, a: 255 } }), display: "inline-block", width: 24, height: 24, borderRadius: 6, border: "1px solid rgba(255,255,255,.25)" }} />
        <label>
          <span>Custom background color</span>
          <input aria-label="Custom background color" type="text" maxLength={7} value={customColor} onChange={(event) => setCustomColor(event.target.value)} />
        </label>
        <Button size="sm" onClick={applyCustomColor}>Apply custom color</Button>
        <label className="file-pick">
          <span>Upload background PNG</span>
          <input
            type="file"
            accept="image/png"
            disabled={busy}
            aria-label="Upload background PNG"
            onChange={(event) => {
              const file = event.currentTarget.files?.[0];
              event.currentTarget.value = "";
              void loadUploadedBackground(file);
            }}
          />
        </label>
        {uploadedBackground && <span>Uploaded file: {uploadedBackgroundName}</span>}
      </div>
      <div role="group" aria-label="Alignment presets" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "12px 0 0" }}>
        {ALIGNMENT_PRESETS.map((preset) => (
          <button key={preset.id} type="button" className={`dock-tool ${preset.id === alignment ? "is-active" : ""}`.trim()} aria-pressed={preset.id === alignment} onClick={() => setAlignment(preset.id)}>
            {preset.label}
          </button>
        ))}
      </div>
      <div style={{ display: "flex", gap: 16, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
        <label style={{ display: "inline-flex", gap: 8, alignItems: "center" }}>
          <input type="checkbox" checked={shadow} aria-label="Drop shadow" onChange={(event) => setShadow(event.target.checked)} />
          <span>Drop shadow</span>
        </label>
        <label style={{ display: "inline-flex", gap: 10, alignItems: "center" }}>
          <span>Corner radius</span>
          <input type="range" min={0} max={128} step={1} value={cornerRadius} aria-label="Corner radius" onChange={(event) => setCornerRadius(Number(event.target.value))} />
          <span>{cornerRadius} px</span>
        </label>
      </div>
      {recentBackgrounds.length > 0 && (
        <div role="group" aria-label="Recent backgrounds" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "8px 0 0" }}>
          {recentBackgrounds.map((id) => {
            const preset = BACKGROUND_PAINTS.find((candidate) => candidate.id === id);
            if (!preset) return null;
            return (
              <button key={id} type="button" className={`dock-tool ${id === backgroundId ? "is-active" : ""}`.trim()} aria-label={`Recent ${preset.label}`} onClick={() => setBackgroundId(id)}>
                <span aria-hidden="true" style={{ ...paintPreviewStyle(preset.paint), display: "inline-block", width: 14, height: 14, borderRadius: 4, marginRight: 6 }} />
                {preset.label}
              </button>
            );
          })}
        </div>
      )}
      {outputSize && (
        <p aria-label="Output size preview">Planned output: {outputSize.width}×{outputSize.height} px PNG</p>
      )}
      <div role="group" aria-label="Custom aspect ratio" style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
        <label>
          <span>Custom width</span>
          <input aria-label="Custom aspect width" type="number" min={1} max={20_000} value={customWidth} onChange={(event) => setCustomWidth(event.target.value)} />
        </label>
        <span>:</span>
        <label>
          <span>Custom height</span>
          <input aria-label="Custom aspect height" type="number" min={1} max={20_000} value={customHeight} onChange={(event) => setCustomHeight(event.target.value)} />
        </label>
        <Button size="sm" onClick={applyCustomAspect}>Apply custom aspect</Button>
        {customAspect && <span>Custom {customAspect.width}:{customAspect.height}</span>}
      </div>
      <label style={{ display: "inline-flex", gap: 10, alignItems: "center", marginTop: 12 }}>
        <span>Background padding</span>
        <input type="range" min={0} max={256} step={1} value={padding} aria-label="Background padding" onChange={(event) => setPadding(Number(event.target.value))} />
        <span>{padding} px</span>
      </label>
      <div role="group" aria-label="Brand preset controls" style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
        <Button size="sm" onClick={saveBrand}>Save brand preset</Button>
        <Button size="sm" disabled={brandHistory.length === 0} onClick={undoBrand}>Undo style</Button>
        <Button size="sm" onClick={resetBrand}>Reset style</Button>
        <span>Preset v{savedBrand?.version ?? 0}</span>
      </div>
      <label style={{ display: "inline-flex", gap: 8, alignItems: "center", marginTop: 12 }}>
        <input type="checkbox" checked={autoApply} aria-label="Auto-apply saved style to new captures" onChange={(event) => updateAutoApply(event.target.checked)} />
        <span>Auto-apply saved style to new captures</span>
      </label>
      <div className="info-card" style={{ marginTop: 16 }}>
        <SectionLabel>NAMED BRAND PRESET LIBRARY</SectionLabel>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
          <label>
            <span>Preset name</span>
            <input aria-label="Preset name" type="text" maxLength={40} value={presetName} onChange={(event) => setPresetName(event.target.value)} />
          </label>
          <Button size="sm" onClick={saveNamedPreset}>Save named preset</Button>
        </div>
        {brandLibrary.length > 0 && (
          <ul aria-label="Named brand presets" style={{ marginTop: 12 }}>
            {brandLibrary.map((preset) => (
              <li key={preset.name} style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center", marginBottom: 6 }}>
                <span aria-label={`Preview ${preset.name}`} style={{ ...paintPreviewStyle(preset.backgroundId === "custom" && preset.customBackground ? { Solid: preset.customBackground } : BACKGROUND_PAINTS.find((paint) => paint.id === preset.backgroundId)?.paint ?? BACKGROUND_PAINTS[0].paint), display: "inline-block", width: 24, height: 24, borderRadius: 6, border: "1px solid rgba(255,255,255,.25)" }} />
                <span>{preset.name} · v{preset.version}{savedBrand?.version === preset.version ? " (active)" : ""}</span>
                <Button size="sm" aria-label={`Apply ${preset.name}`} onClick={() => applyNamedPreset(preset)}>Apply</Button>
                <Button size="sm" aria-label={`Delete ${preset.name}`} onClick={() => deleteNamedPreset(preset.name)}>Delete</Button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div role="group" aria-label="Image transform controls" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "20px 0" }}>
        <Button disabled={!png || busy} onClick={() => void apply("FlipHorizontal", "Flip horizontal")} icon={<Icon name="crop" size={16} />}>Flip horizontal</Button>
        <Button disabled={!png || busy} onClick={() => void apply("FlipVertical", "Flip vertical")} icon={<Icon name="crop" size={16} />}>Flip vertical</Button>
        <Button disabled={!png || busy} onClick={() => void apply({ RotateQuarter: 1 }, "Rotate 90° clockwise")} icon={<Icon name="stopwatch" size={16} />}>Rotate 90°</Button>
        <Button disabled={!png || busy} onClick={() => void compose()} icon={<Icon name="photo" size={16} />}>Add padded background</Button>
        <Button disabled={!png || busy || undoStack.length === 0} onClick={undo}>Undo</Button>
        <Button disabled={!png || busy} onClick={reset}>Reset</Button>
        <Button disabled={!png || busy} onClick={download}>Download edited PNG</Button>
      </div>
      <div
        className="info-card"
        role="region"
        aria-label="Collage drop zone"
        style={{ marginBottom: 20 }}
        onDragOver={(event) => event.preventDefault()}
        onDrop={(event) => {
          event.preventDefault();
          const dropped = Array.from(event.dataTransfer.files ?? []);
          if (dropped.length > 0) void loadCollage(dropped, collageInputs.length > 0);
        }}
      >
        <SectionLabel>MULTI-CAPTURE COLLAGE</SectionLabel>
        <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
          <label className="file-pick">
            <span>Choose 2–9 PNG captures for a 2-up / 3-up grid</span>
            <input
              type="file"
              accept="image/png"
              multiple
              disabled={busy}
              aria-label="Collage PNG files"
              onChange={(event) => {
                const selected = Array.from(event.currentTarget.files ?? []);
                event.currentTarget.value = "";
                void loadCollage(selected);
              }}
            />
          </label>
          {collageInputs.length > 0 && (
            <label className="file-pick">
              <span>Add more PNG captures to the current collage</span>
              <input
                type="file"
                accept="image/png"
                multiple
                disabled={busy}
                aria-label="Add more PNG captures to the current collage"
                onChange={(event) => {
                  const selected = Array.from(event.currentTarget.files ?? []);
                  event.currentTarget.value = "";
                  void loadCollage(selected, true);
                }}
              />
            </label>
          )}
          <Button disabled={collageInputs.length < 2 || busy} onClick={() => void composeCollage()} icon={<Icon name="photo" size={16} />}>Compose collage</Button>
          <Button disabled={collageInputs.length < 2 || busy} onClick={saveCollageProject}>Save collage project</Button>
          <label className="file-pick">
            <span>Open an editable .owl.json collage project</span>
            <input
              type="file"
              accept=".json,.owl.json,application/json"
              disabled={busy}
              aria-label="Open an editable .owl.json collage project"
              onChange={(event) => {
                const file = event.currentTarget.files?.[0];
                event.currentTarget.value = "";
                void openCollageProject(file);
              }}
            />
          </label>
        </div>
        {collageInputs.length > 0 && (
          <ol aria-label="Collage image order" style={{ marginTop: 16 }}>
            {collageInputs.map((input, index) => (
              <li key={`${input.name}-${index}`} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 6 }}>
                <span>{index + 1}. {input.name}</span>
                <Button size="sm" disabled={index === 0 || busy} aria-label={`Move ${input.name} up${collageInputs.filter((item) => item.name === input.name).length > 1 ? ` at position ${index + 1}` : ""}`} onClick={() => moveCollage(index, -1)}>Up</Button>
                <Button size="sm" disabled={index === collageInputs.length - 1 || busy} aria-label={`Move ${input.name} down${collageInputs.filter((item) => item.name === input.name).length > 1 ? ` at position ${index + 1}` : ""}`} onClick={() => moveCollage(index, 1)}>Down</Button>
                <Button size="sm" disabled={busy} aria-label={`Remove ${input.name}${collageInputs.filter((item) => item.name === input.name).length > 1 ? ` at position ${index + 1}` : ""}`} onClick={() => removeCollage(index)}>Remove</Button>
              </li>
            ))}
          </ol>
        )}
        {collageHistory.length > 0 && (
          <Button size="sm" disabled={busy} onClick={undoCollageEdit}>Undo collage edit</Button>
        )}
      </div>
      <p role="status" aria-live="polite">{busy ? "Processing image…" : message}</p>

      {previewUrl ? (
        <div className="info-card">
          <SectionLabel>RUST-RENDERED PREVIEW</SectionLabel>
          <img src={previewUrl} alt="Edited capture preview" style={{ display: "block", maxWidth: "100%", marginTop: 16, borderRadius: 12 }} />
        </div>
      ) : (
        <div className="info-card"><SectionLabel>PREVIEW</SectionLabel><p>No capture loaded yet. The browser preview cannot run native editing commands; open the Tauri app to use them.</p></div>
      )}
    </section>
  );
}
