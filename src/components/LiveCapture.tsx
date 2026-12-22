import { useEffect, useMemo, useState } from "react";
import { captureDisplayPng } from "../lib/bridge";
import { Button, Icon, SectionLabel } from "./ui";

export const CAPTURE_LATENCY_TARGET_MS = 1500;

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Real Windows desktop capture with preview, cursor toggle and local timing. */
export default function LiveCapture({ clock = () => performance.now() }: { clock?: () => number } = {}) {
  const [includeCursor, setIncludeCursor] = useState(false);
  const [busy, setBusy] = useState(false);
  const [png, setPng] = useState<ArrayBuffer | null>(null);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [message, setMessage] = useState("Ready to capture the display under the cursor.");
  const previewUrl = useMemo(() => {
    if (!png || typeof URL.createObjectURL !== "function") return null;
    return URL.createObjectURL(new Blob([png], { type: "image/png" }));
  }, [png]);
  useEffect(() => () => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  }, [previewUrl]);

  async function capture() {
    setBusy(true);
    const started = clock();
    try {
      const bytes = await captureDisplayPng(undefined, includeCursor);
      const elapsed = clock() - started;
      setPng(bytes);
      setLatencyMs(elapsed);
      setMessage(
        elapsed > CAPTURE_LATENCY_TARGET_MS
          ? `Captured in ${elapsed.toFixed(0)} ms — above the ${CAPTURE_LATENCY_TARGET_MS} ms target.`
          : `Captured in ${elapsed.toFixed(0)} ms.`
      );
    } catch (error) {
      setMessage(`Capture failed: ${errorMessage(error)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="info-card" aria-labelledby="live-capture-title">
      <div className="card-heading">
        <div>
          <SectionLabel>LIVE WINDOWS CAPTURE</SectionLabel>
          <h2 id="live-capture-title">Capture the desktop for real.</h2>
        </div>
        <Icon name="camera" />
      </div>
      <p>Captures the physical pixels of the display under your cursor through the native Rust command.</p>
      <div style={{ display: "flex", gap: 12, flexWrap: "wrap", alignItems: "center", margin: "14px 0" }}>
        <label style={{ display: "inline-flex", gap: 8, alignItems: "center" }}>
          <input type="checkbox" checked={includeCursor} aria-label="Include mouse cursor" onChange={(event) => setIncludeCursor(event.target.checked)} />
          <span>Include mouse cursor</span>
        </label>
        <Button variant="primary" disabled={busy} onClick={() => void capture()} icon={<Icon name="camera" size={16} />}>Capture fullscreen</Button>
        {latencyMs !== null && <span>Measured locally: {latencyMs.toFixed(0)} ms</span>}
      </div>
      <p aria-live="polite">{busy ? "Capturing desktop…" : message}</p>
      {previewUrl ? (
        <img src={previewUrl} alt="Latest desktop capture" style={{ display: "block", maxWidth: "100%", marginTop: 12, borderRadius: 12 }} />
      ) : (
        <p>No real capture loaded yet.</p>
      )}
    </section>
  );
}
