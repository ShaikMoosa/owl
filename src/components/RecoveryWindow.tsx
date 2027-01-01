/** Work left unsaved when Owl ended unexpectedly, offered back (Figma 20:4437). */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Pencil, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { recoveryList, recoveryReopen } from "../lib/bridge";
import type { Recoverable } from "../lib/bridge";
import "./editor/editor.css";

export type RecoveryApi = {
  list: () => Promise<Recoverable[]>;
  reopen: (ids: string[]) => Promise<void>;
  close: () => Promise<void>;
};

const tauriApi: RecoveryApi = {
  list: recoveryList,
  reopen: recoveryReopen,
  close: () => getCurrentWindow().destroy()
};

const about = (row: Recoverable) =>
  row.problem ?? `${row.project ? "Annotate project" : "Annotate"} · ${row.changes} unsaved change${row.changes === 1 ? "" : "s"}`;

export default function RecoveryWindow({ api = tauriApi }: { api?: RecoveryApi }) {
  const [rows, setRows] = useState<Recoverable[]>([]);
  const [unticked, setUnticked] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.list().then(
      (found) => { if (!cancelled) setRows(found); },
      (reason) => { if (!cancelled) setError(String(reason)); }
    );
    return () => { cancelled = true; };
  }, [api]);

  const skip = useCallback(() => void api.close(), [api]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") skip();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [skip]);

  const chosen = rows.filter((row) => row.problem === null && !unticked.includes(row.id)).map((row) => row.id);

  async function reopen() {
    setBusy(true);
    setError(null);
    try {
      await api.reopen(chosen);
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  }

  return (
    <main className="annotate annotate-recovery">
      <h1 data-tauri-drag-region>Owl closed unexpectedly</h1>
      <p data-tauri-drag-region>We saved your work. Pick what to reopen.</p>
      <ul>
        {rows.map((row) => (
          <li key={row.id}>
            <label>
              {row.problem === null ? <Pencil aria-hidden /> : <TriangleAlert aria-hidden />}
              <span>
                <strong>{row.title}</strong>
                <small>{about(row)}</small>
              </span>
              <input
                type="checkbox"
                aria-label={`Reopen ${row.title}`}
                disabled={row.problem !== null || busy}
                checked={row.problem === null && !unticked.includes(row.id)}
                onChange={() => setUnticked((ids) => (ids.includes(row.id) ? ids.filter((id) => id !== row.id) : [...ids, row.id]))}
              />
            </label>
          </li>
        ))}
      </ul>
      {error && <p className="annotate-error" role="alert">{error}</p>}
      <div className="annotate-actions">
        <button type="button" className="annotate-button" onClick={skip}>Skip</button>
        <button
          type="button"
          className="annotate-button annotate-primary"
          autoFocus
          disabled={busy || chosen.length === 0}
          onClick={() => void reopen()}
        >
          Reopen
        </button>
      </div>
    </main>
  );
}
