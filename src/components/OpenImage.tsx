import { ImageIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { beginAreaCapture, importImage, openEditor } from "../lib/bridge";

/** Where Annotate starts when there is no capture: open, drop or paste an image. */
export default function OpenImage() {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  const opening = useRef(false);
  const chooser = useRef<HTMLInputElement>(null);

  const open = useCallback(async (file: File | undefined) => {
    if (!file || opening.current) return;
    opening.current = true;
    setBusy(true);
    setError(null);
    try {
      const asset = await importImage(await file.arrayBuffer());
      await openEditor(asset.outputHash);
    } catch (reason) {
      setError(String(reason));
    } finally {
      opening.current = false;
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    const onPaste = (event: ClipboardEvent) => void open(event.clipboardData?.files[0]);
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [open]);

  return (
    <section
      aria-label="Open an image"
      aria-busy={busy}
      className={`mx-auto mb-6 flex max-w-lg flex-col items-center gap-2 rounded-xl border-2 border-dashed bg-card p-8 text-center ${over ? "border-primary" : ""}`}
      onDragOver={(event) => {
        event.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        setOver(false);
        void open(event.dataTransfer.files[0]);
      }}
    >
      <ImageIcon className="size-8 text-muted-foreground" />
      <h2 className="text-[13px] font-semibold">Drop an image here</h2>
      <p className="text-xs text-muted-foreground">or paste from the clipboard with Ctrl+V</p>
      <div className="flex gap-2">
        <Button size="sm" disabled={busy} onClick={() => chooser.current?.click()}>Open file…</Button>
        <Button size="sm" variant="secondary" disabled={busy}
          onClick={() => void beginAreaCapture(false, false).catch((reason) => setError(String(reason)))}>
          Capture area
        </Button>
      </div>
      <input
        ref={chooser}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        aria-label="Image file"
        className="sr-only"
        tabIndex={-1}
        onChange={(event) => {
          void open(event.target.files?.[0]);
          // So the same file can be chosen again.
          event.target.value = "";
        }}
      />
      {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
    </section>
  );
}
