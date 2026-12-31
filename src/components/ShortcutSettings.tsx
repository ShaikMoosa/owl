import { Camera, RotateCcw, Search, Settings } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { heldModifiers, showKeys, toAccelerator } from "../lib/accelerator";
import { listShortcuts, recordShortcut, resetShortcuts, setShortcut } from "../lib/bridge";
import type { ShortcutRow } from "../lib/bridge";

export type ShortcutApi = {
  list: typeof listShortcuts;
  set: typeof setShortcut;
  reset: typeof resetShortcuts;
  record: typeof recordShortcut;
};

const shortcutApi: ShortcutApi = { list: listShortcuts, set: setShortcut, reset: resetShortcuts, record: recordShortcut };

const GROUPS = [
  { name: "General", icon: Settings },
  { name: "Screenshots", icon: Camera }
];

/** A shortcut that was not taken, and why. */
type Refusal = { actionId: string; keys: string | null; reason: string };

export default function ShortcutSettings({ api = shortcutApi }: { api?: ShortcutApi }) {
  const [rows, setRows] = useState<ShortcutRow[]>([]);
  const [query, setQuery] = useState("");
  const [recording, setRecording] = useState<string | null>(null);
  const [held, setHeld] = useState<string[]>([]);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [error, setError] = useState<string | null>(null);
  const active = useRef(false);

  useEffect(() => {
    let cancelled = false;
    api.list().then(
      (loaded) => { if (!cancelled) setRows(loaded); },
      (reason) => { if (!cancelled) setError(`Could not read the shortcuts: ${reason}`); }
    );
    return () => { cancelled = true; };
  }, [api]);

  // Owl's own shortcuts are let go while typing; take them back exactly once.
  const stop = useCallback(async () => {
    setRecording(null);
    setHeld([]);
    if (!active.current) return;
    active.current = false;
    await api.record(false).catch((reason) => setError(`Shortcuts could not be restored: ${reason}`));
  }, [api]);

  useEffect(() => () => void stop(), [stop]);

  async function save(actionId: string, keys: string | null, change: () => Promise<ShortcutRow[]>) {
    setRefusal(null);
    setError(null);
    try {
      setRows(await change());
    } catch (reason) {
      setRefusal({ actionId, keys, reason: String(reason) });
    }
  }

  function start(actionId: string) {
    setRefusal(null);
    setRecording(actionId);
    setHeld([]);
    active.current = true;
    api.record(true).catch((reason) => setError(`Recording could not start: ${reason}`));
  }

  async function type(row: ShortcutRow, event: React.KeyboardEvent) {
    if (recording !== row.actionId) return;
    const bare = heldModifiers(event).length === 0;
    // Tab alone still moves on; leaving the field cancels.
    if (bare && event.code === "Tab") return;
    event.preventDefault();
    if (bare && event.code === "Escape") return void stop();
    if (bare && event.code === "Backspace") {
      await stop();
      return save(row.actionId, null, () => api.set(row.actionId, null, false));
    }
    const keys = toAccelerator(event);
    if (keys === null) return setHeld(heldModifiers(event));
    await stop();
    await save(row.actionId, keys, () => api.set(row.actionId, keys, true));
  }

  function label(row: ShortcutRow) {
    if (recording === row.actionId) return held.length > 0 ? `${held.join(" + ")} + …` : "Type shortcut…";
    const keys = (refusal?.actionId === row.actionId && refusal.keys) || row.shortcut;
    return keys ? showKeys(keys) : "Record shortcut";
  }

  const wanted = query.trim().toLowerCase();
  const shown = rows.filter((row) =>
    [row.label, row.group, row.shortcut ? showKeys(row.shortcut) : ""].some((text) => text.toLowerCase().includes(wanted))
  );

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-4">
      <div className="flex items-center justify-between gap-4">
        <h1 className="text-xl font-semibold tracking-tight">Shortcuts</h1>
        <label className="flex h-8 w-56 items-center gap-2 rounded-full border px-3">
          <Search className="size-3.5 text-muted-foreground" />
          <input
            type="search"
            aria-label="Search shortcuts"
            placeholder="Search shortcuts"
            className="w-full bg-transparent text-[13px] outline-none"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
      </div>
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
      {rows.length > 0 && shown.length === 0 && <p className="text-sm text-muted-foreground">No shortcuts match.</p>}
      {GROUPS.map(({ name, icon: Glyph }) => {
        const group = shown.filter((row) => row.group === name);
        if (group.length === 0) return null;
        return (
          <section key={name} className="flex flex-col gap-2">
            <h2 className="flex items-center gap-2 px-1 text-[13px] font-semibold">
              <Glyph className="size-4" />{name}
            </h2>
            <ul className="divide-y rounded-[10px] border bg-card px-3">
              {group.map((row) => {
                const reason = refusal?.actionId === row.actionId ? refusal.reason : row.conflict;
                const isRecording = recording === row.actionId;
                return (
                  <li key={row.actionId} className="flex items-center gap-3 py-2">
                    <div className="min-w-0 flex-1 text-[13px]">
                      <p>{row.label}</p>
                      {reason && <p role="alert" className="text-[11px] text-destructive">{reason}</p>}
                    </div>
                    {row.changed && (
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label={`Reset ${row.label}`}
                        title="Reset to default"
                        onClick={() => save(row.actionId, null, () => api.reset(row.actionId))}
                      >
                        <RotateCcw />
                      </Button>
                    )}
                    {row.shortcut && (
                      <Switch
                        size="sm"
                        aria-label={`Use shortcut for ${row.label}`}
                        checked={row.enabled}
                        onCheckedChange={(enabled) => save(row.actionId, null, () => api.set(row.actionId, row.shortcut, enabled))}
                      />
                    )}
                    <button
                      type="button"
                      aria-label={`Shortcut for ${row.label}: ${label(row)}`}
                      className={[
                        "h-7 w-40 shrink-0 rounded-[7px] border-2 text-[13px] outline-none focus-visible:ring-3 focus-visible:ring-ring/50",
                        isRecording
                          ? "border-primary text-primary"
                          : row.shortcut && row.enabled
                            ? "border-transparent bg-secondary font-medium shadow-sm"
                            : "border-transparent bg-muted text-muted-foreground"
                      ].join(" ")}
                      onClick={() => start(row.actionId)}
                      onKeyDown={(event) => void type(row, event)}
                      onKeyUp={(event) => { if (isRecording) setHeld(heldModifiers(event)); }}
                      onBlur={() => { if (isRecording) void stop(); }}
                    >
                      {label(row)}
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        );
      })}
      <div className="flex items-start justify-between gap-4">
        <p className="text-xs text-muted-foreground">
          Shortcuts work anywhere in Windows. While recording, press Backspace to clear one or Esc to cancel.
        </p>
        <Button variant="secondary" size="sm" onClick={() => save("", null, () => api.reset(null))}>Restore defaults</Button>
      </div>
    </div>
  );
}
