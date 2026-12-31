import { useState } from "react";
import updown from "../../assets/annotate/updown.svg";

function Choice({ label, options }: { label: string; options: { label: string; built?: boolean }[] }) {
  return (
    <label className="annotate-row">
      <span>{label}</span>
      <span className="annotate-field">
        <span className="annotate-select">
          <select>
            {options.map((option) => (
              <option key={option.label} disabled={!option.built}>
                {option.built ? option.label : `${option.label} — not in this build yet`}
              </option>
            ))}
          </select>
          <img src={updown} alt="" />
        </span>
      </span>
    </label>
  );
}

export function SaveAsDialog({ defaultName, error, busy, onSave, onCancel }: {
  defaultName: string;
  error: string | null;
  busy: boolean;
  onSave: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(defaultName);
  return (
    <div className="annotate-scrim">
      <form
        className="annotate-dialog annotate-save-dialog"
        role="dialog"
        aria-modal="true"
        aria-label="Save as"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy) onSave(name);
        }}
      >
        <h2>Save as</h2>
        <label className="annotate-row">
          <span>Name</span>
          <input className="annotate-field annotate-name" autoFocus value={name} onChange={(event) => setName(event.target.value)} />
        </label>
        <Choice label="Where" options={[{ label: "Pictures › Owl", built: true }]} />
        <Choice
          label="Format"
          options={[{ label: "PNG image", built: true }, { label: "Owl project (.owl)" }, { label: "JPEG" }, { label: "WebP" }]}
        />
        <label className="annotate-row">
          <span>Quality</span>
          <span className="annotate-field annotate-quality">
            <input type="range" className="annotate-slider" value={100} disabled title="PNG keeps every pixel" readOnly />
            <span className="annotate-caption">100%</span>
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
