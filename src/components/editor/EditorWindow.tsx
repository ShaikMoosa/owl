import { useEffect, useState } from "react";
import type { EditorSession } from "../../lib/bridge";
import AnnotateWindow from "./AnnotateWindow";
import { tauriHost } from "./host";
import type { EditorHost } from "./host";
import { EmptyEditor, MissingOriginal, Unopened } from "./Shell";

const UNKNOWN: EditorSession = {
  outputHash: null, name: null, scene: null, zoom: null, unsaved: false, hasFile: false,
  missing: false, error: null, recent: []
};

/** One editor window: what it shows depends on what it was opened for. */
export default function EditorWindow({ address, host = tauriHost }: { address: string; host?: EditorHost }) {
  const [session, setSession] = useState<EditorSession | null>(null);

  useEffect(() => {
    let cancelled = false;
    host.session().then(
      (info) => { if (!cancelled) setSession(info); },
      // The editor on a capture still works, and says what is wrong itself.
      () => { if (!cancelled) setSession(UNKNOWN); }
    );
    return () => { cancelled = true; };
  }, [host]);

  // A file dropped on a page would be opened in place of it, losing the drawing.
  useEffect(() => {
    const keep = (event: DragEvent) => {
      if (event.dataTransfer?.types?.includes("Files")) event.preventDefault();
    };
    window.addEventListener("dragover", keep);
    window.addEventListener("drop", keep);
    return () => {
      window.removeEventListener("dragover", keep);
      window.removeEventListener("drop", keep);
    };
  }, []);

  if (!session) return <div className="annotate" />;
  if (address === "empty") return <EmptyEditor host={host} recent={session.recent} />;
  if (session.error !== null || address === "error") return <Unopened host={host} reason={session.error} />;
  if (session.missing || address === "missing") return <MissingOriginal host={host} name={session.name} />;
  return <AnnotateWindow outputHash={address} host={host} start={session} />;
}
