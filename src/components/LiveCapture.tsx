import { useEffect, useRef, useState } from "react";
import { captureAsset, beginAllInOne, beginAreaCapture, beginTextCapture, beginWindowCapture, readCaptureText, capturePreviousArea, copyCapture, onAction, onAreaResult, onHistoryFailed, openEditor, readCapturePng, retryCapture, saveCapture, showWindow } from "../lib/bridge";
import TextCard from "./TextCard";
import type { Reading } from "./TextCard";
import type { CaptureAsset, RawCapture } from "../lib/bridge";
import { Camera } from "lucide-react";
import { fileStamp } from "../lib/fileStamp";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";

export const CAPTURE_LATENCY_TARGET_MS = 1500;

export type CaptureMode = "fullscreen" | "area" | "window" | "text";

type CaptureFailure = { message: string; raw: RawCapture | null };

/** Native capture failures arrive as plain objects, not Error instances. */
function isCaptureFailure(error: unknown): error is CaptureFailure {
  return typeof error === "object" && error !== null && "raw" in error && "message" in error;
}

function errorMessage(error: unknown): string {
  return error instanceof Error || isCaptureFailure(error) ? error.message : String(error);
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
  verifyImage = verifyCompositedImage,
  subscribe = onAction,
  subscribeArea = onAreaResult,
  subscribeHistory = onHistoryFailed,
  reveal = showWindow,
  mode = "fullscreen",
  onRequested
}: {
  clock?: () => number;
  verifyImage?: (url: string) => Promise<void>;
  subscribe?: typeof onAction;
  subscribeArea?: typeof onAreaResult;
  subscribeHistory?: typeof onHistoryFailed;
  reveal?: typeof showWindow;
  mode?: CaptureMode;
  onRequested?: () => void;
} = {}) {
  const [includeCursor, setIncludeCursor] = useState(false);
  const [hideDesktopIcons, setHideDesktopIcons] = useState(false);
  const [busy, setBusy] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [savedSize, setSavedSize] = useState<string | null>(null);
  const [message, setMessage] = useState("Ready to capture the display under the cursor.");
  const inFlight = useRef(false);
  // An area result that arrived while another capture was still processing.
  const waiting = useRef<(() => Promise<CaptureAsset>) | null>(null);
  // Set by an event, apart from `message`, which the capture's result replaces.
  const [historyWarning, setHistoryWarning] = useState<string | null>(null);
  const [retry, setRetry] = useState<RawCapture | null>(null);
  const [outputHash, setOutputHash] = useState<string | null>(null);
  // The text of the capture on screen, once asked for.
  const [reading, setReading] = useState<(Reading & { id: number }) | null>(null);
  const reads = useRef(0);
  useEffect(() => () => {
    if (previewUrl) URL.revokeObjectURL(previewUrl);
  }, [previewUrl]);

  function capture(fromOutside = false) {
    setHistoryWarning(null);
    return run(() => captureAsset(undefined, includeCursor, hideDesktopIcons), { fromOutside });
  }

  async function selectArea(start = beginAreaCapture) {
    setHistoryWarning(null);
    try {
      // The result arrives as an event once the pixels are taken.
      await start(includeCursor && start !== beginWindowCapture, hideDesktopIcons);
    } catch (error) {
      setMessage(`Capture failed: ${errorMessage(error)}`);
      await reveal().catch(() => {});
    }
  }

  // Latency is measured from a button press, which an area capture does not have.
  async function run(
    produce: () => Promise<CaptureAsset>,
    // `fromOutside`: asked for by shortcut or tray, so Owl may be hidden.
    { timed = true, fromOutside = false } = {}
  ) {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setPreviewUrl(null);
    setSavedSize(null);
    setRetry(null);
    setOutputHash(null);
    setReading(null);
    reads.current += 1;
    const started = clock();
    let pendingUrl: string | null = null;
    let saved = false;
    try {
      // Shown only once the pixels are taken, so Owl is not in the shot. A
      // hidden window gets no redraw, which the preview check waits for.
      const asset = await produce().finally(() => (fromOutside ? reveal().catch(() => {}) : undefined));
      // The capture is on disk from here on, even if the preview fails.
      saved = true;
      setSavedSize(`${asset.width} × ${asset.height}`);
      const bytes = await readCapturePng(asset.outputHash);
      if (typeof URL.createObjectURL !== "function") throw new Error("preview URLs are unavailable");
      pendingUrl = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
      await verifyImage(pendingUrl);
      const elapsed = clock() - started;
      setPreviewUrl(pendingUrl);
      setOutputHash(asset.outputHash);
      pendingUrl = null;
      setMessage(
        !timed
          ? "Captured the selected area."
          : elapsed > CAPTURE_LATENCY_TARGET_MS
          ? `Captured in ${elapsed.toFixed(0)} ms — above the ${CAPTURE_LATENCY_TARGET_MS} ms target.`
          : `Captured in ${elapsed.toFixed(0)} ms.`
      );
    } catch (error) {
      if (pendingUrl) URL.revokeObjectURL(pendingUrl);
      setPreviewUrl(null);
        if (isCaptureFailure(error)) setRetry(error.raw);
      const outcome = saved ? "Capture saved, but the preview failed" : "Capture failed";
      setMessage(`${outcome}: ${errorMessage(error)}`);
    } finally {
      inFlight.current = false;
      setBusy(false);
      const next = waiting.current;
      waiting.current = null;
      if (next) areaDone.current(next);
    }
  }

  function copyTextOf(hash: string) {
    const id = ++reads.current;
    // An answer about a capture since replaced is dropped.
    const settle = (next: Reading) => {
      if (reads.current === id) setReading({ ...next, id });
    };
    setReading({ status: "reading", id });
    readCaptureText(hash).then(
      (result) => settle({ status: "done", result }),
      (reason) => settle({ status: "failed", reason: errorMessage(reason) })
    );
  }

  async function deliver(label: string, action: () => Promise<string>) {
    try {
      setMessage(await action());
    } catch (error) {
      setMessage(`${label} failed: ${errorMessage(error)}`);
    }
  }

  /** What opens the overlay for each kind of capture that uses it. */
  const starts = {
    area: beginAreaCapture,
    previous: capturePreviousArea,
    window: beginWindowCapture,
    all: beginAllInOne,
    text: beginTextCapture
  };

  // A window draws its own picture, which the cursor is never part of.
  const cursorApplies = mode !== "window";

  // The subscription is made once, so it reaches the latest options through a ref.
  const requested = useRef<(kind: CaptureMode | "previous" | "all") => void>(() => {});
  const areaDone = useRef<(produce: () => Promise<CaptureAsset>) => void>(() => {});
  useEffect(() => {
    requested.current = (kind) => {
      // Text is read over whatever is on screen, so Owl's view stays put.
      if (kind === "text") return void selectArea(beginTextCapture);
      onRequested?.();
      if (kind === "fullscreen") void capture(true);
      else void selectArea(starts[kind]);
    };
    areaDone.current = (produce) => {
      onRequested?.();
      if (inFlight.current) waiting.current = produce;
      else void run(produce, { timed: false });
    };
  });
  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    void subscribeArea(
      (asset) => areaDone.current(() => Promise.resolve(asset)),
      (failure) => areaDone.current(() => Promise.reject(failure))
    ).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [subscribeArea]);
  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    void subscribe((actionId) => {
      if (actionId === "capture.fullscreen") requested.current("fullscreen");
      if (actionId === "capture.all_in_one") requested.current("all");
      if (actionId === "capture.area") requested.current("area");
      if (actionId === "capture.window") requested.current("window");
      if (actionId === "capture.previous_area") requested.current("previous");
      if (actionId === "capture.text") requested.current("text");
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [subscribe]);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    void subscribeHistory(setHistoryWarning).then((unlisten) => {
      if (cancelled) unlisten();
      else stop = unlisten;
    });
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [subscribeHistory]);

  const options = [
    {
      label: "Include mouse cursor", checked: includeCursor && cursorApplies, set: setIncludeCursor,
      unavailable: cursorApplies ? undefined : "Window captures never include the cursor"
    },
    { label: "Hide desktop icons", checked: hideDesktopIcons, set: setHideDesktopIcons, unavailable: undefined }
  ];

  return (
    <section className="flex flex-col gap-3" aria-label="Fullscreen capture">
      <div className="flex flex-wrap items-center gap-x-5 gap-y-2">
        {options.map((option) => (
          <label key={option.label} title={option.unavailable} className="flex items-center gap-2 text-sm has-[:disabled]:opacity-50">
            <Checkbox
              nativeButton
              render={<button type="button" />}
              checked={option.checked}
              disabled={busy || option.unavailable !== undefined}
              aria-label={option.label}
              onCheckedChange={(checked) => option.set(checked)}
            />
            {option.label}
          </label>
        ))}
        {mode === "area" && (
          <Button className="ml-auto" size="lg" variant="outline" disabled={busy}
            onClick={() => void selectArea(capturePreviousArea)}>
            Previous area
          </Button>
        )}
        <Button className={mode === "area" ? undefined : "ml-auto"} size="lg" disabled={busy}
          onClick={() => void (mode === "fullscreen" ? capture() : selectArea(starts[mode]))}>
          <Camera /> Capture {mode === "fullscreen" ? "fullscreen" : mode}
        </Button>
      </div>
      <Card className="flex min-h-80 items-center justify-center p-3">
        {previewUrl ? (
          <img src={previewUrl} alt="Latest desktop capture" className="max-h-[60vh] max-w-full rounded-lg object-contain" />
        ) : (
          <p className="text-sm text-muted-foreground">No capture yet.</p>
        )}
      </Card>
      {reading && (
        <TextCard key={reading.id} reading={reading} onClose={() => setReading(null)} />
      )}
      <div className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
        {outputHash !== null && !busy && (
          <>
            <Button variant="outline" size="sm" onClick={() => void deliver("Copy", async () => {
              await copyCapture(outputHash);
              return "Copied to the clipboard.";
            })}>
              Copy
            </Button>
            <Button variant="outline" size="sm" onClick={() => void deliver("Save", async () =>
              `Saved to ${await saveCapture(outputHash, ...fileStamp(new Date()))}`
            )}>
              Save
            </Button>
            <Button variant="outline" size="sm" onClick={() => void deliver("Annotate", async () => {
              await openEditor(outputHash);
              return "Opened in Annotate.";
            })}>
              Annotate
            </Button>
            <Button variant="outline" size="sm" onClick={() => copyTextOf(outputHash)}>
              Copy text
            </Button>
          </>
        )}
        <p aria-live="polite">{busy ? "Capturing desktop…" : message}</p>
        {retry !== null && (
          <Button variant="outline" size="sm" disabled={busy} onClick={() => {
            setHistoryWarning(null);
            void run(() => retryCapture(retry));
          }}>
            Retry processing
          </Button>
        )}
        {historyWarning !== null && (
          <p role="alert" className="text-destructive">Not added to History: {historyWarning}</p>
        )}
        {savedSize !== null && <Badge variant="secondary" className="ml-auto">Saved locally · {savedSize}</Badge>}
      </div>
    </section>
  );
}
