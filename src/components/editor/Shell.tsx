/** The editor window with no picture to draw on (Figma 16:5070, 16:5196). */
import { ImageIcon, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { HIGHLIGHT } from "../../lib/annotate";
import { OPENABLE, useFileOpening } from "../useFileOpening";
import BottomBar from "./BottomBar";
import type { EditorHost } from "./host";
import Toolbar from "./Toolbar";
import "./editor.css";

const nothing = () => {};
const OFF = { name: "", disabled: true };

function Shell({ host, status = "", children }: { host: EditorHost; status?: string; children: ReactNode }) {
  return (
    <div className="annotate">
      <Toolbar
        idle
        tool="select"
        cropping={false}
        onCrop={nothing}
        onTool={nothing}
        styleIcon="line"
        color={HIGHLIGHT}
        size="4 px"
        menus={{ color: { ...OFF, name: "Color" }, width: { ...OFF, name: "Width" }, style: { ...OFF, name: "Style" } }}
        popover={null}
        onPopover={nothing}
        popovers={{ color: null, width: null, style: null }}
        onSaveAs={nothing}
        window={{
          minimize: () => void host.minimize(),
          toggleMaximize: () => void host.toggleMaximize(),
          close: () => void host.close()
        }}
      />
      <main className="annotate-main">
        <div className="annotate-canvas">{children}</div>
      </main>
      <fieldset className="annotate-idle" disabled>
        <BottomBar
          zoom="fit"
          fitPercent={100}
          onZoom={nothing}
          status={status}
          canCopy={false}
          onCopy={nothing}
          onCopyText={nothing}
          layers={false}
          onLayers={nothing}
        />
      </fieldset>
    </div>
  );
}

export function EmptyEditor({ host, recent }: { host: EditorHost; recent: string[] }) {
  const { error, busy, over, attempt, openFile, drop } = useFileOpening(host.openFile);
  const chooser = useRef<HTMLInputElement>(null);

  return (
    <Shell host={host}>
      <div className="annotate-blank">
        <section
          className={`annotate-drop${over ? " is-over" : ""}`}
          aria-label="Open an image or project"
          aria-busy={busy}
          {...drop}
        >
          <ImageIcon aria-hidden className="annotate-drop-icon" />
          <h2>Drop an image or .owl project here</h2>
          <p>or paste from the clipboard with Ctrl+V</p>
          <div className="annotate-notice-actions">
            <button type="button" className="annotate-button annotate-primary" disabled={busy} onClick={() => chooser.current?.click()}>
              Open file…
            </button>
            <button type="button" className="annotate-button" disabled={busy} onClick={() => void attempt(host.captureForEditor)}>
              Capture area
            </button>
          </div>
          <input
            ref={chooser}
            type="file"
            accept={OPENABLE}
            aria-label="File"
            hidden
            onChange={(event) => {
              openFile(event.target.files?.[0]);
              // So the same file can be chosen again.
              event.target.value = "";
            }}
          />
          {error && <p className="annotate-error" role="alert">{error}</p>}
        </section>
        {recent.length > 0 && (
          <nav className="annotate-recent" aria-label="Recent projects">
            <h3>Recent projects</h3>
            <ul>
              {recent.map((name, index) => (
                <li key={`${index}:${name}`}>
                  <button type="button" disabled={busy} onClick={() => void attempt(() => host.openRecent(index))}>{name}</button>
                </li>
              ))}
            </ul>
          </nav>
        )}
      </div>
    </Shell>
  );
}

export function MissingOriginal({ host, name }: { host: EditorHost; name: string | null }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);
  const chooser = useRef<HTMLInputElement>(null);
  useEffect(() => () => {
    if (preview?.startsWith("blob:")) URL.revokeObjectURL?.(preview);
  }, [preview]);

  async function attempt(work: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  const locate = (
    <button type="button" className="annotate-button annotate-primary" disabled={busy} onClick={() => chooser.current?.click()}>
      Locate image…
    </button>
  );

  return (
    <Shell host={host} status={preview ? "Preview only. Locate the original to edit it." : ""}>
      {preview ? (
        <div className="annotate-blank">
          <img className="annotate-preview" src={preview} alt={`Preview of ${name ?? "the project"}`} />
          <div className="annotate-notice-actions">{locate}</div>
          {error && <p className="annotate-error" role="alert">{error}</p>}
        </div>
      ) : (
        <div className="annotate-notice">
          <TriangleAlert aria-hidden className="annotate-warning-icon" />
          <h2>This project’s original image is missing</h2>
          <p>“{name ?? "This project"}.owl” points to a capture that was moved, deleted or damaged. Your annotations are safe.</p>
          <div className="annotate-notice-actions">
            {locate}
            <button
              type="button"
              className="annotate-button"
              disabled={busy}
              onClick={() => void attempt(async () => setPreview(await host.preview()))}
            >
              Open preview only
            </button>
          </div>
          {error && <p className="annotate-error" role="alert">{error}</p>}
        </div>
      )}
      <input
        ref={chooser}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        aria-label="Original image"
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          if (file) void attempt(async () => host.locate(await file.arrayBuffer()));
          event.target.value = "";
        }}
      />
    </Shell>
  );
}

export function Unopened({ host, reason }: { host: EditorHost; reason: string | null }) {
  return (
    <Shell host={host}>
      <div className="annotate-notice" role="alert">
        <TriangleAlert aria-hidden className="annotate-warning-icon" />
        <h2>Owl can’t open this project</h2>
        <p>{reason ?? "The file could not be read."}</p>
        <button type="button" className="annotate-button annotate-primary" onClick={() => void host.close()}>Close</button>
      </div>
    </Shell>
  );
}
