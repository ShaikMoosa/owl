import { useEffect, useState } from "react";
import { captureAsset, readCapturePng } from "../lib/bridge";
import { Button, Icon, SectionLabel } from "./ui";

export const CAPTURE_LATENCY_TARGET_MS = 1500;

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
async function verifyCompositedImage(url: string): Promise<void> {
  const image = new Image();
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("captured image could not be decoded"));
    image.src = url;
  });
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

/** Real Windows desktop capture with preview, cursor toggle and local timing. */
export default function LiveCapture({
  clock = () => performance.now(),
  verifyImage = verifyCompositedImage
}: { clock?: () => number; verifyImage?: (url: string) => Promise<void> } = {}) {
  const [includeCursor, setIncludeCursor] = useState(false);
  const [hideDesktopIcons, setHideDesktopIcons] = useState(false);
  const [busy, setBusy] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [latencyMs, setLatencyMs] = useState<number | null>(null);
  const [savedSize, setSavedSize] = useState<string | null>(null);
  const [message, setMessage] = useState("Ready to capture the display under the cursor.");
  useEffect(() => () => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  }, [previewUrl]);

  async function capture() {
    setBusy(true);
    setPreviewUrl(null);
    setLatencyMs(null);
    setSavedSize(null);
    const started = clock();
    let pendingUrl: string | null = null;
    let saved = false;
    try {
      const asset = await captureAsset(undefined, includeCursor, hideDesktopIcons);
      // The capture is on disk from here on, even if the preview fails.
      saved = true;
      setSavedSize(`${asset.width} × ${asset.height}`);
      const bytes = await readCapturePng(asset.outputHash);
      if (typeof URL.createObjectURL !== "function") throw new Error("preview URLs are unavailable");
      pendingUrl = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
      await verifyImage(pendingUrl);
      const elapsed = clock() - started;
      setPreviewUrl(pendingUrl);
      pendingUrl = null;
      setLatencyMs(elapsed);
      setMessage(
        elapsed > CAPTURE_LATENCY_TARGET_MS
          ? `Captured in ${elapsed.toFixed(0)} ms — above the ${CAPTURE_LATENCY_TARGET_MS} ms target.`
          : `Captured in ${elapsed.toFixed(0)} ms.`
      );
    } catch (error) {
      if (pendingUrl) URL.revokeObjectURL(pendingUrl);
      setPreviewUrl(null);
      setLatencyMs(null);
      const outcome = saved ? "Capture saved, but the preview failed" : "Capture failed";
      setMessage(`${outcome}: ${errorMessage(error)}`);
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
          <input type="checkbox" checked={includeCursor} disabled={busy} aria-label="Include mouse cursor" onChange={(event) => setIncludeCursor(event.target.checked)} />
          <span>Include mouse cursor</span>
        </label>
        <label style={{ display: "inline-flex", gap: 8, alignItems: "center" }}>
          <input type="checkbox" checked={hideDesktopIcons} disabled={busy} aria-label="Hide desktop icons" onChange={(event) => setHideDesktopIcons(event.target.checked)} />
          <span>Hide desktop icons</span>
        </label>
        <Button variant="primary" disabled={busy} onClick={() => void capture()} icon={<Icon name="camera" size={16} />}>Capture fullscreen</Button>
        {savedSize !== null && <span>Saved locally · {savedSize}</span>}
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
