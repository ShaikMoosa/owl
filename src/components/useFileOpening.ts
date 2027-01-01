import { useCallback, useEffect, useRef, useState } from "react";
import type { DragEvent } from "react";

/** What the file chooser offers: pictures Owl can open, and its projects. */
export const OPENABLE = "image/png,image/jpeg,image/webp,.owl";

/** Choosing, dropping and pasting a file, one at a time, saying why one failed. */
export function useFileOpening(open: (bytes: ArrayBuffer, name: string) => Promise<void>) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  const running = useRef(false);
  const opens = useRef(open);
  useEffect(() => { opens.current = open; });

  const attempt = useCallback(async (work: () => Promise<void>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (reason) {
      setError(String(reason));
    } finally {
      running.current = false;
      setBusy(false);
    }
  }, []);

  const openFile = useCallback((file: File | undefined) => {
    if (file) void attempt(async () => opens.current(await file.arrayBuffer(), file.name));
  }, [attempt]);

  useEffect(() => {
    const onPaste = (event: ClipboardEvent) => openFile(event.clipboardData?.files[0]);
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [openFile]);

  const drop = {
    onDragOver: (event: DragEvent) => {
      event.preventDefault();
      setOver(true);
    },
    onDragLeave: () => setOver(false),
    onDrop: (event: DragEvent) => {
      event.preventDefault();
      setOver(false);
      openFile(event.dataTransfer.files[0]);
    }
  };

  return { error, busy, over, attempt, openFile, drop };
}
