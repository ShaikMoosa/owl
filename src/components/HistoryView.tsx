import { useCallback, useEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { Pin } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  copyCapture, deleteHistory, historyThumbnail, listHistory, openEditor, pinHistory, readCapturePng,
  resetHistory, saveCapture
} from "../lib/bridge";
import type { HistoryEntry } from "../lib/bridge";
import { fileStamp } from "../lib/fileStamp";

export type HistoryApi = {
  list: typeof listHistory;
  thumbnail: typeof historyThumbnail;
  open: typeof readCapturePng;
  pin: typeof pinHistory;
  remove: typeof deleteHistory;
  reset: typeof resetHistory;
  copy: typeof copyCapture;
  save: typeof saveCapture;
  annotate: typeof openEditor;
};

const nativeApi: HistoryApi = {
  list: listHistory,
  thumbnail: historyThumbnail,
  open: readCapturePng,
  pin: pinHistory,
  remove: deleteHistory,
  reset: resetHistory,
  copy: copyCapture,
  save: saveCapture,
  annotate: openEditor
};

type Failure = { message: string; damaged: boolean };

function toFailure(error: unknown): Failure {
  if (typeof error === "object" && error !== null && "message" in error) {
    return { message: String(error.message), damaged: "damaged" in error && error.damaged === true };
  }
  return { message: String(error), damaged: false };
}

