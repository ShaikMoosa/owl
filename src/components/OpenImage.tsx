import { ImageIcon } from "lucide-react";
import { useRef } from "react";
import { Button } from "@/components/ui/button";
import { beginAreaCapture, openFile } from "../lib/bridge";
import { OPENABLE, useFileOpening } from "./useFileOpening";

/** Where Annotate starts when there is no capture: open, drop or paste a file. */
export default function OpenImage() {
  const { error, busy, over, attempt, openFile: choose, drop } = useFileOpening(openFile);
  const chooser = useRef<HTMLInputElement>(null);

  return (
    <section
      aria-label="Open an image"
      aria-busy={busy}
      className={`mx-auto mb-6 flex max-w-lg flex-col items-center gap-2 rounded-xl border-2 border-dashed bg-card p-8 text-center ${over ? "border-primary" : ""}`}
      {...drop}
    >
      <ImageIcon className="size-8 text-muted-foreground" />
      <h2 className="text-[13px] font-semibold">Drop an image or .owl project here</h2>
      <p className="text-xs text-muted-foreground">or paste from the clipboard with Ctrl+V</p>
      <div className="flex gap-2">
        <Button size="sm" disabled={busy} onClick={() => chooser.current?.click()}>Open file…</Button>
        <Button size="sm" variant="secondary" disabled={busy}
          onClick={() => void attempt(() => beginAreaCapture(false, false))}>
          Capture area
        </Button>
      </div>
      <input
        ref={chooser}
        type="file"
        accept={OPENABLE}
        aria-label="Image file"
        className="sr-only"
        tabIndex={-1}
        onChange={(event) => {
          choose(event.target.files?.[0]);
          // So the same file can be chosen again.
          event.target.value = "";
        }}
      />
      {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
    </section>
  );
}
