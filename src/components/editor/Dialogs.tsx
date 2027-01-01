import { useState } from "react";
import updown from "../../assets/annotate/updown.svg";
import type { SaveOutput } from "../../lib/bridge";

/** What Save as writes: a flattened picture, or a project to edit again. */
export type SaveAsOutput = SaveOutput | { format: "owl" };

/** Why the quality slider is off; JPEG's is the only one that is on. */
const NO_QUALITY: Record<Exclude<SaveAsOutput["format"], "jpeg">, string> = {
  png: "PNG keeps every pixel",
  webp: "WebP keeps every pixel",
  owl: "A project has no quality setting"
};

/** An option without a `value` is not built yet. */
type Option = { label: string; value?: string };

const FORMATS: Option[] = [
  { label: "PNG image", value: "png" },
  { label: "Owl project (.owl) — editable", value: "owl" },
  { label: "JPEG image", value: "jpeg" },
  { label: "WebP image", value: "webp" }
];

function Choice({ label, options, value, onChange }: {
  label: string;
  options: Option[];
  value: string;
  onChange?: (value: string) => void;
}) {
  return (
    <label className="annotate-row">
      <span>{label}</span>
      <span className="annotate-field">
        <span className="annotate-select">
          <select aria-label={label} value={value} onChange={(event) => onChange?.(event.target.value)}>
            {options.map((option) => (
              <option key={option.label} value={option.value ?? option.label} disabled={!option.value}>
                {option.value ? option.label : `${option.label} — not in this build yet`}
              </option>
            ))}
          </select>
          <img src={updown} alt="" />
        </span>
      </span>
    </label>
  );
}

export function SaveAsDialog({ defaultName, defaultFormat = "png", error, busy, onSave, onCancel }: {
  defaultName: string;
  defaultFormat?: SaveAsOutput["format"];
  error: string | null;
  busy: boolean;
  onSave: (name: string, output: SaveAsOutput) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(defaultName);
  const [format, setFormat] = useState<SaveAsOutput["format"]>(defaultFormat);
  const [quality, setQuality] = useState(90);
  const lossy = format === "jpeg";
  const shownQuality = lossy ? quality : 100;
  return (
    <div className="annotate-scrim">
      <form
        className="annotate-dialog annotate-save-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Save as"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy) onSave(name, lossy ? { format, quality } : { format });
        }}
      >
        <h2>Save as</h2>
        <label className="annotate-row">
          <span>Name</span>
          <input className="annotate-field annotate-name" autoFocus value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <Choice label="Where" value="owl" options={[{ label: "Pictures › Owl", value: "owl" }]} />
        <Choice
          label="Format"
          value={format}
          options={FORMATS}
          onChange={(value) => setFormat(value as SaveAsOutput["format"])}
        />
        <label className="annotate-row">
          <span>Quality</span>
          <span className="annotate-field annotate-quality">
            <input
              type="range"
              className="annotate-slider"
              aria-label="Quality"
              style={{ "--filled": `${((shownQuality - 1) / 99) * 100}%` } as Record<string, string>}
              min={1}
              max={100}
              value={shownQuality}
              disabled={!lossy}
              title={format === "jpeg" ? undefined : NO_QUALITY[format]}
              onChange={(event) => setQuality(Number(event.target.value))}
            />
            <span className="annotate-caption">{shownQuality}%</span>
          </span>
        </label>
        <p className="annotate-note">PNG, JPEG and WebP exports are flattened. Redactions can never be undone from an export.</p>
        {error !== null && <p className="annotate-error" role="alert">{error}</p>}
        <div className="annotate-actions">
          <button type="button" className="annotate-button" onClick={onCancel}>Cancel</button>
          <button type="submit" className="annotate-button annotate-primary" disabled={busy}>Save</button>
        </div>
      </form>
    </div>
  );
}

export function UnsavedDialog({ added, onRevert, onCancel, onSave }: {
  added: number;
  onRevert: () => void;
  onCancel: () => void;
  onSave: () => void;
}) {
  const changes = added === 0
    ? "You've changed the annotations since the last save."
    : `You've added ${added} annotation${added === 1 ? "" : "s"} since the last save.`;
  return (
    <div className="annotate-scrim">
      <div className="annotate-dialog annotate-unsaved-dialog" role="dialog" aria-modal="true" aria-label="Keep your changes?">
        <h2>Keep your changes?</h2>
        <p className="annotate-question">{changes} The original capture stays untouched either way.</p>
        <div className="annotate-actions">
          <button type="button" className="annotate-button annotate-danger" onClick={onRevert}>Revert to original</button>
          <button type="button" className="annotate-button annotate-push" onClick={onCancel}>Cancel</button>
          <button type="button" className="annotate-button annotate-primary" autoFocus onClick={onSave}>Save</button>
        </div>
      </div>
    </div>
  );
}
