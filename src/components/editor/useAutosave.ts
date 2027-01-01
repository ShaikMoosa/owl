import { useCallback, useEffect, useRef, useState } from "react";
import type { Scene } from "../../lib/annotate";
import type { EditorHost } from "./host";

const DELAY_MS = 500;

/**
 * Keep the unsaved drawing on disk while it is made. `changes` is how much
 * differs from what is saved; at 0 there is nothing to keep. One request is
 * sent at a time, so a discard never overtakes an autosave.
 */
export function useAutosave(host: EditorHost, drawing: Scene, zoom: number | undefined, changes: number) {
  const queue = useRef(Promise.resolve());
  const timer = useRef<number | undefined>(undefined);
  const leaving = useRef(false);
  const [stopped, setStopped] = useState<string | null>(null);

  const send = useCallback((work: () => Promise<void>) => {
    queue.current = queue.current.then(work).then(
      () => setStopped(null),
      (error: unknown) => setStopped(error instanceof Error ? error.message : String(error))
    );
    return queue.current;
  }, []);

  const { shapes, frame } = drawing;
  useEffect(() => {
    if (leaving.current) return;
    if (changes === 0) {
      void send(() => host.discardDraft());
      return;
    }
    timer.current = window.setTimeout(() => void send(() => host.saveDraft({ shapes, frame }, zoom, changes)), DELAY_MS);
    return () => window.clearTimeout(timer.current);
  }, [host, send, shapes, frame, zoom, changes]);

  return {
    /** Why autosave is not working, if it is not. */
    stopped,
    /** The window is closing for good: remove the autosave and write no more. */
    leave: () => {
      leaving.current = true;
      window.clearTimeout(timer.current);
      return send(() => host.discardDraft());
    }
  };
}
