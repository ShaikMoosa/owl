import { useEffect, useMemo, useState } from "react";
import { composeBackgroundPng, composeCollagePng, transformPng } from "../lib/bridge";
import type { BackgroundPaint, BackgroundStyle, TransformOp } from "../lib/bridge";
import { Button, Icon, SectionLabel } from "./ui";

const PADDING_STYLE: BackgroundStyle = {
  paint: { Solid: { r: 7, g: 12, b: 24, a: 255 } },
  padding: 0,
  shadow: false,
  corner_radius: 0,
  aspect: null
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
  }
] as const satisfies readonly { id: string; label: string; paint: BackgroundPaint }[];
const COLLAGE_OPTIONS = {
  width: 1200,
  height: 600,
  gap: 16,
  padding: 24,
  background: { r: 7, g: 12, b: 24, a: 255 }
};
type CollageInput = { name: string; bytes: number[] };

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Local image workbench. Pixel edits are performed by Rust; this surface only
 * uploads PNG bytes, requests validated operations and previews the result.
 */
export default function ImageWorkbench() {
  const [original, setOriginal] = useState<number[] | null>(null);
  const [png, setPng] = useState<number[] | null>(null);
  const [undoStack, setUndoStack] = useState<number[][]>([]);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("Choose a PNG capture, then apply a transform or padded background.");
  const [aspectId, setAspectId] = useState<(typeof ASPECT_PRESETS)[number]["id"]>("original");
  const selectedAspect = ASPECT_PRESETS.find((preset) => preset.id === aspectId) ?? ASPECT_PRESETS[0];
  const [backgroundId, setBackgroundId] = useState<(typeof BACKGROUND_PAINTS)[number]["id"]>("midnight");
  const selectedBackground = BACKGROUND_PAINTS.find((preset) => preset.id === backgroundId) ?? BACKGROUND_PAINTS[0];
  const [padding, setPadding] = useState(24);
  const [collageInputs, setCollageInputs] = useState<CollageInput[]>([]);
  const previewUrl = useMemo(() => {
    if (!png || typeof URL.createObjectURL !== "function") return null;
    return URL.createObjectURL(new Blob([new Uint8Array(png)], { type: "image/png" }));
  }, [png]);
  useEffect(() => () => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  }, [previewUrl]);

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
      setOriginal(bytes);
      setPng(bytes);
      setUndoStack([]);
      setMessage(`Loaded ${file.name}. Edits are non-destructive until you download a copy.`);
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
      const result = await composeBackgroundPng(png, {
        ...PADDING_STYLE,
        padding,
        paint: selectedBackground.paint,
        aspect: selectedAspect.aspect
      });
      setUndoStack((previous) => [...previous, png]);
      setPng(result);
      setMessage(`Added a ${padding} px ${selectedBackground.label} padded background (${selectedAspect.label} aspect) around the current image.`);
    } catch (error) {
      setMessage(`Background composition failed: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  async function loadCollage(files: FileList | null) {
    const selected = Array.from(files ?? []);
    setCollageInputs([]);
    if (selected.length < 2 || selected.length > 9) {
      setMessage("Choose between 2 and 9 PNG captures to make a collage.");
      return;
    }
    setBusy(true);
    try {
      const loaded: CollageInput[] = [];
      for (const file of selected) {
        if (file.type !== "image/png") throw new Error(`${file.name} is not a PNG capture`);
        const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
        if (bytes.length < 8) throw new Error(`${file.name} is not a valid PNG`);
        loaded.push({ name: file.name, bytes });
      }
      setCollageInputs(loaded);
      setMessage(`Selected ${loaded.length} captures for a ${loaded.length === 2 ? "2-up" : loaded.length === 3 ? "3-up" : "grid"} collage.`);
    } catch (error) {
      setMessage(`Could not prepare the collage: ${errorMessage(error)}`);
    } finally {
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
    setCollageInputs(next);
    setMessage(`Moved ${next[target].name} to position ${target + 1}.`);
  }

  function removeCollage(index: number) {
    const removed = collageInputs[index];
    if (!removed) return;
    setCollageInputs((previous) => previous.filter((_, current) => current !== index));
    setMessage(`Removed ${removed.name} from the collage.`);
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
      </div>
      <label style={{ display: "inline-flex", gap: 10, alignItems: "center", marginTop: 12 }}>
        <span>Background padding</span>
        <input type="range" min={0} max={256} step={1} value={padding} aria-label="Background padding" onChange={(event) => setPadding(Number(event.target.value))} />
        <span>{padding} px</span>
      </label>

      <div role="group" aria-label="Image transform controls" style={{ display: "flex", gap: 8, flexWrap: "wrap", margin: "20px 0" }}>
        <Button disabled={!png || busy} onClick={() => void apply("FlipHorizontal", "Flip horizontal")} icon={<Icon name="crop" size={16} />}>Flip horizontal</Button>
        <Button disabled={!png || busy} onClick={() => void apply("FlipVertical", "Flip vertical")} icon={<Icon name="crop" size={16} />}>Flip vertical</Button>
        <Button disabled={!png || busy} onClick={() => void apply({ RotateQuarter: 1 }, "Rotate 90° clockwise")} icon={<Icon name="stopwatch" size={16} />}>Rotate 90°</Button>
        <Button disabled={!png || busy} onClick={() => void compose()} icon={<Icon name="photo" size={16} />}>Add padded background</Button>
        <Button disabled={!png || busy || undoStack.length === 0} onClick={undo}>Undo</Button>
        <Button disabled={!png || busy} onClick={reset}>Reset</Button>
        <Button disabled={!png || busy} onClick={download}>Download edited PNG</Button>
      </div>
      <div className="info-card" style={{ marginBottom: 20 }}>
        <SectionLabel>MULTI-CAPTURE COLLAGE</SectionLabel>
        <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "center", marginTop: 12 }}>
          <label className="file-pick">
            <span>Choose 2–9 PNG captures for a 2-up / 3-up grid</span>
            <input type="file" accept="image/png" multiple disabled={busy} aria-label="Collage PNG files" onChange={(event) => void loadCollage(event.target.files)} />
          </label>
          <Button disabled={collageInputs.length < 2 || busy} onClick={() => void composeCollage()} icon={<Icon name="photo" size={16} />}>Compose collage</Button>
        </div>
        {collageInputs.length > 0 && (
          <ol aria-label="Collage image order" style={{ marginTop: 16 }}>
            {collageInputs.map((input, index) => (
              <li key={`${input.name}-${index}`} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 6 }}>
                <span>{index + 1}. {input.name}</span>
                <Button size="sm" disabled={index === 0 || busy} aria-label={`Move ${input.name} up`} onClick={() => moveCollage(index, -1)}>Up</Button>
                <Button size="sm" disabled={index === collageInputs.length - 1 || busy} aria-label={`Move ${input.name} down`} onClick={() => moveCollage(index, 1)}>Down</Button>
                <Button size="sm" disabled={busy} aria-label={`Remove ${input.name}`} onClick={() => removeCollage(index)}>Remove</Button>
              </li>
            ))}
          </ol>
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