/** Load PNG bytes into an object URL that is released with the component. */
function usePng(load: (() => Promise<ArrayBuffer>) | null, key: string) {
  const [loaded, setLoaded] = useState<{ key: string; url: string | null; error: string | null } | null>(null);
  const loader = useRef(load);
  useEffect(() => {
    loader.current = load;
  });
  const wanted = load !== null;
  useEffect(() => {
    if (!wanted) return;
    let url: string | null = null;
    let cancelled = false;
    void loader.current?.().then(
      (bytes) => {
        if (cancelled) return;
        url = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setLoaded({ key, url, error: null });
      },
      (error) => {
        if (!cancelled) setLoaded({ key, url: null, error: toFailure(error).message });
      }
    );
    return () => {
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [key, wanted]);
  return loaded?.key === key ? loaded : { url: null, error: null };
}

/** A thumbnail is requested only once its card has been scrolled near. */
function Thumbnail({ assetId, load }: { assetId: string; load: HistoryApi["thumbnail"] }) {
  const holder = useRef<HTMLSpanElement>(null);
  const [near, setNear] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = holder.current;
    if (near || !element) return;
    const observer = new IntersectionObserver(
      (entries) => entries.some((entry) => entry.isIntersecting) && setNear(true),
      { rootMargin: "200px" }
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, [near]);
  const { url, error } = usePng(near ? () => load(assetId) : null, assetId);
  return (
    <span ref={holder} className="flex h-28 w-full items-center justify-center overflow-hidden rounded-md bg-muted">
      {url && <img src={url} alt="" className="max-h-full max-w-full object-contain" />}
      {error && <span className="text-xs text-muted-foreground">No preview</span>}
    </span>
  );
}

/** Capture history: browse, open, copy, save, pin and delete (SMO-374). */
export default function HistoryView({
  api = nativeApi,
  pinnedOnly = false,
  onPinnedOnly
}: {
  api?: HistoryApi;
  pinnedOnly?: boolean;
  onPinnedOnly?: (value: boolean) => void;
}) {
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [message, setMessage] = useState("");
  const cards = useRef(new Map<string, HTMLButtonElement>());

  const load = useCallback(
    () =>
      api.list().then(
        (found) => {
          setEntries(found);
          setFailure(null);
        },
        (error) => setFailure(toFailure(error))
      ),
    [api]
  );
  // Loaded once when the view opens; a new `api` object in tests is the same data.
  const firstLoad = useRef(load);
  useEffect(() => {
    void firstLoad.current();
  }, []);

  const shown = (entries ?? []).filter((entry) => !pinnedOnly || entry.pinned);
  const selected = shown.find((entry) => entry.assetId === selectedId) ?? null;
  const preview = usePng(selected ? () => api.open(selected.outputHash) : null, selected?.outputHash ?? "");

  const days = new Map<string, HistoryEntry[]>();
  for (const entry of shown) {
    const day = new Date(entry.createdAtMs).toLocaleDateString(undefined, { dateStyle: "full" });
    days.set(day, [...(days.get(day) ?? []), entry]);
  }

  function select(entry: HistoryEntry) {
    setSelectedId(entry.assetId);
    setConfirming(false);
    setMessage("");
    cards.current.get(entry.assetId)?.focus();
  }

  async function act(label: string, work: () => Promise<string>) {
    try {
      setMessage(await work());
    } catch (error) {
      setMessage(`${label} failed: ${toFailure(error).message}`);
    }
  }

  function togglePin(entry: HistoryEntry) {
    void act("Pin", async () => {
      await api.pin(entry.assetId, !entry.pinned);
      setEntries((all) => all?.map((one) => (one.assetId === entry.assetId ? { ...one, pinned: !entry.pinned } : one)) ?? null);
      return "";
    });
  }

  function remove(entry: HistoryEntry) {
    setConfirming(false);
    void act("Delete", async () => {
      await api.remove(entry.assetId);
      setEntries((all) => all?.filter((one) => one.assetId !== entry.assetId) ?? null);
      return "Capture deleted.";
    });
  }

  function onKeyDown(event: KeyboardEvent, entry: HistoryEntry) {
    const step = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
    if (step !== undefined) {
      event.preventDefault();
      const next = shown[shown.indexOf(entry) + step];
      if (next) select(next);
    } else if (event.key === "Delete") {
      select(entry);
      setConfirming(true);
    }
  }

  if (failure) {
    return (
      <div className="mx-auto flex max-w-5xl flex-col items-start gap-3">
        <h1 className="text-xl font-semibold tracking-tight">History</h1>
        <p role="alert" className="text-sm">History could not be opened: {failure.message}</p>
        {failure.damaged ? (
          <Button
            onClick={() => void api.reset().then(load, (error) => setFailure(toFailure(error)))}
          >
            Keep a copy and start new history
          </Button>
        ) : (
          <Button variant="outline" onClick={() => void load()}>Try again</Button>
        )}
      </div>
    );
  }

  return (
    <div className="mx-auto flex max-w-5xl flex-col gap-4">
      <div className="flex items-center justify-between">
        <h1 className="text-xl font-semibold tracking-tight">History</h1>
        <Button variant={pinnedOnly ? "secondary" : "outline"} aria-pressed={pinnedOnly} onClick={() => onPinnedOnly?.(!pinnedOnly)}>
          <Pin /> Pinned only
        </Button>
      </div>

      {/* With nothing selected, results show here and stay in view. */}
      <p aria-live="polite" className="sticky top-0 bg-background text-xs text-muted-foreground">
        {selected ? "" : message}
      </p>

      <div className={selected ? "grid grid-cols-[minmax(0,1fr)_minmax(14rem,24rem)] gap-4" : undefined}>
        <div className="flex min-w-0 flex-col gap-4">
          {entries === null && <p className="text-sm text-muted-foreground">Loading history…</p>}
          {entries !== null && shown.length === 0 && (
            <p className="text-sm text-muted-foreground">{pinnedOnly ? "Nothing is pinned." : "No captures yet."}</p>
          )}
          <ul aria-label="Captures" className="flex flex-col gap-4">
            {[...days].map(([day, inDay]) => (
              <li key={day} className="flex flex-col gap-2">
                <h2 className="text-xs font-semibold text-muted-foreground">{day}</h2>
                <div className="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-3">
                  {inDay.map((entry) => {
                    const time = new Date(entry.createdAtMs).toLocaleTimeString();
                    return (
                      <button
                        key={entry.assetId}
                        type="button"
                        ref={(element) => {
                          if (element) cards.current.set(entry.assetId, element);
                          else cards.current.delete(entry.assetId);
                        }}
                        aria-pressed={entry.assetId === selectedId}
                        aria-label={`Capture ${entry.width} × ${entry.height}, ${time}${entry.pinned ? ", pinned" : ""}`}
                        className="flex flex-col gap-1.5 rounded-xl border bg-card p-2 text-left aria-pressed:border-primary"
                        onClick={() => select(entry)}
                        onKeyDown={(event) => onKeyDown(event, entry)}
                      >
                        <Thumbnail assetId={entry.assetId} load={api.thumbnail} />
                        <span className="flex items-center justify-between text-xs text-muted-foreground">
                          {time}
                          {entry.pinned && <Pin className="size-3.5 text-primary" />}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </li>
            ))}
          </ul>
        </div>
        {selected && (
          // Beside the list and sticky, so it is in view wherever the card is.
          <Card role="region" aria-label="Selected capture details" className="sticky top-0 flex flex-col items-center gap-3 self-start p-3">
            {preview.url && <img src={preview.url} alt="Selected capture" className="max-h-[60vh] max-w-full rounded-lg object-contain" />}
            {preview.error && <p role="alert" className="text-sm">This capture could not be loaded: {preview.error}</p>}
            <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
              <span>{selected.width} × {selected.height}</span>
              <Button variant="outline" size="sm" onClick={() => void act("Copy", async () => {
                await api.copy(selected.outputHash);
                return "Copied to the clipboard.";
              })}>Copy</Button>
              <Button variant="outline" size="sm" onClick={() => void act("Save", async () =>
                `Saved to ${await api.save(selected.outputHash, ...fileStamp(new Date()))}`
              )}>Save</Button>
              <Button variant="outline" size="sm" onClick={() => void act("Annotate", async () => {
                await api.annotate(selected.outputHash);
                return "";
              })}>Annotate</Button>
              <Button variant="outline" size="sm" onClick={() => togglePin(selected)}>
                {selected.pinned ? "Unpin" : "Pin"}
              </Button>
              {confirming ? (
                <>
                  <span>This cannot be undone.</span>
                  <Button variant="destructive" size="sm" onClick={() => remove(selected)}>Delete permanently</Button>
                  <Button variant="ghost" size="sm" onClick={() => setConfirming(false)}>Keep</Button>
                </>
              ) : (
                <Button variant="outline" size="sm" onClick={() => setConfirming(true)}>Delete</Button>
              )}
            </div>
            <p aria-live="polite" className="text-xs text-muted-foreground">{message}</p>
          </Card>
        )}
      </div>
    </div>
  );
}
